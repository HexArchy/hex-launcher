// Addons, host side. The addon's own JavaScript runs in a sandboxed frame + worker (see addon-runtime/frame.js and docs/addons.md):
// it has no access to this page or to the backend. Everything below treats what comes out of it as untrusted data:
//  - every call it makes goes to the backend gate (`addons_call`: permissions, rate limits, quotas);
//  - everything it returns for display goes through `addons_sanitize` first and is rendered as plain text / an image;
//  - every request to it has a timeout; a slow or crashing addon is dropped (its frame is removed) and, after three strikes, switched off.
import { api, isTauri } from './ipc.js';
import { state, set, gameById } from './state.js';
import { lang, t } from './i18n.js';
import { toast } from './parts/toast.js';

const HOST = 'http://hexaddon.localhost/';
const CALL_TIMEOUT = 5000;
const BOOT_TIMEOUT = 6000;
const PING_TIMEOUT = 4000;
const MAX_MSG = 100000;
const THEME_VARS = ['--bg-base', '--bg-layer', '--bg-plain', '--bg-settings', '--accent', '--accent-ink', '--tint'];

/** A manifest string: plain, or { ru, en }. */
export const loc = (x) => (typeof x === 'string' ? x : x ? x[lang()] || x.en || Object.values(x)[0] || '' : '');
export const assetUrl = (id, path) => (path ? HOST + id + '/' + path.split('/').map(encodeURIComponent).join('/') : null);
const artUrl = (id, art) => (!art ? null : art.startsWith('data:') ? art : assetUrl(id, art));
export const addonById = (id) => state.addons.find((a) => a.id === id) || null;
export const isAddonGame = (g) => !!(g && g.addon);
const granted = (a, name) => a.permissions.some((p) => p.name === name && p.granted);
export const hasPerm = granted;

const boxes = new Map();   // addon id -> { id, frame, pend: Map, seq, ready, up, timer }

// ---------------------------------------------------------------- sandbox frames

function startBox(id) {
  const frame = document.createElement('iframe');
  frame.setAttribute('sandbox', 'allow-scripts');   // no allow-same-origin: an opaque origin, no storage, no parent access
  frame.setAttribute('aria-hidden', 'true');
  frame.setAttribute('referrerpolicy', 'no-referrer');
  frame.setAttribute('allow', '');
  frame.tabIndex = -1;
  frame.inert = true;
  frame.className = 'addon-frame';
  frame.src = HOST + id + '/frame.html';
  const b = { id, frame, pend: new Map(), seq: 0, dead: false };
  b.ready = new Promise((res, rej) => { b.up = res; b.fail = rej; });
  b.ready.catch(() => {});
  b.timer = setTimeout(() => crash(b, 'did not start in time'), BOOT_TIMEOUT);
  boxes.set(id, b);
  document.body.append(frame);
  return b;
}

function killBox(b, why) {
  if (b.dead) return;
  b.dead = true;
  clearTimeout(b.timer);
  clearTimeout(b.pingTimer);
  if (boxes.get(b.id) === b) boxes.delete(b.id);
  b.frame.remove();   // the worker inside goes with it, whatever it was doing
  b.fail(new Error(why || 'stopped'));
  for (const p of b.pend.values()) { clearTimeout(p.timer); p.reject(new Error(why || 'stopped')); }
  b.pend.clear();
}

/** A timeout / crash: drop the frame, tell the backend. Three strikes in ten minutes and the addon is switched off. */
async function crash(b, reason) {
  if (b.dead) return;
  killBox(b, reason);
  let off = false;
  try { off = await api.addonsStrike(b.id, reason); } catch (e) { console.error(e); }
  if (off) {
    await loadAddons(b.id);
    const a = addonById(b.id);
    toast(t('addon.autoOff', { n: a ? loc(a.name) : b.id }), 6000);
  }
}

/** Watchdog: a worker that answered and then spins (while(true), a heavy timer) cannot answer a ping. Asked after every content refresh and
 *  once a minute while any sandbox lives (no timer at all when none does); an addon that stays silent is dropped like a timed-out one. */
let dog = 0;
function checkBoxes() {
  for (const b of boxes.values()) {
    if (b.dead || !b.isReady || b.pingTimer || b.pend.size) continue;   // a pending invoke has its own timeout
    b.pingTimer = setTimeout(() => crash(b, 'not responding'), PING_TIMEOUT);
    post(b, { t: 'ping' });
  }
  if (boxes.size && !dog) dog = setInterval(checkBoxes, 60000);
  else if (!boxes.size && dog) { clearInterval(dog); dog = 0; }
}

const post = (b, m) => { try { b.frame.contentWindow.postMessage(m, '*'); } catch (e) { /* frame gone */ } };

function errOf(e) {
  if (e && typeof e === 'object' && e.code) return { code: String(e.code), message: String(e.message || '') };
  return { code: 'failed', message: String(e && e.message ? e.message : e) };
}

async function onCall(b, m) {
  const reply = (ok, extra) => post(b, { t: 'reply', id: m.id, ok, ...extra });
  try {
    if (typeof m.method !== 'string' || m.method.length > 40) throw { code: 'bad_params', message: 'method' };
    const params = m.params && typeof m.params === 'object' ? m.params : {};
    if (JSON.stringify(params).length > MAX_MSG) throw { code: 'bad_params', message: 'message too large' };
    const r = await api.addonsCall(b.id, m.method, params);
    if (r.effect) showEffect(b.id, r.effect);
    reply(true, { value: r.value });
  } catch (e) {
    reply(false, { error: errOf(e) });
  }
}

/** toast / notify from an addon: one quiet line, always with the addon's name in front. */
function showEffect(id, fx) {
  const a = addonById(id);
  const who = a ? loc(a.name) : id;
  if (fx.kind === 'toast') toast(who + ' · ' + fx.text);
  else if (fx.kind === 'notify') toast(who + ' · ' + fx.title + (fx.body ? ': ' + fx.body : ''), 5000);
}

function onMessage(e) {
  let b = null;
  for (const x of boxes.values()) if (x.frame.contentWindow === e.source) { b = x; break; }
  if (!b || b.dead) return;   // only our own frames count
  const m = e.data;
  if (!m || typeof m !== 'object' || typeof m.t !== 'string') return;
  switch (m.t) {
    case 'frame':
      api.addonsEntry(b.id).then((code) => post(b, { t: 'boot', code })).catch((err) => crash(b, 'entry: ' + errOf(err).message));
      break;
    case 'ready': clearTimeout(b.timer); b.isReady = true; b.up(); break;
    case 'pong': clearTimeout(b.pingTimer); b.pingTimer = 0; break;
    case 'fatal': crash(b, String(m.error || 'error').slice(0, 120)); break;
    case 'call': if (typeof m.id === 'number') onCall(b, m); break;
    case 'result': {
      const p = b.pend.get(m.id);
      if (!p) break;
      b.pend.delete(m.id);
      clearTimeout(p.timer);
      if (m.ok) p.resolve(m.value); else p.reject(new Error(String(m.error || 'failed').slice(0, 160)));
      break;
    }
    default: break;
  }
}
window.addEventListener('message', onMessage);

/** Ask an addon's handler something. Rejects on timeout (and then the frame is dropped: the addon cannot hold the UI). */
export async function invoke(id, method, params = {}, ms = CALL_TIMEOUT) {
  if (!isTauri) return (await import('./mockaddons.js')).mockHandle(id, method, params);
  const a = addonById(id);
  if (!a || !a.enabled || !a.hasEntry) throw new Error('addon is off');
  const b = boxes.get(id) || startBox(id);
  await b.ready;
  return new Promise((resolve, reject) => {
    const seq = ++b.seq;
    const timer = setTimeout(() => { b.pend.delete(seq); reject(new Error('timeout')); crash(b, method + ' took more than ' + ms / 1000 + ' s'); }, ms);
    b.pend.set(seq, { resolve, reject, timer });
    post(b, { t: 'invoke', id: seq, method, params });
  });
}

// ---------------------------------------------------------------- list, content

let busy = false, wantAll = false;
const want = new Set();
const content = new Map();   // addon id -> { secs, lib }: what each addon last answered
const seenVer = new Map();   // addon id -> installed version (a changed version means new code: the old sandbox goes)

/** Reloads the list. `only` = the addon that changed (its content is asked again, the others keep their last answer). */
export async function loadAddons(only) {
  let list = [];
  try { list = await api.addonsList(); } catch (e) { console.error(e); }
  set({ addons: list, addonVer: state.addonVer + 1 });
  for (const b of [...boxes.values()]) {
    const a = list.find((x) => x.id === b.id);
    if (!a || !a.enabled || !a.hasEntry || (seenVer.has(b.id) && seenVer.get(b.id) !== a.version)) killBox(b, 'off');
  }
  seenVer.clear();
  for (const a of list) seenVer.set(a.id, a.version);
  loadAddonTheme();   // a theme add-on that was switched off or lost its permission is dropped by the backend: drop its colours too
  refreshContent(only);
}

/** One list item (a tile or a library game of an addon) as a Game-shaped object the Home row and the library already know how to draw. */
function toGame(a, kind, sourceId, it) {
  if (it.game) {   // a reference to a real library game: shown as that game, with all its normal behaviour
    const real = gameById(it.game);
    if (real) return real;
  }
  const art = artUrl(a.id, it.art);
  return {
    id: `addon:${a.id}:${kind}:${sourceId}:${it.id}`,
    addon: { id: a.id, kind, source: sourceId, itemId: it.id, launch: it.launch || null, subtitle: it.subtitle || '' },
    source: 'custom', title: it.title, installed: true, owned: true, installDir: null, sizeBytes: null, playtimeSecs: 0, lastPlayed: null,
    cover: art, square: art, hero: null, heroes: [], logo: null, icon: null, favorite: false, hidden: false, status: null, collections: [], addedAt: null, exeHint: null,
  };
}

/** Asks one addon for its home sections and library games. */
async function askAddon(a) {
  const secs = {}, lib = [];
  if (a.hasEntry && granted(a, 'home.sections')) {
    for (const s of a.contributes.homeSections) {
      try {
        const raw = await invoke(a.id, 'home.section', { section: s.id, lang: lang() });
        const items = await api.addonsSanitize(a.id, 'tiles', raw);
        secs[`addon:${a.id}:${s.id}`] = { addon: a.id, title: loc(s.title), items: items.map((it) => toGame(a, 'home', s.id, it)) };
      } catch (e) { console.warn('addon', a.id, 'home.section', e && e.message); }
    }
  }
  if (a.hasEntry && granted(a, 'library.source')) {
    for (const s of a.contributes.librarySources) {
      try {
        const raw = await invoke(a.id, 'library.games', { source: s.id, lang: lang() });
        const items = await api.addonsSanitize(a.id, 'games', raw);
        for (const it of items) lib.push(toGame(a, 'lib', s.id, it));
      } catch (e) { console.warn('addon', a.id, 'library.games', e && e.message); }
    }
  }
  return { secs, lib };
}

/** Asks the enabled addons (in parallel, each with a timeout) for their home sections and library games: all of them, or just `only`. */
export async function refreshContent(only) {
  if (only) want.add(only); else wantAll = true;
  if (busy) return;   // the running pass picks the request up when it is done
  busy = true;
  try {
    while (wantAll || want.size) {
      const all = wantAll, ids = new Set(want);
      wantAll = false; want.clear();
      const list = state.addons.filter((a) => a.enabled && (all || ids.has(a.id)));
      for (const id of [...content.keys()]) { const a = addonById(id); if (!a || !a.enabled) content.delete(id); }
      await Promise.all(list.map(async (a) => { content.set(a.id, await askAddon(a)); }));
      const secs = {}, lib = [];
      for (const c of content.values()) { Object.assign(secs, c.secs); lib.push(...c.lib); }
      set({ addonSections: secs, addonGames: lib, games: [...state.games.filter((g) => !g.addon), ...lib], libVer: state.libVer + 1 });
    }
  } finally {
    busy = false;
  }
  checkBoxes();
}

/** Enter / A on a tile or library game that belongs to an addon. Returns true when it was one. */
export async function activateAddonGame(g) {
  const x = g && g.addon;
  if (!x) return false;
  try {
    if (x.launch) { await api.addonsLaunch(x.id, x.launch); return true; }
    const r = await invoke(x.id, 'tile.activate', { section: x.source, item: x.itemId });
    await applyResult(x.id, r);
  } catch (e) { console.warn('addon activate', e && e.message); toast(t('addon.failed')); }
  return true;
}

/** What an addon handler may answer to an action: { toast }, { play: <library game id> } (needs games.read), { launch: {url} }. */
async function applyResult(id, r) {
  if (!r || typeof r !== 'object') return;
  const a = addonById(id);
  const who = a ? loc(a.name) : id;
  if (typeof r.toast === 'string') toast(who + ' · ' + r.toast.replace(/[\u0000-\u001f]/g, ' ').slice(0, 120));
  if (r.launch && typeof r.launch === 'object') await api.addonsLaunch(id, r.launch);
  if (typeof r.play === 'string' && a && granted(a, 'games.read') && gameById(r.play)) (await import('./actions.js')).play(r.play);
}

/** Actions addons add to "Управление игрой": [{ addon, id, label }]. */
export function gameActionRows() {
  const out = [];
  for (const a of state.addons) {
    if (!a.enabled || !a.hasEntry || !granted(a, 'game.actions')) continue;
    for (const x of a.contributes.gameActions) out.push({ addon: a.id, addonName: loc(a.name), id: x.id, label: loc(x.title) });
  }
  return out;
}

export async function runGameAction(act, g) {
  const a = addonById(act.addon);
  const game = a && granted(a, 'games.read') ? { id: g.id, title: g.title, source: g.source, installed: !!g.installed } : { id: g.id };
  try { await applyResult(act.addon, await invoke(act.addon, 'game.action', { action: act.id, game })); }
  catch (e) { console.warn('addon action', e && e.message); toast(t('addon.failed')); }
}

// ---------------------------------------------------------------- themes

export function applyAddonTheme(theme) {
  const st = document.documentElement.style;
  for (const v of THEME_VARS) st.removeProperty(v);
  if (theme && theme.vars) for (const [k, v] of Object.entries(theme.vars)) if (THEME_VARS.includes(k)) st.setProperty(k, v);
}

export async function loadAddonTheme() {
  try { applyAddonTheme(await api.addonsActiveTheme()); } catch (e) { console.error(e); }
}

// ---------------------------------------------------------------- user actions (settings)

export async function installFrom(path) {
  const r = await api.addonsInstall(path);
  const b = r && boxes.get(r.id);
  if (b) killBox(b, 'replaced');   // new files: the old code must not keep running
  await loadAddons(r && r.id);
  return r;
}

export async function setEnabled(id, on) {
  await api.addonsSetEnabled(id, on);
  await loadAddons(id);
}

export async function setPermission(id, perm, on) {
  await api.addonsSetPermission(id, perm, on);
  await loadAddons(id);
}

export async function grantAndEnable(id) {
  await api.addonsGrantAll(id);
  await api.addonsSetEnabled(id, true);
  await loadAddons(id);
}

export async function removeAddon(id) {
  const b = boxes.get(id);
  if (b) killBox(b, 'removed');
  await api.addonsRemove(id);
  await loadAddons(id);
}

export async function setSetting(id, key, value) {
  await api.addonsSetSetting(id, key, value);
  await loadAddons(id);
}

/** Boot: the list, then (after the first screen is up) the sandboxes and their content. */
export function bootAddons() {
  loadAddonTheme();
  const go = () => loadAddons();
  if (typeof requestIdleCallback === 'function') requestIdleCallback(go, { timeout: 2500 }); else setTimeout(go, 800);
}
