// "Install the launcher": one question where a launcher is missing, the company's own setup downloaded and checked by the backend
// (crates/hex-downloads/src/clients), its window opened, and then on with what was wanted. Its row stands in the usual list of downloads.
import { api, onLauncherSetupChanged } from './ipc.js';
import { state, set, gameById, isChild, launcherInfo, onMac } from './state.js';
import { t } from './i18n.js';
import { sourceApp, sourceName, fmtSize } from './util.js';
import { openMenu, isMenuOpen } from './parts/menu.js';
import { isAskOpen } from './parts/ask.js';
import { isPromptOpen } from './parts/prompt.js';
import { toast } from './parts/toast.js';
import { setSetupRow, reloadStores } from './downloads.js';

/** A smaller setup only fetches the real one: its size says nothing. */
const REAL = 20 * 1024 * 1024;
const WORKING = ['downloading', 'checking', 'open'];
/** The game somebody pressed: { source, id, act: 'play' | 'install', copy }. Forgotten when Hex closes. */
let want = null;
/** The launcher whose official page was opened: when the person is back, Hex looks once whether it is there. */
let page = null;

const busyHere = () => isMenuOpen() || isAskOpen() || isPromptOpen();
const playing = () => Object.values(state.running).some(Boolean);
const actions = () => import('./actions.js');
const close = (label = t('launch.close')) => ({ label, run: () => {} });

/** The one question. `wanted`: the game it is for. */
export async function askLauncher(source, wanted = null) {
  if (isChild()) return;
  const now = state.launcherSetup;
  if (now && now.source === source && now.phase !== 'done' && now.phase !== 'failed') {
    want = wanted ? { source, ...wanted } : want;
    if (now.phase === 'ready') return void openSetup();
    toast(progress(now));
    return;
  }
  if (now && WORKING.includes(now.phase)) return void toast(t('gl.busy', { app: now.app }));
  let o;
  try { o = await api.launcherSetupInfo(source); } catch (e) { console.error(e); }
  if (!o) return void toast(t('gl.none', { app: sourceApp(source) }));
  want = wanted && { source, ...wanted };
  // it came in the meantime, without Hex
  if (o.here) return arrived(source, o.app);
  const text = o.bytes ? (o.bytes >= REAL ? t('gl.about', { s: fmtSize(o.bytes) }) : t('gl.small')) : o.via ? t('gl.via', { store: sourceName(source) }) : t(source === 'xbox' || state.platform?.os !== 'windows' ? 'gl.pageSystem' : 'gl.pageOnly');
  openMenu(null, [
    ...(o.bytes ? [{ label: t('gl.go'), run: () => start(source, o.app) }] : []),
    { label: t(o.bytes ? 'gl.page' : 'gl.openPage'), run: () => openPage(source, o.app) },
    close(t('ask.cancel')),
  ], { title: t(wanted ? 'gl.need' : 'gl.ask', { app: o.app }), note: text });
}

async function start(source, app) {
  if (state.offline) return void toast(t('ap.offline'));
  try { set({ launcherSetup: await api.launcherSetupStart(source) }); toast(t('gl.start', { app })); }
  catch (e) { console.error(e); toast(t('gl.i.other')); }
}

async function openPage(source, app) {
  try { await api.openStoreDownload(source); page = { source, app }; }
  catch (e) { console.error(e); toast(t('toast.downloadFail')); }
}

async function openSetup() {
  try { await api.launcherSetupOpen(); } catch (e) { console.error(e); toast(t('gl.i.other')); }
}

export async function cancelSetup() {
  want = null;
  try { await api.launcherSetupCancel(); } catch (e) { console.error(e); }
}

/** The launcher is there: the library is read again, then one press goes on with the game. */
async function arrived(source, app) {
  const w = want && want.source === source ? want : null;
  want = null; page = null;
  reloadStores();
  await (await actions()).refresh({ silent: true });
  const g = w && gameById(w.id);
  // a question behind a running game or over another one would be in the way
  if (!g || busyHere() || playing()) return void toast(t('gl.done', { app }), 5000);
  const name = g.title.length > 40 ? g.title.slice(0, 38).trimEnd() + '…' : g.title;
  openMenu(null, [
    { label: t(w.act === 'play' ? 'gl.playNow' : 'gl.installNow', { t: name }), run: async () => { const m = await actions(); return w.act === 'play' ? m.play(g.id, null, w.copy) : m.install(g.id); } },
    { label: t('launch.openApp', { app }), run: async () => (await actions()).openLauncher(source) },
    close(t('gl.later')),
  ], { title: t('gl.done', { app }), note: t('gl.signIn') });
}

/** What went wrong, with the way out. In the way of something else it is only said: the row in the downloads keeps the same actions. */
function trouble(v, el = null) {
  if (!el && (busyHere() || playing())) return void toast(issueText(v), 5000);
  openMenu(el, ownActions(v), { title: issueText(v), align: el ? 'right' : undefined });
}

function changed(v) {
  const was = state.launcherSetup;
  set({ launcherSetup: v });
  if (!v || isChild() || (was && was.phase === v.phase && was.issue === v.issue)) return;
  if (v.phase === 'failed' || (v.phase === 'ready' && v.issue)) trouble(v);
  // straight on when the person is looking; otherwise a window of the system must not jump into a game or another program
  else if (v.phase === 'ready') { if (document.hasFocus() && !playing()) openSetup(); else toast(progress(v), 5000); }
  else if (v.phase === 'done') arrived(v.source, v.app);
}

const issueText = (v) => t('gl.i.' + v.issue);
const progress = (v) => `${v.app}: ${t(v.phase === 'open' && onMac() ? 'gl.s.openMac' : 'gl.s.' + v.phase)}`;

function ownActions(v) {
  const site = { label: t('gl.page'), run: () => openPage(v.source, v.app) };
  const stop = { label: t(v.phase === 'open' ? 'gl.wait' : 'gl.stop'), run: cancelSetup };
  if (v.phase === 'failed') return [...(v.issue === 'address' ? [] : [{ label: t('err.retry'), run: () => start(v.source, v.app) }]), site, close()];
  if (v.phase === 'ready') return [{ label: t(v.issue ? 'gl.again' : 'gl.open'), run: openSetup }, site, stop];
  return [stop];
}

const STATE = { downloading: 'downloading', checking: 'verifying', ready: 'paused', open: 'installing', done: 'done', failed: 'failed' };
/** The setup as a row of the downloads (`DownloadItem`); `own`: its words and its menu come from here. */
export function setupRow() {
  const v = state.launcherSetup;
  if (!v) return null;
  const load = v.phase === 'downloading' && v.bytesTotal >= REAL;
  const text = v.issue ? issueText(v) : [progress(v).slice(v.app.length + 2), load && t('dl.of', { a: fmtSize(v.bytesDone), b: fmtSize(v.bytesTotal) })].filter(Boolean).join('  ·  ');
  return { id: 'launcher:' + v.source, source: v.source, title: v.app, kind: 'launcher', state: STATE[v.phase], bytesDone: v.bytesDone, bytesTotal: v.phase === 'downloading' ? v.bytesTotal : null,
    actions: v.phase === 'done' ? [] : ['menu'], startedAt: v.startedAt, finishedAt: v.finishedAt,
    own: { text, menu: (el) => (v.issue ? trouble(v, el) : openMenu(el, ownActions(v), { title: v.app })) } };
}

/** The launcher is not here although its games are; Hex does not do the work itself (itch.io with butler) and there is something to get. */
export function lacksLauncher(source) {
  const l = launcherInfo(source);
  if (isChild() || !l || l.installed || !l.gameCount || state.dlStores.some((s) => s.source === source && s.level === 'full')) return false;
  if (state.launcherOffers[source] === undefined) {
    state.launcherOffers[source] = false;
    api.launcherSetupInfo(source).then((o) => set({ launcherOffers: { ...state.launcherOffers, [source]: o || false } })).catch((e) => console.error(e));
  }
  return !!state.launcherOffers[source];
}
/** Its row in the settings, under the store. */
export function lacksRow(source) {
  if (!lacksLauncher(source)) return [];
  const v = state.launcherSetup, on = v && v.source === source && v.phase !== 'done' && v.phase !== 'failed';
  return [{ key: 'get-' + source, kind: 'action', sub: true, label: t('gl.install', { app: state.launcherOffers[source].app }), desc: on ? setupRow().own.text : t('gl.missing'), run: () => askLauncher(source) }];
}

export function bindLauncherSetup() {
  setSetupRow(setupRow);
  onLauncherSetupChanged(changed);
  api.launcherSetupView().then((v) => { if (v && !state.launcherSetup) set({ launcherSetup: v }); }).catch((e) => console.error(e));
  addEventListener('focus', async () => {
    const p = page;
    if (!p) return;
    try { if ((await api.launcherSetupInfo(p.source))?.here && page === p) arrived(p.source, p.app); } catch (e) { console.error(e); }
  });
}
