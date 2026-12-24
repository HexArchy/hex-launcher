// Addons, host side. The addon's own JavaScript runs in a sandboxed frame + worker (see addon-runtime/frame.js and docs/addons.md):
// it has no access to this page or to the backend. Everything below treats what comes out of it as untrusted data:
//  - every call it makes goes to the backend gate (`addons_call`: permissions, rate limits, quotas);
//  - everything it returns for display goes through `addons_sanitize` first and is rendered as plain text / an image;
//  - every request to it has a timeout; a slow or crashing addon is dropped (its frame is removed) and, after three strikes, switched off.
import { api, isTauri } from './ipc.js';
import { state, set, gameById, composeGames, registerHomeRows, isAddonRow } from './state.js';
import { storeTitle } from './edits.js';
import { loadAddonTheme } from './addontheme.js';
import { lang, t } from './i18n.js';
import { toast } from './parts/toast.js';
import { everySeen } from './parts/quiet.js';
import { openMenu } from './parts/menu.js';
import { storeGames, storesOf, activateStoreGame, forgetStores } from './addonstores.js';
import { bindAddonEvents } from './addonevents.js';
import { bootDev } from './addondev.js';
import { loadUpdates, bootUpdates } from './addonupdates.js';

// Windows (WebView2) and Android serve custom protocols as http://<scheme>.localhost/, WebKit (Linux, macOS) as <scheme>://localhost/
const HOST = location.protocol === 'tauri:' ? 'hexaddon://localhost/' : 'http://hexaddon.localhost/';
const CALL_TIMEOUT = 5000;
const BOOT_TIMEOUT = 6000;
const PING_TIMEOUT = 4000;
const MAX_MSG = 100000;

/** A manifest string: plain, or { ru, en }. */
const near = (x, l) => x[l] || x[Object.keys(x).find((k) => k.slice(0, 2) === l.slice(0, 2))];   // `pt` serves pt-BR too
export const loc = (x) => (typeof x === 'string' ? x : x ? near(x, lang()) || x.en || Object.values(x)[0] || '' : '');
export const assetUrl = (id, path) => (path ? HOST + id + '/' + path.split('/').map(encodeURIComponent).join('/') : null);
export const artUrl = (id, art) => (!art ? null : art.startsWith('data:') ? art : assetUrl(id, art));
export const addonById = (id) => state.addons.find((a) => a.id === id) || null;
export const isAddonGame = (g) => !!(g && g.addon);
const granted = (a, name) => a.permissions.some((p) => p.name === name && p.granted);
export const hasPerm = granted;

const boxes = new Map();   // addon id -> sandbox record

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
  if (trials.has(b.id) && !b.isReady) return;   // a new version that does not start: firstStart() brings the old one back
  const dev = addonById(b.id);
  if (state.addonDev && dev && dev.devPath) toast(loc(dev.name) + ' · ' + reason, 7000);   // the author is watching: show the error itself
  let off = false;
  try { off = await api.addonsStrike(b.id, reason); } catch (e) { console.error(e); }
  if (off) {
    await loadAddons(b.id);
    const a = addonById(b.id);
    toast(t('addon.autoOff', { n: a ? loc(a.name) : b.id }), 6000);
  }
}

/** Watchdog: a worker that answered and then spins (while(true), a heavy timer) cannot answer a ping. Asked after every content refresh and
 *  once a minute while any sandbox lives and Hex can be seen; an addon that stays silent is dropped like a timed-out one. */
let dog = 0;
function checkBoxes() {
  for (const b of boxes.values()) {
    if (b.dead || !b.isReady || b.pingTimer || b.pend.size) continue;   // a pending invoke has its own timeout
    b.pingTimer = setTimeout(() => crash(b, 'not responding'), PING_TIMEOUT);
    post(b, { t: 'ping' });
  }
  if (boxes.size && !dog) dog = everySeen(checkBoxes, 60000);
  else if (!boxes.size && dog) { dog(); dog = 0; }
}

/** Updated add-ons whose new version has not started yet. */
const trials = new Set();
/** Starts the new version of an updated add-on. True: it runs and stays. False: it did not start and the version before is back, as it was. */
export async function firstStart(id) {
  restart(id);
  trials.add(id);
  let ok = true;
  const a = await api.addonsList().then((l) => l.find((x) => x.id === id));
  if (a && a.hasEntry && !a.enabled) { trials.delete(id); await loadAddons(id); return true; }   // off: the first start decides, whenever it comes
  if (a && a.hasEntry) {
    set({ addons: state.addons.map((x) => (x.id === id ? a : x)) });   // the frame boots with the new version's API number and events
    seenVer.set(id, a.version);
    try { if (isTauri) await (boxes.get(id) || startBox(id)).ready; else await invoke(id, 'start'); } catch (e) { console.warn('addon', id, 'does not start', e && e.message); ok = false; }
  }
  trials.delete(id);
  try { ok = !(await api.addonsUpdateResult(id, ok)); } catch (e) { console.error(e); }
  await loadAddons(id);
  return ok;
}
/** Updates whose first start is still to come: Hex was closed in between, or the add-on was off. */
async function finishTrials() {
  for (const id of state.addonUpdates.trials) {
    const a = addonById(id);
    if (!a || !a.enabled || trials.has(id)) continue;
    if (!(await firstStart(id))) { const old = addonById(id); if (old) toast(t('adu.back', { n: loc(old.name), v: old.version }), 9000); }
  }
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

/** Who a message is from: the word "add-on" and its name, so that no add-on can speak as Hex, whatever it calls itself. */
export const speaker = (id) => { const a = addonById(id); return t('addon.from', { n: a ? loc(a.name) : id }); };

/** toast / notify from an addon: one quiet line, always with its speaker in front. */
function showEffect(id, fx) {
  const who = speaker(id);
  if (fx.kind === 'toast') toast(who + ' · ' + fx.text);
  else if (fx.kind === 'refresh') refreshContent(id);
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
      api.addonsEntry(b.id).then((code) => {
        const a = addonById(b.id);
        post(b, { t: 'boot', code, api: a ? a.apiVersion : 1, events: (a && a.contributes.events) || [], dev: state.addonDev });
      }).catch((err) => crash(b, 'entry: ' + errOf(err).message));
      break;
    case 'ready': clearTimeout(b.timer); b.isReady = true; b.up(); break;
    case 'pong': clearTimeout(b.pingTimer); b.pingTimer = 0; break;
    case 'fatal': crash(b, String(m.error || 'error').slice(0, 160)); break;
    case 'call': if (typeof m.id === 'number') onCall(b, m); break;
    case 'result': {
      const p = b.pend.get(m.id);
      if (!p) break;
      b.pend.delete(m.id);
      clearTimeout(p.timer);
      if (m.ok) p.resolve(m.value);
      else {
        if (state.addonDev) api.addonsDevNote(b.id, 'error', p.method + ': ' + String(m.where || m.error || 'failed').slice(0, 400)).catch(() => {});
        p.reject(Object.assign(new Error(String(m.error || 'failed').replace(/[\u0000-\u001f\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g, ' ').slice(0, 160)), { fromAddon: true }));
      }
      break;
    }
    default: break;
  }
}
window.addEventListener('message', onMessage);

/** Ask an addon's handler something. Rejects on timeout (and then the frame is dropped: the addon cannot hold the UI). */
export async function invoke(id, method, params = {}, ms = CALL_TIMEOUT) {
  if (!isTauri) return (await import('../mockaddons.js')).mockHandle(id, method, params);
  const a = addonById(id);
  if (!a || !a.enabled || !a.hasEntry) throw new Error('addon is off');
  const b = boxes.get(id) || startBox(id);
  await b.ready;
  return new Promise((resolve, reject) => {
    const seq = ++b.seq;
    const timer = setTimeout(() => { b.pend.delete(seq); reject(new Error('timeout')); crash(b, method + ' took more than ' + ms / 1000 + ' s'); }, ms);
    b.pend.set(seq, { resolve, reject, timer, method });
    post(b, { t: 'invoke', id: seq, method, params });
  });
}

/** An event for an addon (already checked and reduced by the backend). It starts the sandbox when needed and expects no answer. */
export async function deliver(id, name, data) {
  if (!isTauri) return;
  const a = addonById(id);
  if (!a || !a.enabled || !a.hasEntry) return;
  const b = boxes.get(id) || startBox(id);
  try { await b.ready; post(b, { t: 'event', name, data }); } catch (e) { console.warn('addon', id, name, e && e.message); }
}

/** Drops the running code of an addon; the next question starts the new one. */
export function restart(id) { const b = boxes.get(id); if (b) killBox(b, 'reloaded'); }

/** Tells the developer when entries of an answer were dropped: otherwise a tile that does not appear is a riddle. */
export function note(a, method, raw, kept) {
  if (!state.addonDev) return;
  const given = Array.isArray(raw) ? raw : raw && Array.isArray(raw.items) ? raw.items : null;
  const say = (text) => api.addonsDevNote(a.id, 'warn', method + ': ' + text).catch(() => {});
  if (!given) say('the answer is not a list ([...] or { items: [...] })');
  else if (given.length > kept.length) {
    const lost = given.find((x) => !kept.some((k) => k.id === (x && x.id)));
    say(`${given.length - kept.length} of ${given.length} entries were dropped, for example ${String(JSON.stringify(lost)).slice(0, 200)}. An entry needs an id (letters, digits, . _ : -), a title, and where required a launch target Hex allows.`);
  }
  const bad = kept.find((k) => k.refused);
  if (bad) say(`the link of "${bad.id}" is not opened: it does more than show a page. To start a game of the library answer { game: "<id>" } on the tile or { play: "<id>" } (needs games.read)`);
}

// ---------------------------------------------------------------- list, content

// Off until the user turns a row on in "Arrange Home". An add-on that runs from its author's folder shows its row at once: they are there to look at it.
registerHomeRows(() => Object.entries(state.addonSections).filter(([id]) => isAddonRow(id)).map(([id, s]) => {
  const a = addonById(s.addon);
  return { id, label: s.title, games: () => (s.items || []).slice(), on: !!(a && a.devPath) };
}));

let busy = false, wantAll = false;
const want = new Set();
const content = new Map();   // addon id -> { secs, lib }: what each addon last answered
const seenVer = new Map();   // addon id -> installed version (a changed version means new code: the old sandbox goes)

/** Reloads the list. `only` = the addon that changed (its content is asked again, the others keep their last answer). */
export async function loadAddons(only) {
  let list;
  try { list = await api.addonsList(); } catch (e) { console.error(e); return false; }   // the running add-ons stay as they are
  set({ addons: list, addonVer: state.addonVer + 1 });
  for (const b of [...boxes.values()]) {
    const a = list.find((x) => x.id === b.id);
    if (!a || !a.enabled || !a.hasEntry || (seenVer.has(b.id) && seenVer.get(b.id) !== a.version)) killBox(b, 'off');
  }
  seenVer.clear();
  for (const a of list) seenVer.set(a.id, a.version);
  try { set({ addonBroken: await api.addonsBroken() }); } catch (e) { console.error(e); }
  api.addonsWarnings().then(tellWarnings).catch(() => {});
  await loadProviders();
  await loadUpdates();
  await finishTrials();
  syncTasks();
  forgetStores();

  loadAddonTheme();   // the backend drops a theme addon that was switched off, so its colours must go too
  refreshContent(only);
  return true;
}

/** Why an add-on is stopped, as one line; with its name `n` where the line stands alone. */
export function stopText(why, n) {
  const text = t('adu.stop.' + (['stolen-key', 'harmful', 'unsafe'].includes(why) ? why : 'other'));
  return n ? n + '. ' + text : text;
}

/** What happened to the file with the user's choices about add-ons, each kind once and in its own words (restored, lost, not saved). */
const warned = new Set();
function tellWarnings(list) {
  for (const w of list || []) {
    const once = w.kind === 'stopped' ? w.message : w.kind;
    if (warned.has(once)) continue;
    warned.add(once);
    const [id, why] = w.message.split(':'), a = addonById(id);
    toast(w.kind === 'stopped' ? stopText(why, a ? loc(a.name) : id) : t('addon.state.' + w.kind), 9000);
  }
}

/** A deal of a store source as a tile: "-50% · 7.50 EUR" under the title, the https page of the offer as its target. */
export function storeTile(a, sourceId, it) {
  const price = it.price != null && it.currency ? `${it.price.toFixed(2)} ${it.currency}` : '';
  const sub = [it.discount ? `−${it.discount}%` : '', price].filter(Boolean).join(' · ');
  return toGame(a, 'deal', sourceId, { id: it.id, title: it.title, subtitle: sub, art: it.art, launch: it.url ? { url: it.url } : null });
}

/** One list item (a tile or a library game of an addon) as a Game-shaped object the Home row and the library can draw. */
export function toGame(a, kind, sourceId, it) {
  if (it.game) {   // a reference to a real library game: shown as that game, with all its normal behaviour
    const real = gameById(it.game);
    if (real && !real.hidden) return real;
  }
  const art = artUrl(a.id, it.art);
  return {
    id: `addon:${a.id}:${kind}:${sourceId}:${it.id}`,
    addon: { id: a.id, kind, source: sourceId, itemId: it.id, launch: it.launch || null, refused: !!it.refused, subtitle: it.subtitle || '' },
    source: 'custom', title: it.title, installed: true, owned: true, installDir: null, sizeBytes: null, playtimeSecs: 0, lastPlayed: null,
    cover: art, square: art, hero: null, heroes: [], logo: null, icon: null, favorite: false, hidden: false, status: null, collections: [], addedAt: null, exeHint: null,
  };
}

// ---------------------------------------------------------------- opening a launch target

/** Asks before a program of an addon starts for the first time: whose it is and the whole command, once per command. */
function confirmCommand(id, cmd, pressedAt) {
  return new Promise((resolve) => {
    openMenu(null, [
      { label: t('ask.cancel'), run: () => resolve(false) },
      { label: t('addon.exe.run'), run: () => resolve(true) },
    ], { pressedAt, full: true, title: t('addon.exe.ask', { n: loc((addonById(id) || {}).name) || id }) + '\n\n' + cmd, onclose: () => setTimeout(resolve, 0, false) });   // the menu closes before the chosen item runs
  });
}

/** Why something the user pressed did not open, in the user's words. */
export function whyNot(e) {
  const m = String((e && e.message) || e), code = (e && e.code) || '';
  if (code === 'link_refused' || m.startsWith('link_refused')) return t('addon.linkRefused');
  if (/program/.test(m)) return t('addon.exe.fail');
  return t('addon.failed');
}

/** A page opens at once; a program needs the user's yes on its first start (the backend insists on it). */
export async function openTarget(id, launch, pressedAt = performance.now()) {
  try { await api.addonsLaunch(id, launch); }
  catch (e) {
    const m = String((e && e.message) || e);
    if (!m.startsWith('needs_confirm:')) throw e;
    if (await confirmCommand(id, m.slice('needs_confirm:'.length), pressedAt)) await api.addonsLaunch(id, launch, true);
  }
}

// ---------------------------------------------------------------- integration providers (docs/addons.md, "Replacing an integration")

const provCache = new Map();   // integration id -> { addon, games }: the last good answer of an overriding addon

export async function loadProviders() {
  let list = [];
  try { list = await api.addonsProviders(); } catch (e) { console.error(e); }
  set({ providers: list });
  return list;
}

/** One game of an overriding addon, shaped like a library game of that integration. */
function providerGame(a, builtin, g) {
  const art = (s) => artUrl(a.id, s);
  const cover = art(g.art && g.art.cover), square = art(g.art && g.art.square) || cover;
  return {
    id: `addon:${a.id}:prov:${builtin}:${g.id}`,
    addon: { id: a.id, kind: 'provider', provider: builtin, itemId: g.id, launch: g.launch || null, subtitle: g.subtitle || '' },
    source: builtin, title: g.title, installed: !!g.installed, owned: true, installDir: null, sizeBytes: null, playtimeSecs: 0, lastPlayed: null,
    cover, square, hero: art(g.art && g.art.hero), heroes: [], logo: art(g.art && g.art.logo), icon: art(g.art && g.art.icon),
    favorite: false, hidden: false, status: null, collections: [], addedAt: null, exeHint: null,
  };
}

/** One failure of an overriding addon: the built-in code stays (or comes back) for this call; three in ten minutes switch back for good. */
async function providerFailed(p, e) {
  console.warn('addon provider', p.id, e && e.message);
  let off = false;
  try { off = await api.addonsProviderFailed(p.id, String((e && e.message) || e).slice(0, 100)); } catch (x) { console.error(x); }
  if (off) {
    await loadProviders();
    toast(t('addon.prov.fellBack', { n: p.name }), 6000);
  }
}

/** Library and art of the integrations an addon answers for. A failing addon never leaves the library empty: its integration keeps the
 *  built-in games for that pass. `ids` = only re-ask the integrations of these addons (the others keep their last answer). */
async function askProviders(ids) {
  const games = [], overridden = [], art = {};
  for (const p of state.providers) {
    const act = p.active;
    if (!act) { provCache.delete(p.id); continue; }
    const a = addonById(act.addon);
    if (!a || !a.enabled) continue;
    const cached = provCache.get(p.id);
    if (cached && cached.addon === a.id && ids && !ids.has(a.id)) {
      if (cached.games) { overridden.push(p.id); games.push(...cached.games); }
      Object.assign(art, cached.art || {});
      continue;
    }
    const entry = { addon: a.id, games: null, art: {} };
    try {
      if (act.capabilities.includes('library')) {
        const raw = await invoke(a.id, 'provider.library', { provider: p.id, lang: lang() });
        const list = await api.addonsProviderSanitize(a.id, p.id, 'library', raw);
        entry.games = list.map((g) => providerGame(a, p.id, g));
        overridden.push(p.id); games.push(...entry.games);
      } else if (act.capabilities.includes('art')) {
        // art only: the built-in games stay, the addon is asked for pictures (at most 60 games per pass, the first failure stops it)
        for (const g of state.baseGames.filter((x) => x.source === p.id && !x.cover).slice(0, 60)) {
          const raw = await invoke(a.id, 'provider.art', { provider: p.id, game: { id: g.id, title: g.title }, lang: lang() });
          const set_ = await api.addonsProviderSanitize(a.id, p.id, 'art', raw);
          const o = {};
          for (const k of ['cover', 'square', 'hero', 'logo']) if (set_[k]) o[k] = artUrl(a.id, set_[k]);
          if (Object.keys(o).length) entry.art[g.id] = o;
        }
        Object.assign(art, entry.art);
      }
      provCache.set(p.id, entry);
      api.addonsProviderOk(p.id).catch(() => {});
    } catch (e) {
      provCache.delete(p.id);
      await providerFailed(p, e);
    }
  }
  return { games, overridden, art };
}

/** Starts a game of an overriding addon: the addon says where (a link), the host checks and opens it. If the addon fails, the built-in
 *  integration's own game with the same title (when there is one) is started instead. */
async function launchProviderGame(x, g) {
  const p = state.providers.find((q) => q.id === x.provider) || { id: x.provider, name: x.provider }, pressedAt = performance.now();
  try {
    let target = x.launch;
    if (!target) {
      const raw = await invoke(x.id, 'provider.launch', { provider: x.provider, game: x.itemId, lang: lang() });
      target = await api.addonsProviderSanitize(x.id, x.provider, 'launch', raw);
    }
    await openTarget(x.id, target, pressedAt);
    api.addonsProviderOk(x.provider).catch(() => {});
  } catch (e) {
    await providerFailed(p, e);
    const real = state.baseGames.find((b) => b.source === x.provider && storeTitle(b).toLowerCase() === String(g.title).toLowerCase());
    if (real) { try { await (real.installed ? api.play(real.id) : api.install(real.id)); return; } catch (err) { console.error(err); } }
    toast(t('addon.failed'));
  }
}

/** Switch an integration to an addon (the UI has shown the warning) or back to the built-in one. */
export async function setOverride(builtin, addon) {
  await api.addonsSetOverride(builtin, addon, true);
  await loadAddons(addon);
}

export async function clearOverride(builtin) {
  await api.addonsClearOverride(builtin);
  provCache.delete(builtin);
  await loadAddons();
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
        note(a, 'home.section', raw, items);
      } catch (e) { console.warn('addon', a.id, 'home.section', e && e.message); }
    }
  }
  if (a.hasEntry && granted(a, 'store.data')) {
    for (const s of (a.contributes.storeSources || []).filter((x) => x.kind === 'deals')) {
      try {
        const raw = await invoke(a.id, 'store.data', { source: s.id, lang: lang() });
        const items = await api.addonsSanitizeRich(a.id, 'store', raw);
        secs[`addon:${a.id}:store:${s.id}`] = { addon: a.id, title: loc(s.title), items: items.map((it) => storeTile(a, s.id, it)) };
      } catch (e) { console.warn('addon', a.id, 'store.data', e && e.message); }
    }
  }
  if (a.hasEntry && granted(a, 'library.source')) {
    for (const s of a.contributes.librarySources) {
      try {
        const raw = await invoke(a.id, 'library.games', { source: s.id, lang: lang() });
        const items = await api.addonsSanitize(a.id, 'games', raw);
        for (const it of items) lib.push(toGame(a, 'lib', s.id, it));
        note(a, 'library.games', raw, items);
      } catch (e) { console.warn('addon', a.id, 'library.games', e && e.message); }
    }
  }
  if (storesOf(a).length) lib.push(...await storeGames(a));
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
      const prov = await askProviders(all ? null : ids);
      set({ addonSections: secs, addonGames: lib, providerGames: prov.games, overridden: prov.overridden, artOverrides: prov.art });
      set({ games: composeGames(), libVer: state.libVer + 1 });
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
  if (x.kind === 'store') { activateStoreGame(g); return true; }
  if (x.kind === 'provider') { await launchProviderGame(x, g); return true; }
  try {
    if (x.launch) { await openTarget(x.id, x.launch); return true; }
    if (x.refused) { toast(t('addon.linkRefused'), 5000); return true; }
    if (x.kind === 'deal') return true;   // an offer without a page
    const pressedAt = performance.now();
    const r = await invoke(x.id, 'tile.activate', { section: x.source, item: x.itemId });
    await applyResult(x.id, r, pressedAt);
  } catch (e) { console.warn('addon activate', e && e.message); toast(whyNot(e)); }
  return true;
}

/** What an addon handler may answer to something the user pressed: { toast }, { launch }, { play: <library game id> } (needs games.read). */
const applyResult = async (id, r, pressedAt) => follow(id, await api.addonsSanitizeRich(id, 'action', r || {}), pressedAt);

/** Does what a checked answer says. Only ever called right after a press of the user. */
export async function follow(id, r, pressedAt = performance.now()) {
  if (r.toast) toast(speaker(id) + ' · ' + r.toast);
  if (r.refused) toast(t('addon.linkRefused'), 5000);
  if (r.launch) await openTarget(id, r.launch, pressedAt);
  if (r.play) {
    const g = gameById(r.play);
    if (g && g.installed && !g.hidden && !g.addon) (await import('./actions.js')).play(g.id);   // never an install: that takes a press on the game itself
    else toast(t('addon.noGame'));
  }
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
  const game = a && granted(a, 'games.read') ? { id: g.id, title: g.title, source: g.source, installed: !!g.installed } : { id: g.id }, pressedAt = performance.now();
  try { await applyResult(act.addon, await invoke(act.addon, 'game.action', { action: act.id, game }), pressedAt); }
  catch (e) { console.warn('addon action', e && e.message); toast(whyNot(e)); }
}

// ---------------------------------------------------------------- rich capabilities: panels, metadata, commands, hooks, tasks, wallpapers

const gameArg = (a, g) => (granted(a, 'games.read') ? { id: g.id, title: g.title, source: g.source, installed: !!g.installed } : { id: g.id });

/** Metadata from an addon, as a UI-kit tree (the same rows a panel gets). */
function metaNode(md) {
  const rows = [];
  if (md.developer) rows.push({ type: 'row', label: t('addon.meta.developer'), value: md.developer });
  if (md.publisher) rows.push({ type: 'row', label: t('addon.meta.publisher'), value: md.publisher });
  if (md.release) rows.push({ type: 'row', label: t('addon.meta.release'), value: md.release });
  if (md.genres && md.genres.length) rows.push({ type: 'row', label: t('addon.meta.genres'), value: md.genres.join(', ') });
  if (md.description) rows.push({ type: 'text', text: md.description.slice(0, 200), tone: 'normal' });
  return { type: 'stack', children: rows };
}

/** Panels and metadata that addons put on the game page, asked in parallel (each with a timeout): [{ addon, addonName, panel, title, node, game }]. */
export async function gamePanels(g) {
  const out = [];
  if (g.hidden) return out;   // for addons a hidden game is not there
  await Promise.all(state.addons.filter((a) => a.enabled && a.hasEntry).map(async (a) => {
    const game = gameArg(a, g);
    if (granted(a, 'game.panels')) {
      for (const p of a.contributes.gamePanels || []) {
        try {
          const raw = await invoke(a.id, 'game.panel', { panel: p.id, game, lang: lang() });
          if (!raw || !(raw.ui || raw.type)) continue;   // nothing to say about this game: no block
          out.push({ addon: a.id, addonName: loc(a.name), panel: p.id, title: loc(p.title), node: await api.addonsSanitizeRich(a.id, 'panel', raw), game: g });
        } catch (e) { console.warn('addon', a.id, 'game.panel', e && e.message); }
      }
    }
    if (granted(a, 'metadata') && granted(a, 'games.read')) {
      for (const m of a.contributes.metadata || []) {
        try {
          const raw = await invoke(a.id, 'metadata.get', { provider: m.id, game, lang: lang() });
          const node = metaNode(await api.addonsSanitizeRich(a.id, 'metadata', raw));
          if (node.children.length) out.push({ addon: a.id, addonName: loc(a.name), panel: 'meta:' + m.id, title: loc(m.title), node, game: g });
        } catch (e) { console.warn('addon', a.id, 'metadata.get', e && e.message); }
      }
    }
  }));
  const order = new Map(state.addons.map((a, i) => [a.id, i]));
  return out.sort((x, y) => (order.get(x.addon) - order.get(y.addon)) || x.panel.localeCompare(y.panel));
}

/** A button in a panel: the handler gets `{ action }` and answers with a new tree. Returns the entry with the new node (or the old one). */
export async function panelAction(entry, action) {
  try {
    const raw = await invoke(entry.addon, 'game.panel', { panel: entry.panel, game: gameArg(addonById(entry.addon) || {}, entry.game), action, lang: lang() });
    return { ...entry, node: await api.addonsSanitizeRich(entry.addon, 'panel', raw) };
  } catch (e) { console.warn('addon panel action', e && e.message); toast(t('addon.failed')); return entry; }
}

/** The host draws a UI-kit tree with its own settings rows: no addon markup, only text. `act(id)` runs a button. */
export function panelRows(entry, act, keyBase) {
  const rows = [];
  let n = 0;
  const key = () => `${keyBase}-${n++}`;
  const walk = (x) => {
    if (!x || typeof x !== 'object') return;
    switch (x.type) {
      case 'stack': x.children.forEach(walk); break;
      case 'heading': rows.push({ key: key(), kind: 'head', label: x.text }); break;
      case 'text': rows.push({ key: key(), kind: 'info', quiet: x.tone === 'normal', label: x.text }); break;
      case 'row': rows.push({ key: key(), kind: 'status', label: x.label, value: x.value }); break;
      case 'badge': rows.push({ key: key(), kind: 'status', label: x.text, value: '' }); break;
      case 'progress': rows.push({ key: key(), kind: 'status', label: x.label || '', value: Math.round(x.value * 100) + '%' }); break;
      case 'button': rows.push({ key: key(), kind: 'action', label: x.label, run: () => act(x.id) }); break;
      default: break;   // image, divider: nothing in a list of rows
    }
  };
  walk(entry.node);
  return rows;
}

/** A command of an addon (shown on its page in Settings). Answers like an action: { toast, launch, play }. */
export async function runCommand(a, c) {
  const pressedAt = performance.now();
  try {
    const raw = await invoke(a.id, 'command.run', { command: c.id, lang: lang() });
    await follow(a.id, await api.addonsSanitizeRich(a.id, 'command', raw || {}), pressedAt);
  } catch (e) { console.warn('addon command', e && e.message); toast(whyNot(e)); }
}

/** Launch hooks. "before" hooks share a budget of 3 s and never block the launch beyond it; failures are ignored (a slow one is struck
 *  like any slow addon). "after" hooks run in the background. */
export const hasLaunchHooks = () => state.addons.some((a) => a.enabled && a.hasEntry && granted(a, 'launch.hooks') && (a.contributes.launchHooks || []).length);

export async function runLaunchHooks(when, g) {
  if (g.hidden) return;
  const todo = [];
  for (const a of state.addons) {
    if (!a.enabled || !a.hasEntry || !granted(a, 'launch.hooks')) continue;
    for (const h of a.contributes.launchHooks || []) if (h.when === when) todo.push({ a, h });
  }
  let left = 3000;
  const one = async ({ a, h }, ms) => {
    try {
      const raw = await invoke(a.id, 'launch.' + when, { hook: h.id, game: gameArg(a, g), lang: lang() }, ms);
      const r = await api.addonsSanitizeRich(a.id, 'hook', raw);
      if (r.toast) toast(speaker(a.id) + ' · ' + r.toast);
    } catch (e) { console.warn('addon hook', a.id, e && e.message); }
  };
  if (when === 'after') { todo.forEach((x) => one(x, Math.min(x.h.timeoutMs || 1500, 3000))); return; }
  for (const x of todo) {
    const ms = Math.min(x.h.timeoutMs || 1500, left);
    if (ms < 100) break;
    const t0 = Date.now();
    await one(x, ms);
    left -= Date.now() - t0;
  }
}

/** Scheduled tasks: one timer, and only while an enabled addon has granted `background` and declares tasks. The host decides what is due. */
let taskTimer = 0, taskBusy = false;
async function runDueTasks() {
  // "quiet" mode (a game running or the launcher idle): no addon work, the next tick catches up
  if (taskBusy || !isTauri || document.documentElement.classList.contains('quiet')) return;
  taskBusy = true;
  try {
    for (const d of await api.addonsTasksDue()) {
      try { await invoke(d.addon, 'task.run', { task: d.task, lang: lang() }, 8000); } catch (e) { console.warn('addon task', d.addon, e && e.message); }
    }
  } catch (e) { console.warn(e); } finally { taskBusy = false; }
}

function syncTasks() {
  const any = state.addons.some((a) => a.enabled && a.hasEntry && granted(a, 'background') && (a.contributes.tasks || []).length);
  if (any && !taskTimer) taskTimer = everySeen(runDueTasks, 60000);
  else if (!any && taskTimer) { taskTimer(); taskTimer = 0; }
}

/** Wallpapers of addons ([{ addon, addonName, id, name }]); choosing one copies the image into the wallpapers folder (host side). */
export function addonWallpapers() {
  const out = [];
  for (const a of state.addons) {
    if (!a.enabled || !granted(a, 'wallpapers')) continue;
    for (const w of a.contributes.wallpapers || []) out.push({ addon: a.id, addonName: loc(a.name), id: w.id, name: loc(w.name) });
  }
  return out;
}

export const applyAddonWallpaper = (addon, id) => api.addonsWallpaperApply(addon, id);

// ---------------------------------------------------------------- user actions (settings)

export async function installFrom(path, older, other) { return installed(await api.addonsInstall(path, older, other)); }

/** After an install: the old code must not keep running. */
export async function installed(r) {
  if (r) restart(r.id);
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

/** This add-on answers for `builtin` from now on: its permission and the add-on itself are part of that one yes. All of it, or nothing. */
export async function replaceWith(builtin, a) {
  const perm = 'override:' + builtin, had = a.permissions.some((p) => p.name === perm && p.granted);
  try {
    if (!had) await api.addonsSetPermission(a.id, perm, true);
    if (!a.enabled) await api.addonsSetEnabled(a.id, true);
    await setOverride(builtin, a.id);
  } catch (e) {
    if (!a.enabled) await api.addonsSetEnabled(a.id, false).catch(console.error);
    if (!had) await api.addonsSetPermission(a.id, perm, false).catch(console.error);
    await loadAddons(a.id).catch(console.error);
    throw e;
  }
}

/** Hex answers for `builtin` again, and the add-on may no longer. */
export async function giveBack(builtin, id) {
  await clearOverride(builtin);
  await setPermission(id, 'override:' + builtin, false);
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

/** After the first screen is up (main.js): the list, then the sandboxes and their content. */
export async function bootAddons() { await bootDev(); loadAddons(); bindAddonEvents(); bootUpdates(); }
