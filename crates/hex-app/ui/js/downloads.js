// Downloads: state, the words for a row, and what the user can do with it. The work is done by the backend (crates/hex-downloads);
// `route` says what will be seen of the store client: quiet | clientRestart | clientClosed | clientWindow.
import { api, onDownloadsChanged } from './ipc.js';
import { state, set, gameById, isChild, isReady } from './state.js';
import { t, steamLang } from './i18n.js';
import { sourceApp, sourceName, fmtSize, fmtDur } from './util.js';
import { openMenu } from './parts/menu.js';
import { toast } from './parts/toast.js';
import { unitPx } from './scale.js';
import { needOf } from './room.js';

const BUSY = ['preparing', 'downloading', 'verifying', 'installing'];
const OVER = ['done', 'failed'];
/** Whose download it is: the store's program, or the name of an addon's store. */
const appOf = (d) => d.store || sourceApp(d.source);
/** The setup of a launcher that is on its way as a row, or null. Set by getlauncher.js once it is loaded. */
let setupRow = () => null;
export const setSetupRow = (fn) => { setupRow = fn; };
/** The setup this game waits for: its Play button shows how far that is ({ label, run }). */
export function launcherOf(g) {
  const d = setupRow();
  return d && d.forGame === g.id && d.source === g.source && !OVER.includes(d.state) ? d.own.play : null;
}
/** The backend's list, the setup of a launcher (js/getlauncher.js) and the downloads of addon stores (js/addonstores.js) as one. */
export function allDownloads() {
  const { active, recent } = state.downloads, setup = setupRow(), mine = setup ? [...state.addonDownloads, setup] : state.addonDownloads;
  if (!mine.length) return { active, recent };
  return { active: [...active, ...mine.filter((d) => !OVER.includes(d.state))], recent: [...recent, ...mine.filter((d) => OVER.includes(d.state))].sort((a, b) => (b.finishedAt || 0) - (a.finishedAt || 0)) };
}
export const isBusy = (d) => BUSY.includes(d.state);

/** From the top bar, Settings or a game that is on its way (`at`: the row to start on); Back returns there. */
export const openDownloads = (at = null) => set({ downloadsFrom: state.overlay === 'settings' ? 'settings' : null, overlayAt: at, overlay: 'downloads' });

/** The unfinished download that makes this game playable: its Play button shows it instead of offering to install once more. */
export function downloadOf(g) {
  if (g.installed) return null;
  const ids = [g.id, ...(g.copies || []).map((c) => c.id)];
  return allDownloads().active.find((d) => d.kind === 'install' && ids.includes(d.id)) || null;
}
/** The install of this game that failed last: until it is tried again, is there, or the list is cleared. */
export function failedInstall(g) {
  if (g.installed || downloadOf(g)) return null;
  const ids = [g.id, ...(g.copies || []).map((c) => c.id)];
  const d = allDownloads().recent.find((x) => x.kind === 'install' && ids.includes(x.id));
  return d && d.state === 'failed' ? d : null;
}
const percent = (d) => (d.state === 'downloading' && d.bytesTotal ? Math.min(99, Math.floor((d.bytesDone || 0) / d.bytesTotal * 100)) : null);
/** The update that runs now and that the store wants to finish before the game starts. */
export function updateNow(g) {
  if (!g.installed) return null;
  return allDownloads().active.find((d) => d.kind === 'update' && d.id === g.id && isBusy(d) && !isFull(d.source)) || null;
}
export const updateLabel = (d) => { const p = percent(d); return p == null ? t('upn.now') : t('upn.part', { p }); };
/** What Play has to wait for, in the place of the size: { label, value }; null when nothing does. Numbers a store does not give are left out. */
export function updateFact(g) {
  if (state.running[g.id]) return null;
  if (!g.installed) {
    const d = downloadOf(g);
    return d && d.state === 'downloading' && d.etaSecs != null ? { label: t('dl.s.downloading'), value: t('upn.left', { t: fmtDur(d.etaSecs) }) } : null;
  }
  const d = allDownloads().active.find((x) => x.kind === 'update' && x.id === g.id);
  if (!d) return null;
  if (isBusy(d)) {
    const p = percent(d);
    return { label: t('upn.now'), value: d.state === 'downloading' && d.etaSecs != null ? t('upn.left', { t: fmtDur(d.etaSecs) }) : p != null ? t('cat.score', { p }) : t('dl.s.' + d.state) };
  }
  if (isFull(d.source)) return null;   // such a game starts without it
  const rest = d.bytesTotal ? d.bytesTotal - (d.bytesDone || 0) : 0;
  return rest > 0 ? { label: t('upn.first'), value: fmtSize(rest) } : { label: t('upn.label'), value: t('upn.before') };
}
export function downloadLabel(d) {
  if (d.state === 'queued') return t('dl.next');
  const p = percent(d);
  if (p != null) return t('play.loading', { p });
  return t('dl.s.' + d.state);
}

/** Says when something the user asked Hex for has failed. What is done is told by the backend, several at once as one (system.js). */
function tellEnded(before, now) {
  const ended = now.recent.filter((d) => !d.external && before.active.some((x) => x.id === d.id && x.kind === d.kind) && !now.active.some((x) => x.id === d.id));
  const d = ended.find((x) => x.state === 'failed');
  if (d) toast(`${d.title}: ${describe(d)}`, 5000);
}

export async function bindDownloads() {
  if (isChild()) return;   // nothing is installed from a child's profile
  onDownloadsChanged((v) => { news++; tellEnded(state.downloads, v); set({ downloads: v, dlRead: 'ok' }); });
  readDownloads();
  reloadStores();
  loadHexItch();
  import('./getlauncher.js').then((m) => m.bindLauncherSetup());
}
let news = 0;   // lists the backend sent by itself: newer than a read that began before
/** Reads the list; when that fails the last known one stays. */
export async function readDownloads() {
  const at = news;
  set({ dlRead: 'wait' });
  try { const v = await api.downloadsView(); if (at === news) set({ downloads: v, dlRead: 'ok' }); }
  catch (e) { console.error(e); if (at === news) set({ dlRead: 'lost' }); }
}

/** Which itch.io games are Hex's own installs. */
export async function loadHexItch() {
  if (isChild()) return;
  try { set({ hexItch: (await api.itchGames()) || [] }); } catch (e) { console.error(e); }
}

/** After a sign-in or sign-out: a store can do more or less now. */
export async function reloadStores() {
  try { set({ dlStores: await api.downloadsStores() }); } catch (e) { console.error(e); }
}

export const storeInfo = (source) => state.dlStores.find((s) => s.source === source) || null;
/** Hex does everything for this store itself (itch.io with butler): there may be no store window to go to. */
const isFull = (source) => storeInfo(source)?.level === 'full';
const hasWindow = (source) => !isFull(source) || storeInfo(source).actions.some((a) => a.action === 'openClient');
export const canMove = (g) => isReady(g) && !!storeInfo(g.source)?.actions.some((a) => a.action === 'move');

/** What the top bar shows: Hex's own queue and running work. Updates a store has merely planned stay quiet. */
export function topDownloads() {
  const list = allDownloads().active.filter((d) => isBusy(d) || (d.own && d.state === 'paused') || (d.state === 'queued' && d.wait !== 'storeQueue'));
  const sized = list.filter((d) => isBusy(d) && d.bytesTotal);
  const total = sized.reduce((n, d) => n + d.bytesTotal, 0), done = sized.reduce((n, d) => n + (d.bytesDone || 0), 0);
  return { n: list.length, part: total ? done / total : null };
}

const speed = (bps) => t('dl.speed', { s: fmtSize(bps) });

function stateText(d) {
  const app = appOf(d);
  if (d.wait === 'yourAnswer') return t('dl.wait.yourAnswer', { app });
  if (d.wait === 'closingClient') return t('dl.wait.closingClient', { app });
  if (d.state === 'queued') return t('dl.wait.' + (d.wait || 'next'), { app });
  if (d.kind === 'move' && d.state === 'downloading') return d.wait ? t('dl.wait.' + d.wait, { app }) : t('dl.s.moving');
  return t('dl.s.' + d.state);
}

/** The second line of a row. Unknown numbers are left out, estimated ones say so. */
export function describe(d) {
  if (d.own) return d.own.text;
  if (d.state === 'failed') return d.error || t('dl.issue.' + (d.issue || 'storeError'), { app: appOf(d) });
  if (d.state === 'done') return [t('dl.done.' + d.kind), d.drive, fmtSize(d.bytesTotal)].filter(Boolean).join('  ·  ');
  const size = d.bytesTotal ? (d.bytesDone != null && d.state !== 'queued' ? t(d.estimated ? 'dl.ofAbout' : 'dl.of', { a: fmtSize(d.bytesDone), b: fmtSize(d.bytesTotal) }) : fmtSize(d.bytesTotal)) : null;
  return [stateText(d), size, d.speedBps ? speed(d.speedBps) : null, d.etaSecs != null ? t('dl.left', { t: fmtDur(d.etaSecs) }) : null, d.drive].filter(Boolean).join('  ·  ');
}

const plain = (e) => (typeof e === 'string' && /^[a-zA-Z]+$/.test(e) ? e : 'storeError');

/** Asks the backend; says what happens next, or what went wrong with the way to the store's own window. */
async function send(d, action, target = null, size = null, variant = null) {
  if (d.store) return import('./addonstores.js').then((m) => m.storeAction(d.id, action));   // an addon's store: asked in its sandbox
  const app = sourceApp(d.source);
  try {
    const route = await api.downloadsRequest(d.id, action, target, size, variant);
    if (route === 'clientWindow' && action !== 'openClient') toast(t('dl.t.window', { app }));
    else if (route === 'clientStops') toast(t('dl.t.paused', { app, t: d.title }));
    else if (action === 'cancel') toast(t('dl.t.cancelled'));
    else if (action === 'pause') toast(t('dl.t.held', { t: d.title }));
    else if (action === 'resume' && isFull(d.source)) toast(t('dl.t.resumed', { t: d.title }));
    else if (route !== 'clientWindow') toast(t(route === 'clientClosed' ? 'dl.t.closed' : 'dl.t.queued', { app, t: d.title }));
  } catch (e) {
    console.error(e);
    toast(t('dl.issue.' + plain(e), { app }), 4200);
  }
}

const label = (d, a) => {
  const app = appOf(d);
  if (a.action === 'cancel') return t(a.route === 'clientWindow' ? 'dl.a.cancelIn' : 'dl.a.cancel', { app });
  return t('dl.a.' + a.action, { app });
};

/** What the main button of a failed row does: the same again, or the store's window when Hex cannot help. */
export function retryAction(d) {
  if (d.own) return { label: d.own.first, run: d.own.menu };
  const again = { install: 'install', update: 'update', move: 'move' }[d.kind];
  if (d.issue === 'noSpace') {   // the same again fails until something is gone
    const room = () => import('./views/storage.js').then((m) => m.openStorage('downloads'));
    return { label: t('dsk.makeRoom'), run: (el) => openMenu(el, [{ label: t('dsk.makeRoom'), run: room }, { label: t('dl.retry'), run: () => send(d, again, d.folder) }], { title: describe(d), align: 'right' }) };
  }
  if (d.store) return d.retry ? { label: t('dl.retry'), run: () => send(d, again) } : null;
  if (d.issue === 'signIn') return { label: t('acc.reLogin'), run: () => import('./actions.js').then((m) => m.accountSignIn(d.source)) };
  if (hasWindow(d.source) && ['unknownFormat', 'clientMissing', 'storeError'].includes(d.issue)) return { label: t('dl.a.openClient', { app: sourceApp(d.source) }), run: () => send(d, 'openClient') };
  return { label: t('dl.retry'), run: () => send(d, again, d.folder) };
}

/** Sleep or shut down when everything is downloaded: the actions of the screen. */
export const whenDone = (el) => import('./parts/whendone.js').then((m) => m.whenDone(el)).catch((e) => { console.error(e); toast(t('couch.powerFail')); });
/** Something downloads right now: only then there is an "after". */
export const downloading = () => allDownloads().active.some((d) => !d.store && isBusy(d));

export function downloadMenu(d, el) {
  if (d.own) return d.own.menu(el);
  // cancelling is never the first thing under the focus when there is anything else
  const order = [...d.actions].sort((a, b) => (a.action === 'cancel') - (b.action === 'cancel'));
  const list = order.map((a) => ({ label: label(d, a), run: () => send(d, a.action) }));
  if (!list.length) return;
  const app = sourceApp(d.source), has = (route) => d.actions.some((a) => a.route === route);
  // a download that could be paused at another moment: say why not now, the store's own window is in the list
  const noPause = d.state === 'downloading' && !d.actions.some((a) => a.action === 'pause') && storeInfo(d.source)?.actions.some((a) => a.action === 'pause');
  const note = has('clientStops') ? 'dl.pauseNote' : has('clientRestart') ? 'dl.restartNote' : noPause ? 'dl.noPause' : null;
  if (isBusy(d) && !d.store) list.push({ label: t('dl.after') + '…', sep: true, run: () => whenDone(el) });
  openMenu(el, list, { title: note ? t(note, { app }) : d.title });
}

/** A drive is enough to choose by; its folder only where two targets are on one drive, or there are no letters (Linux, macOS). */
export const targetLabel = (x, all) => [/^[A-Z]:$/i.test(x.drive) && all.filter((y) => y.drive === x.drive).length === 1 ? t('dl.drive', { d: x.drive }) : x.path, x.freeBytes == null ? null : t('dl.free', { s: fmtSize(x.freeBytes) }), x.fits === false ? t('dl.tooSmall') : null].filter(Boolean).join('  ·  ');

/** The Play button on the screen: the questions after pressing it hang there. */
export const playButton = () => [...document.querySelectorAll('.screen.active .play, .overlay.open .play')].find((b) => b.offsetParent) || null;
// the button that was pressed, else the middle of the screen (gamepad: nothing has the DOM focus)
const installAnchor = (el) => el || playButton();
const installPlace = (el) => (installAnchor(el) ? {} : { at: { x: innerWidth / 2 - 300 * unitPx(), y: innerHeight * 0.35 } });

const fits = new Map();   // "id|language" -> what is known about the game on this computer
/** Asked once: by the page of a game that is not installed, so that the question where to install has the answer at once. */
export function askFit(id, language = steamLang()) {
  const k = id + '|' + language;
  if (!fits.has(k)) fits.set(k, api.shopHardware(id, language).catch((e) => { fits.delete(k); throw e; }));
  return fits.get(k);
}
/** "Needs 12 GB of memory, this PC has 8" for the question where to install; null when nothing speaks against it. The question opens
 * without delay: an answer nobody has yet gets a moment (kept pages are read from disk), a slower one is left out. */
async function warning(id) {
  const fit = await Promise.race([askFit(id).catch(() => null), new Promise((r) => { setTimeout(() => r(null), 150); })]);
  return fit ? import('./parts/willrun.js').then((m) => m.fitWarning(fit)).catch(() => null) : null;
}

/** Install in Hex when the store allows it. False: the caller opens the store's own dialog. */
export async function installHere(g, el, variant = null) {
  const need = needOf(g.id), full = isFull(g.source);
  let plan;
  const warned = warning(g.id);
  // itch.io is asked over the network what there is and how much room it takes
  const slow = full ? setTimeout(() => toast(t('dl.t.asking', { app: sourceName(g.source) }), 6000), 500) : 0;
  try { plan = await api.downloadsPlan(g.id, 'install', need, variant); }
  catch (e) { console.error(e); if (!full) return false; toast(t('dl.issue.' + plain(e), { app: sourceName(g.source) }), 4200); return true; }
  finally { clearTimeout(slow); }
  if (plan.variants?.length > 1 && !variant) {
    openMenu(installAnchor(el), plan.variants.map((v) => ({ label: [v.name, fmtSize(v.sizeBytes)].filter(Boolean).join('  ·  '), run: () => installHere(g, el, v.id) })), { ...installPlace(el), title: t('dl.which') });
    return true;
  }
  if (plan.route === 'clientWindow' || !plan.targets.length) return false;
  const app = sourceApp(g.source);
  const list = plan.targets.map((x) => ({ label: targetLabel(x, plan.targets), run: () => send(g, 'install', x.path, need, variant) }));
  if (plan.targets.every((x) => x.fits === false)) list.push({ sep: true, label: t('dsk.makeRoom'), run: () => import('./views/storage.js').then((m) => m.openStorage()) });
  if (hasWindow(g.source)) list.push({ sep: true, label: t('dl.inClient', { app }), run: () => api.install(g.id).catch((e) => { console.error(e); toast(t('toast.installFail', { t: g.title })); }) });
  const note = [await warned, plan.route === 'clientRestart' && t('dl.restartNote', { app })].filter(Boolean).join('. ');
  openMenu(installAnchor(el), list, { index: plan.preferred, ...installPlace(el), note, title: t('dl.where') });
  return true;
}

export async function moveMenu(id, el) {
  const g = gameById(id);
  if (!g) return;
  const app = sourceApp(g.source);
  let plan;
  try { plan = await api.downloadsPlan(id, 'move'); }
  catch (e) { console.error(e); toast(t('dl.issue.' + plain(e), { app }), 4200); return; }
  if (!plan.targets.length) { toast(t('dl.noTargets', { app }), 4200); return; }
  const note = { clientRestart: 'dl.restartNote', clientClosed: 'dl.closeNote' }[plan.route];
  openMenu(el, plan.targets.map((x) => ({ label: targetLabel(x, plan.targets), run: () => send(g, 'move', x.path) })), { index: plan.preferred, title: t('dl.moveWhere'), note: note && t(note, { app }) });
}
