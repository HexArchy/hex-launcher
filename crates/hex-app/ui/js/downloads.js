// Downloads: state, the words for a row, and what the user can do with it. The work is done by the backend (crates/hex-downloads);
// `route` says what will be seen of the store client: quiet | clientRestart | clientClosed | clientWindow.
import { api, onDownloadsChanged } from './ipc.js';
import { state, set, gameById, isChild, isReady } from './state.js';
import { t, cap, steamLang, locale } from './i18n.js';
import { sourceApp, sourceName, fmtSize, fmtDur, clockText } from './util.js';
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

/** From the top bar, Settings, "Manage game", Disk space or a game that is on its way (`at`: the row to start on); Back returns there, to `back`. */
export const openDownloads = (at = null, back = null) => set({ downloadsFrom: ['settings', 'manage', 'storage'].includes(state.overlay) ? { overlay: state.overlay, at: back } : null, overlayAt: at, overlay: 'downloads' });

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
const part = (d) => (d.bytesTotal ? Math.min(99, Math.floor((d.bytesDone || 0) / d.bytesTotal * 100)) : null);
const percent = (d) => (d.state === 'downloading' ? part(d) : null);
const percentOf = (d) => { const p = part(d); return p == null ? '' : t('cat.score', { p }); };
/** The update that runs now and that the store wants to finish before the game starts. */
export function updateNow(g) {
  if (!g.installed) return null;
  return allDownloads().active.find((d) => d.kind === 'update' && d.id === g.id && isBusy(d) && !isFull(d.source)) || null;
}
export const updateLabel = (d) => { const p = percent(d); return p == null ? t('upn.now') : t('upn.part', { p }); };
/** The move of this game that is on its way, or null. */
export const moveOf = (id) => allDownloads().active.find((d) => d.kind === 'move' && d.id === id) || null;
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
/** The same in one word, for a row that is about something else: "Up next", "40%". */
export const shortState = (d) => (d.state === 'queued' ? t('dl.next') : (d.state === 'downloading' && percentOf(d)) || stateText(d));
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
  if (d) toast(`${d.title}  ·  ${describe(d)}`, 5000);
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

/** Why a download the store keeps to itself does not run: nothing to do for anybody here. */
const STORE_WAITS = ['noConnection', 'gameRunning'];
/** What the top bar shows: Hex's own queue and running work. Updates a store has merely planned stay quiet. */
export function topDownloads() {
  const list = allDownloads().active.filter((d) => isBusy(d) || (d.own && d.state === 'paused') || (d.state === 'queued' && d.wait !== 'storeQueue' && !(d.external && STORE_WAITS.includes(d.wait))));
  const sized = list.filter((d) => isBusy(d) && d.bytesTotal);
  const total = sized.reduce((n, d) => n + d.bytesTotal, 0), done = sized.reduce((n, d) => n + (d.bytesDone || 0), 0);
  return { n: list.length, part: total ? done / total : null };
}

const speed = (bps) => t('dl.speed', { s: fmtSize(bps) });

/** States that say what they are about, for the row of an update or a move does not look different from an install. */
const OWN_WORDS = { update: ['downloading', 'paused', 'installing', 'next', 'gameRunning', 'otherDownload', 'storeQueue'], move: ['next', 'gameRunning', 'otherDownload'] };
/** "Steam updates it today at 21:30", or null when the store has not said when, or the time has passed. */
function dueText(d) {
  if (d.kind !== 'update' || d.state !== 'queued' || d.wait !== 'storeQueue' || !(d.dueAt * 1000 > Date.now())) return null;
  const at = new Date(d.dueAt * 1000), next = new Date();
  next.setDate(next.getDate() + 1);
  const day = [[new Date(), 'today'], [next, 'tomorrow']].find(([x]) => x.toDateString() === at.toDateString())?.[1] || 'day';
  return t('dl.u.at.' + day, { app: appOf(d), t: clockText(at), d: at.toLocaleDateString(locale(), { day: 'numeric', month: 'long' }) });
}
function stateText(d) {
  const app = appOf(d);
  if (d.wait === 'gameRunning' && d.waitFor) return t('dl.wait.named', { t: d.waitFor });
  if (d.wait === 'noConnection') return t('dl.wait.noConnection', { app });
  if (d.wait === 'yourAnswer') return t('dl.wait.yourAnswer', { app });
  if (d.wait === 'closingClient') return t('dl.wait.closingClient', { app });
  if (d.kind === 'update' && OWN_WORDS.update.includes(d.state)) return t('dl.u.' + d.state);
  if (d.state === 'queued') { const w = d.wait || 'next'; return dueText(d) || t(OWN_WORDS[d.kind]?.includes(w) ? `dl.${d.kind[0]}.${w}` : 'dl.wait.' + w, { app }); }
  if (d.kind === 'move' && d.state === 'downloading') return d.wait ? t('dl.wait.' + d.wait, { app }) : t('dl.s.moving');
  return t('dl.s.' + d.state);
}

/** "31 of 105 GB": the unit once when both have the same. */
export function partOf(d) {
  const a = fmtSize(d.bytesDone), b = fmtSize(d.bytesTotal), unit = / \S+$/.exec(b)?.[0];
  return t(d.estimated ? 'dl.ofAbout' : 'dl.of', { a: unit && a.endsWith(unit) ? a.slice(0, -unit.length) : a, b });
}
const WHOLE = ['upToDate', 'moveFailed', 'interrupted'];   // these sentences name what failed themselves
/** What failed, and why. */
function failure(d) {
  const issue = d.issue || 'storeError', what = t('dl.fail.' + d.kind);
  if (!d.error && WHOLE.includes(issue)) return t('dl.issue.' + issue);
  if (!d.error && issue === 'noSpace' && d.drive && d.drive !== '/') return `${what}: ${t('dl.fail.room', { d: d.drive })}`;
  return `${what}. ${d.error || t('dl.issue.' + issue, { app: appOf(d) })}`;
}
/** The second line of a row: the state and the size. Unknown numbers are left out, estimated ones say so. */
export function describe(d) {
  if (d.own) return d.own.text;
  if (d.state === 'failed') return failure(d);
  if (d.state === 'done') return [t('dl.done.' + d.kind), d.kind === 'move' ? d.drive : null, fmtSize(d.bytesTotal)].filter(Boolean).join('  ·  ');
  const size = d.bytesTotal ? (d.bytesDone != null && d.state !== 'queued' ? partOf(d) : fmtSize(d.bytesTotal)) : null;
  return [stateText(d), size].filter(Boolean).join('  ·  ');
}
/** How far it is, at the right of the row: the time that is left, else the part that is done, else nothing. */
export function progressText(d) {
  if (d.own) return d.own.sized ? percentOf(d) : '';
  if (!['downloading', 'paused'].includes(d.state)) return '';
  return d.state === 'downloading' && d.etaSecs != null ? t('upn.left', { t: fmtDur(d.etaSecs) }) : percentOf(d);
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
  if (a.action === 'cancel') return t(a.route === 'clientWindow' ? 'dl.a.cancelIn' : d.kind === 'move' ? 'dl.a.cancelMove' : 'dl.a.cancel', { app });
  return t('dl.a.' + a.action, { app });
};

/** Disk space with the drive that is too small chosen; Back returns to where it was asked, to the row `at`. */
const makeRoom = (drive, at = null) => import('./views/storage.js').then((m) => m.openStorage(state.overlay, null, { drive, at })).catch((e) => console.error(e));

/** What the main button of a failed row does: the same again, or what has to come first. Then `more` has the same again. `page`: it opens a page of Hex. */
export function retryAction(d) {
  if (d.own) return d.own.first ? { label: d.own.first, run: d.own.go, more: d.own.menu, page: d.own.page } : { label: '', run: d.own.menu, opens: true };
  const again = { label: t('dl.retry'), run: () => send(d, { install: 'install', update: 'update', move: 'move' }[d.kind], d.store ? null : d.folder) };
  const more = (el) => openMenu(el, [again], { title: d.title, align: 'right' });
  if (d.issue === 'noSpace') return { label: t('dsk.makeRoom'), page: true, run: () => makeRoom(d.drive, d.id), ...(d.store && !d.retry ? {} : { more }) };   // the same again fails until something is gone
  if (d.store) return d.retry ? again : null;
  if (d.issue === 'signIn') return { label: t('acc.reLogin'), run: () => import('./actions.js').then((m) => m.accountSignIn(d.source)), more };
  if (hasWindow(d.source) && ['unknownFormat', 'clientMissing', 'storeError', 'notAvailable'].includes(d.issue)) return { label: t('dl.a.openClient', { app: sourceApp(d.source) }), run: () => send(d, 'openClient'), more };
  return again;
}

/** The updates a store keeps in its queue and that Hex can have done now without a window of any store. */
export const updatable = (active) => active.filter((d) => d.kind === 'update' && d.state === 'queued' && d.wait === 'storeQueue' && d.external && !d.store && !d.own
  && d.actions.some((a) => a.action === 'update' && ['clientRestart', 'quiet'].includes(a.route)));

/** "Update all": one restart for each store that has to be closed for it, said before. */
export function updateAll(list, el) {
  const go = async () => {
    try {
      const { queued, failed } = await api.downloadsUpdateAll(list.map((d) => d.id));
      toast([queued ? t('dl.t.all', { n: queued }) : null, failed ? t('dl.t.allFailed', { n: failed }) : null].filter(Boolean).join('  ·  '), failed ? 4200 : undefined);
    } catch (e) { console.error(e); toast(t('dl.t.allFailed', { n: list.length }), 4200); }
  };
  const closes = [...new Set(list.filter((d) => d.actions.some((a) => a.action === 'update' && a.route === 'clientRestart')).map(appOf))];
  if (!closes.length) return void go();
  openMenu(el, [{ label: t('ask.cancel'), run: () => {} }, { label: t('dl.all', { n: list.length }), run: go }], { title: t('dl.askAll', { n: list.length }), note: closes.map((app) => t('dl.restartNote', { app })).join('. '), align: 'right' });
}

/** Sleep or shut down when everything is downloaded: the actions of the screen. */
export const whenDone = (el) => import('./parts/whendone.js').then((m) => m.whenDone(el)).catch((e) => { console.error(e); toast(t('couch.powerFail')); });

/** Stopping asks when something on the disk goes with it. */
const asks = (d, a) => a.route !== 'clientWindow' && d.kind !== 'move' && d.bytesDone > 0;
function stop(d, a, el) {
  if (!asks(d, a)) return void send(d, 'cancel');
  openMenu(el, [{ label: t('ask.cancel'), run: () => {} }, { label: label(d, a), run: () => send(d, 'cancel') }], { title: t('dl.askStop', { s: fmtSize(d.bytesDone) }), align: 'right' });
}

export function downloadMenu(d, el) {
  if (d.own) return d.own.menu(el);
  // cancelling is never the first thing under the focus when there is anything else
  const order = [...d.actions].sort((a, b) => (a.action === 'cancel') - (b.action === 'cancel'));
  const list = order.map((a) => ({ label: label(d, a), run: () => (a.action === 'cancel' ? stop(d, a, el) : send(d, a.action)) }));
  if (!list.length) return;
  // nothing else to choose: a second quick press must not end a download that has not begun
  if (order[0].action === 'cancel' && order[0].route !== 'clientWindow' && !asks(d, order[0])) list.unshift({ label: t('ask.cancel'), run: () => {} });
  const app = sourceApp(d.source), has = (route) => d.actions.some((a) => a.route === route);
  // a download that could be paused at another moment: say why not now, the store's own window is in the list
  const noPause = d.state === 'downloading' && !d.actions.some((a) => a.action === 'pause') && storeInfo(d.source)?.actions.some((a) => a.action === 'pause');
  const note = has('clientStops') ? 'dl.pauseNote' : has('clientRestart') ? 'dl.restartNote' : noPause ? 'dl.noPause' : null;
  if (isBusy(d) && !d.store) list.push({ label: t('dl.after') + '…', sep: true, run: () => whenDone(el) });
  openMenu(el, list, { title: d.title, note: [d.speedBps ? speed(d.speedBps) : null, d.drive, note ? t(note, { app }) : null].filter(Boolean).join('  ·  '), align: 'right' });
}

const lastPart = (p) => p.split(/[\\/]/).filter(Boolean).pop() || p;
const driveName = (d) => (d === '/' ? t('dsk.system') : t('dl.drive', { d }));
/** One row for each place a game can go to: the drive and what is free on it. A place that is too small stays in the list, and choosing it leads to Disk space. */
export function targetRows(targets, choose, room = makeRoom) {
  return targets.map((x) => {
    const twins = targets.filter((y) => y.drive === x.drive), last = lastPart(x.path);
    const same = twins.filter((y) => lastPart(y.path) === last).length > 1;   // "D:\\Games\\Steam" and "D:\\Old\\Steam"
    const name = !x.drive ? x.path : [driveName(x.drive), twins.length > 1 ? (same ? x.path : last) : null].filter(Boolean).join('  ·  ');
    const free = x.freeBytes == null ? '' : t('dl.free', { s: fmtSize(x.freeBytes) }), small = x.fits === false;
    return { label: name, desc: small ? [cap(t('dl.tooSmall')), free].filter(Boolean).join(': ') : cap(free), run: () => (small ? room(x.drive) : choose(x)) };
  });
}
/** "About 18 GB needed. Where to install?" */
const placeTitle = (plan, question) => [plan.sizeBytes ? t('dl.need', { s: fmtSize(plan.sizeBytes) }) : '', t(question)].filter(Boolean).join(' ');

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
  const list = targetRows(plan.targets, (x) => send(g, 'install', x.path, need, variant));
  if (hasWindow(g.source)) list.push({ sep: true, label: t('dl.inClient', { app }), run: () => api.install(g.id).catch((e) => { console.error(e); toast(t('toast.installFail', { t: g.title })); }) });
  const note = [await warned, plan.route === 'clientRestart' ? t('dl.restartNote', { app }) : null].filter(Boolean).join('. ');
  openMenu(installAnchor(el), list, { index: plan.preferred, ...installPlace(el), note, title: placeTitle(plan, 'dl.where') });
  return true;
}

/** `room`: what choosing a drive that is too small does, when the caller is Disk space itself. */
export async function moveMenu(id, el, room) {
  const g = gameById(id);
  if (!g) return;
  const app = sourceApp(g.source);
  let plan;
  try { plan = await api.downloadsPlan(id, 'move'); }
  catch (e) { console.error(e); toast(t('dl.issue.' + plain(e), { app }), 4200); return; }
  if (!plan.targets.length) { toast(t('dl.noTargets', { app }), 4200); return; }
  const note = { clientRestart: 'dl.restartNote', clientClosed: 'dl.closeNote' }[plan.route];
  openMenu(el, targetRows(plan.targets, (x) => send(g, 'move', x.path), room), { index: plan.preferred, title: placeTitle(plan, 'dl.moveWhere'), note: note && t(note, { app }), align: 'right' });
}
