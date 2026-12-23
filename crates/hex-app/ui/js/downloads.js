// Downloads: state, the words for a row, and what the user can do with it. The work is done by the backend (crates/hex-downloads);
// `route` says what will be seen of the store client: quiet | clientRestart | clientClosed | clientWindow.
import { api, onDownloadsChanged } from './ipc.js';
import { state, set, gameById } from './state.js';
import { t } from './i18n.js';
import { sourceApp, fmtSize, fmtDur } from './util.js';
import { openMenu } from './parts/menu.js';
import { toast } from './parts/toast.js';
import { unitPx } from './scale.js';
import { needOf } from './room.js';
import { storeAction } from './addonstores.js';

const BUSY = ['preparing', 'downloading', 'verifying', 'installing'];
const OVER = ['done', 'failed'];
/** Whose download it is: the store's program, or the name of an addon's store. */
const appOf = (d) => d.store || sourceApp(d.source);
/** The backend's list and the downloads of addon stores (js/addonstores.js) as one. */
export function allDownloads() {
  const { active, recent } = state.downloads, mine = state.addonDownloads;
  if (!mine.length) return { active, recent };
  return { active: [...active, ...mine.filter((d) => !OVER.includes(d.state))], recent: [...recent, ...mine.filter((d) => OVER.includes(d.state))].sort((a, b) => (b.finishedAt || 0) - (a.finishedAt || 0)) };
}
export const isBusy = (d) => BUSY.includes(d.state);

/** From the top bar, Settings or a toast; Back returns there. */
export const openDownloads = () => set({ downloadsFrom: state.overlay === 'settings' ? 'settings' : null, overlay: 'downloads' });

export async function bindDownloads() {
  onDownloadsChanged((v) => set({ downloads: v }));
  try { set({ downloads: await api.downloadsView(), dlStores: await api.downloadsStores() }); }
  catch (e) { console.error(e); }
}

export const storeInfo = (source) => state.dlStores.find((s) => s.source === source) || null;
export const canMove = (g) => !!g.installed && !!storeInfo(g.source)?.actions.some((a) => a.action === 'move');

/** What the top bar shows: Hex's own queue and running work. Updates a store has merely planned stay quiet. */
export function topDownloads() {
  const list = allDownloads().active.filter((d) => isBusy(d) || (d.state === 'queued' && d.wait !== 'storeQueue'));
  const sized = list.filter((d) => isBusy(d) && d.bytesTotal);
  const total = sized.reduce((n, d) => n + d.bytesTotal, 0), done = sized.reduce((n, d) => n + (d.bytesDone || 0), 0);
  return { n: list.length, part: total ? done / total : null };
}

const speed = (bps) => t('dl.speed', { s: fmtSize(bps) });

function stateText(d) {
  const app = appOf(d);
  if (d.wait === 'closingClient') return t('dl.wait.closingClient', { app });
  if (d.state === 'queued') return t('dl.wait.' + (d.wait || 'next'), { app });
  if (d.kind === 'move' && d.state === 'downloading') return d.wait ? t('dl.wait.' + d.wait, { app }) : t('dl.s.moving');
  return t('dl.s.' + d.state);
}

/** The second line of a row. Unknown numbers are left out, estimated ones say so. */
export function describe(d) {
  if (d.state === 'failed') return d.error || t('dl.issue.' + (d.issue || 'storeError'), { app: appOf(d) });
  if (d.state === 'done') return [t('dl.done.' + d.kind), d.drive, fmtSize(d.bytesTotal)].filter(Boolean).join('  ·  ');
  const size = d.bytesTotal ? (d.bytesDone != null && d.state !== 'queued' ? t(d.estimated ? 'dl.ofAbout' : 'dl.of', { a: fmtSize(d.bytesDone), b: fmtSize(d.bytesTotal) }) : fmtSize(d.bytesTotal)) : null;
  return [stateText(d), size, d.speedBps ? speed(d.speedBps) : null, d.etaSecs != null ? t('dl.left', { t: fmtDur(d.etaSecs) }) : null, d.drive].filter(Boolean).join('  ·  ');
}

const plain = (e) => (typeof e === 'string' && /^[a-zA-Z]+$/.test(e) ? e : 'storeError');

/** Asks the backend; says what happens next, or what went wrong with the way to the store's own window. */
async function send(d, action, target = null, size = null) {
  if (d.store) return storeAction(d.id, action);   // an addon's store: asked in its sandbox
  const app = sourceApp(d.source);
  try {
    const route = await api.downloadsRequest(d.id, action, target, size);
    if (route === 'clientWindow' && action !== 'openClient') toast(t('dl.t.window', { app }));
    else if (route === 'clientStops') toast(t('dl.t.paused', { app, t: d.title }));
    else if (action === 'cancel') toast(t('dl.t.cancelled'));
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
  const again = { install: 'install', update: 'update', move: 'move' }[d.kind];
  if (d.store) return d.retry ? { label: t('dl.retry'), run: () => send(d, again) } : null;
  if (['unknownFormat', 'clientMissing', 'storeError'].includes(d.issue)) return { label: t('dl.a.openClient', { app: sourceApp(d.source) }), run: () => send(d, 'openClient') };
  return { label: t('dl.retry'), run: () => send(d, again, d.folder) };
}

export function downloadMenu(d, el) {
  // cancelling is never the first thing under the focus when there is anything else
  const order = [...d.actions].sort((a, b) => (a.action === 'cancel') - (b.action === 'cancel'));
  const list = order.map((a) => ({ label: label(d, a), run: () => send(d, a.action) }));
  if (!list.length) return;
  const app = sourceApp(d.source), has = (route) => d.actions.some((a) => a.route === route);
  // a download that could be paused at another moment: say why not now, the store's own window is in the list
  const noPause = d.state === 'downloading' && !d.actions.some((a) => a.action === 'pause') && storeInfo(d.source)?.actions.some((a) => a.action === 'pause');
  const note = has('clientStops') ? 'dl.pauseNote' : has('clientRestart') ? 'dl.restartNote' : noPause ? 'dl.noPause' : null;
  openMenu(el, list, { title: note ? t(note, { app }) : d.title });
}

const targetLabel = (x) => [x.path, x.freeBytes == null ? null : t('dl.free', { s: fmtSize(x.freeBytes) }), x.fits === false ? t('dl.tooSmall') : null].filter(Boolean).join('  ·  ');

/** Install in Hex when the store allows it. False: the caller opens the store's own dialog. */
export async function installHere(g, el) {
  const need = needOf(g.id);
  let plan;
  try { plan = await api.downloadsPlan(g.id, 'install', need); } catch (e) { console.error(e); return false; }
  if (plan.route === 'clientWindow' || !plan.targets.length) return false;
  const app = sourceApp(g.source);
  const list = plan.targets.map((x) => ({ label: targetLabel(x), run: () => send(g, 'install', x.path, need) }));
  if (plan.targets.every((x) => x.fits === false)) list.push({ sep: true, label: t('dsk.makeRoom'), run: () => import('./views/storage.js').then((m) => m.openStorage()) });
  list.push({ sep: true, label: t('dl.inClient', { app }), run: () => api.install(g.id).catch((e) => { console.error(e); toast(t('toast.installFail', { t: g.title })); }) });
  // the button that was pressed, else the middle of the screen (gamepad: nothing has the DOM focus)
  const anchor = el || [...document.querySelectorAll('.screen.active .play')].find((b) => b.offsetParent);
  openMenu(anchor || null, list, { index: plan.preferred, ...(anchor ? {} : { at: { x: innerWidth / 2 - 300 * unitPx(), y: innerHeight * 0.35 } }), title: t('dl.where') + (plan.route === 'clientRestart' ? ' ' + t('dl.restartNote', { app }) : '') });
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
  openMenu(el, plan.targets.map((x) => ({ label: targetLabel(x), run: () => send(g, 'move', x.path) })), { index: plan.preferred, title: t('dl.moveWhere') + (note ? ' ' + t(note, { app }) : '') });
}
