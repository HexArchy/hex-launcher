// Stores provided by addons (`contributes.stores`, docs/addons.md): their games, the user's actions, and their downloads. The addon only
// answers questions in its sandbox; every answer goes through `addons_store_answer` first, and only declared capabilities are offered.
//
// `state.addonDownloads` holds the downloads in the shape of `DownloadItem` (hex-core) plus `store` (the store's name), `error` and `retry`.
// The Downloads screen (js/downloads.js) shows them next to the built-in ones; `storeAction(gameId, action)` is what its buttons call.
import { api } from './ipc.js';
import { state, set, gameById } from './state.js';
import { lang, t } from './i18n.js';
import { fmtSize, percent } from './util.js';
import { toast } from './parts/toast.js';
import { openMenu, setStoreMenu } from './parts/menu.js';
import { invoke, loc, addonById, hasPerm, assetUrl, follow, speaker, whyNot, refreshContent, note } from './addons.js';
import { emitAddonEvent } from './addonevents.js';

const POLL = 1000;
const EVENT_EVERY = 2000;   // while bytes arrive; a change of state is told at once
const OVER = ['done', 'failed'];
const isMoving = (d) => !OVER.includes(d.state) && d.state !== 'paused';

const key = (addon, store) => addon + '/' + store;
const gameKey = (addon, store, game) => `addon:${addon}:store:${store}:${game}`;
const watched = new Set();     // stores with something under way
const lists = new Map();       // key -> DownloadItem[]
const cleared = new Map();     // download id -> finishedAt of the result the user cleared from the list
const told = new Map();        // download id -> { state, at }: what listeners last heard

export const storesOf = (a) => (a && a.enabled && a.hasEntry && hasPerm(a, 'store.provider') ? a.contributes.stores || [] : []);
const storeDef = (a, id) => storesOf(a).find((s) => s.id === id) || null;
const can = (s, cap) => !!s && s.capabilities.includes(cap);
export const downloadOf = (id) => state.addonDownloads.find((d) => d.id === id) || null;

const picture = (a, art) => (!art ? null : art.startsWith('data:') ? art : assetUrl(a.id, art));

/** One game of a store as a Game-shaped object for the library. */
function toGame(a, s, g) {
  const cover = picture(a, g.art.cover), square = picture(a, g.art.square) || cover;
  return {
    id: gameKey(a.id, s.id, g.id),
    addon: { id: a.id, kind: 'store', store: s.id, itemId: g.id, launch: null, subtitle: g.subtitle || loc(s.name), updateAvailable: g.updateAvailable },
    source: 'custom', title: g.title, installed: g.installed, owned: true, installDir: null, sizeBytes: g.sizeBytes, playtimeSecs: 0, lastPlayed: null,
    cover: cover || square, square, hero: picture(a, g.art.hero), heroes: [], logo: picture(a, g.art.logo), icon: picture(a, g.art.icon),
    favorite: false, hidden: false, status: null, collections: [], addedAt: null, exeHint: null,
  };
}

/** The games of every store of one addon; a store that fails adds nothing. */
export async function storeGames(a) {
  const out = [];
  for (const s of storesOf(a)) {
    try {
      const raw = await invoke(a.id, 'store.library', { store: s.id, lang: lang() });
      const games = await api.addonsStoreAnswer(a.id, s.id, 'library', raw);
      out.push(...games.map((g) => toGame(a, s, g)));
      note(a, 'store.library', raw, games);
      if (can(s, 'progress')) { watched.add(key(a.id, s.id)); wake(); }   // something may still be running from before
    } catch (e) { console.warn('addon', a.id, 'store.library', e && e.message); }
  }
  return out;
}

// ---------------------------------------------------------------- downloads

function actionsFor(s, d) {
  const list = [];
  if (can(s, 'pause') && (d.state === 'downloading' || d.state === 'queued')) list.push('pause');
  if (can(s, 'pause') && d.state === 'paused') list.push('resume');
  if (can(s, 'cancel') && !OVER.includes(d.state)) list.push('cancel');
  return list.map((action) => ({ action, route: 'quiet' }));
}

function publish() {
  const now = [];
  for (const [k, items] of lists) { const [addon, store] = k.split('/'); if (storeDef(addonById(addon), store)) now.push(...items.filter((d) => cleared.get(d.id) !== d.finishedAt || !d.finishedAt)); else lists.delete(k); }
  set({ addonDownloads: now });
}

/** What listeners and the user hear about a download. */
function tell(d, was) {
  const last = told.get(d.id), at = Date.now();
  if (!last || last.state !== d.state || (d.state === 'downloading' && at - last.at >= EVENT_EVERY)) {
    told.set(d.id, { state: d.state, at });
    emitAddonEvent('download.changed', d);
  }
  if (!was || was.state === d.state) return;   // a result found at start is old news
  if (d.state === 'done') toast(t('addon.store.done.' + d.kind, { t: d.title }));
  if (d.state === 'failed') toast(t('addon.store.failed', { t: d.title }) + (d.error ? ': ' + d.error : ''), 6000);
}

async function askDownloads(a, s) {
  const k = key(a.id, s.id), before = lists.get(k) || [];
  const raw = await invoke(a.id, 'store.downloads', { store: s.id, lang: lang() });
  const got = await api.addonsStoreAnswer(a.id, s.id, 'downloads', raw);
  const items = got.map((d) => {
    const id = gameKey(a.id, s.id, d.game), was = before.find((x) => x.id === id), g = gameById(id);
    return {
      id, source: 'custom', store: loc(s.name), retry: can(s, d.kind), title: d.title || (g && g.title) || d.game, kind: d.kind, state: d.state, wait: null, issue: d.issue, error: d.error,
      bytesDone: d.bytesDone, bytesTotal: d.bytesTotal, estimated: false, speedBps: d.speedBps, etaSecs: d.etaSecs, folder: null, drive: null, external: false,
      actions: actionsFor(s, d), startedAt: was ? was.startedAt : Math.round(Date.now() / 1000),
      finishedAt: OVER.includes(d.state) ? (was && was.finishedAt) || Math.round(Date.now() / 1000) : null,
    };
  });
  lists.set(k, items);
  for (const d of items) tell(d, before.find((x) => x.id === d.id));
  for (const d of before) if (!items.some((x) => x.id === d.id)) told.delete(d.id);
  if (items.some(isMoving)) watched.add(k);
  if (items.some((d) => { const was = before.find((x) => x.id === d.id); return d.state === 'done' && was && was.state !== 'done'; })) refreshContent(a.id);   // installed, updated or moved
}

let timer = 0, asking = false;
async function tick() {
  timer = 0;
  if (asking) return;
  asking = true;
  try {
    for (const k of [...watched]) {
      const [id, sid] = k.split('/'), a = addonById(id), s = storeDef(a, sid);
      watched.delete(k);   // before the question: an action that adds the store while the answer is on its way keeps it watched
      if (!can(s, 'progress')) { lists.delete(k); continue; }
      try { await askDownloads(a, s); }
      catch (e) { lists.delete(k); console.warn('addon', id, 'store.downloads', e && e.message); }   // asked again after the next action or refresh
    }
    publish();
  } finally { asking = false; }
  wake();
}

/** One timer, and only while a store has something under way. */
function wake() { if (watched.size && !timer && !asking) timer = setTimeout(tick, POLL); }

/** "Clear recent": results leave the list; the addon may still name them for a while. */
export function clearStoreDownloads() {
  for (const items of lists.values()) for (const d of items) if (d.finishedAt) cleared.set(d.id, d.finishedAt);
  publish();
}

/** An addon was switched off, removed or reloaded: what it said no longer counts. */
export function forgetStores() { publish(); }

// ---------------------------------------------------------------- the user's actions

const centre = () => ({ x: Math.round(innerWidth / 2 - 220), y: Math.round(innerHeight / 4) });

async function pickTarget(g) {
  const pressedAt = performance.now();
  const drives = await api.addonsDrives();
  if (!drives.length) return null;
  return new Promise((resolve) => {
    openMenu(null, [
      ...drives.map((d) => ({ label: d.drive + (d.freeBytes == null ? '' : '  ·  ' + t('addon.store.free', { s: fmtSize(d.freeBytes) })), run: () => resolve(d) })),
      { label: t('ask.cancel'), sep: true, run: () => resolve(null) },
    ], { pressedAt, at: centre(), title: t('addon.store.where', { t: g.title }), onclose: () => setTimeout(resolve, 0, null) });   // the menu closes before the chosen item runs
  });
}

/** Asks the addon to do something with one of its games. `action`: launch, install, update, uninstall, pause, resume, cancel, move. */
export async function storeAction(gameId, action) {
  const g = gameById(gameId), x = g && g.addon;
  if (!x || x.kind !== 'store') return;
  const a = addonById(x.id), s = storeDef(a, x.store);
  if (!can(s, action === 'resume' ? 'pause' : action)) return;
  const params = { store: s.id, game: x.itemId, lang: lang() };
  let pressedAt = performance.now();
  try {
    if (action === 'move' || (action === 'install' && can(s, 'driveChoice'))) {
      const target = await pickTarget(g);
      if (!target) return;
      params.target = target;
      pressedAt = performance.now();
    }
    const r = await api.addonsStoreAnswer(a.id, s.id, action, await invoke(a.id, 'store.' + action, params));
    await follow(a.id, r, pressedAt);
    if (action === 'launch') return;
    if (can(s, 'progress')) { watched.add(key(a.id, s.id)); clearTimeout(timer); timer = 0; tick(); }
    if (action === 'uninstall' || !can(s, 'progress')) refreshContent(a.id);
  } catch (e) {
    console.warn('addon store', action, e && e.message);
    // an error the addon threw is written for the user; a timeout or a refusal of Hex is not
    toast(e && e.fromAddon ? speaker(a.id) + ' · ' + e.message : whyNot(e), 5000);
  }
}

function confirmUninstall(g) {
  openMenu(null, [
    { label: t('ask.cancel'), run: () => {} },
    { label: t('addon.store.uninstall'), run: () => storeAction(g.id, 'uninstall') },
  ], { at: centre(), title: t('addon.store.uninstallAsk', { t: g.title }) });
}

/** "Downloading · 42% · 12 MB/s" for a download. */
export function downloadText(d) {
  const pct = d.bytesTotal && d.bytesDone != null ? percent(Math.floor((d.bytesDone / d.bytesTotal) * 100)) : '';
  return [t('addon.store.s.' + d.state), OVER.includes(d.state) ? '' : pct, d.speedBps ? t('addon.store.speed', { s: fmtSize(d.speedBps) }) : ''].filter(Boolean).join(' · ');
}

/** The "…" menu of a store's game: only what the store declared, and only what makes sense now. */
export function storeMenuItems(g) {
  const a = addonById(g.addon.id), s = storeDef(a, g.addon.store), d = downloadOf(g.id);
  if (!s) return [{ label: t('addon.failed'), run: () => {} }];
  const item = (action, label) => ({ label: t(label), run: () => storeAction(g.id, action) });
  const list = [];
  const busy = d && !OVER.includes(d.state);
  if (busy) for (const x of d.actions) list.push(item(x.action, 'addon.store.' + x.action));
  if (g.installed && can(s, 'launch')) list.push(item('launch', 'play.play'));
  if (!busy) {
    if (!g.installed && can(s, 'install')) list.push(item('install', 'play.install'));
    if (g.installed && g.addon.updateAvailable && can(s, 'update')) list.push(item('update', 'addon.store.update'));
    if (g.installed && can(s, 'move')) list.push(item('move', 'addon.store.move'));
    if (g.installed && can(s, 'uninstall')) list.push({ label: t('addon.store.uninstall') + '…', run: () => confirmUninstall(g) });
  }
  return list.length ? list : [{ label: t('addon.store.nothing'), run: () => {} }];
}

/** Enter / A on a store's game: play it, install it, or show what is going on. */
export function activateStoreGame(g) {
  const s = storeDef(addonById(g.addon.id), g.addon.store), d = downloadOf(g.id);
  if (d && !OVER.includes(d.state)) return openMenu(null, storeMenuItems(g), { at: centre(), title: g.title + '  ·  ' + downloadText(d) });
  if (g.installed && can(s, 'launch')) return storeAction(g.id, 'launch');
  if (!g.installed && can(s, 'install')) return storeAction(g.id, 'install');
  return openMenu(null, storeMenuItems(g), { at: centre(), title: g.title });
}

setStoreMenu(storeMenuItems);
