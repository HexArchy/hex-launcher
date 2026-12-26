// User-level actions: call the backend, update the state optimistically, report errors to the user.
import { api, onBackendEvent, onGameState, onLibraryChanged, onSettingsChanged, onComponentProgress, onPrepareProgress, onAccountChanged, onStage } from './ipc.js';
import { installHere, downloadOf, launcherOf, updateNow, playButton, openDownloads, loadHexItch, reloadStores, storeInfo } from './downloads.js';
import { unitPx } from './scale.js';
import { focusedButton } from './dom.js';
import { state, set, setLibrary, gameById, savePatch, subscribe, launcherInfo, isChild, isAway, isReady, callHome } from './state.js';
import { toast, hideToast } from './parts/toast.js';
import { offerUndo } from './undo.js';
import { nextGames } from './nextlist.js';
import { openMenu, isMenuOpen, closeMenu } from './parts/menu.js';
import { sourceApp, sourceName, sourceShort } from './util.js';
import { t } from './i18n.js';
import { shortageOf, shortageText } from './room.js';
import { askText, askReview, askChoice, isAskOpen } from './parts/ask.js';
import { isSheetOpen } from './parts/filtersheet.js';
import { isOskOpen } from './parts/osk.js';
import { steamPlayGate } from './steam.js';
import { licenceGate, promptOfGame, showPrompt } from './prompts.js';
import { isPromptOpen } from './parts/prompt.js';
import { tellHow } from './parts/ingamerow.js';
import { buzz } from './haptics.js';
import { openStage, leave as leaveStage, bindStage } from './parts/stage.js';
import { started, outside, isOutside } from './copies.js';
import { returnToGame } from './gamereturn.js';

const quiet = (e) => /AlreadyRunning|already/i.test(String(e));

// ---- launch status: the Play button shows starting -> waiting for the launcher -> stuck
const WAIT_S = 8, STUCK_S = 60;
const launchInfo = new Map();   // id -> { at, timers, again }
/** '' (not launching), 'start', 'wait' (a launcher is starting it), 'stuck' (a minute and still no game: the button offers help). */
export function launchPhase(id) {
  const i = launchInfo.get(id);
  if (!i || state.running[id] !== 'launching') return '';
  const s = (Date.now() - i.at) / 1000;
  return s >= STUCK_S || late.has(id) ? 'stuck' : s >= WAIT_S ? 'wait' : 'start';
}
/** `again`: the same start once more (which copy, which launcher), for "Try again". */
function trackLaunch(id, again = (launchInfo.get(id) || {}).again) {
  untrackLaunch(id);
  // a fresh `running` object repaints the Play buttons with the next phase
  const bump = () => { if (state.running[id] === 'launching') set({ running: { ...state.running } }); };
  launchInfo.set(id, { at: Date.now(), again, timers: [setTimeout(bump, WAIT_S * 1000 + 50), setTimeout(bump, STUCK_S * 1000 + 50)] });
}
function untrackLaunch(id) {
  const i = launchInfo.get(id);
  if (i) i.timers.forEach(clearTimeout);
  launchInfo.delete(id);
  late.delete(id);
  if (lateAsk === id || helpFor === id) closeMenu();
}
/** The press on Play that is not answered yet: { id, word }. `word`: the button says "Launching" by now, at first it is only lit. */
let press = null;
/** Lights the button of the game before anything is asked. `after`: when the word comes; an answer within that time needs none. */
function hold(id, after = 150) {
  const my = { id, word: after === 0 };
  if (press) clearTimeout(press.timer);
  press = my;   // a press on another game takes the place of this one
  // a fresh `running` object repaints the Play buttons
  if (after > 0 && after < Infinity) my.timer = setTimeout(() => { my.word = true; set({ running: { ...state.running } }); }, after);
  set({ pressed: id, running: { ...state.running } });
  return my;
}
function letGo(my) {
  if (!my || press !== my) return;
  clearTimeout(my.timer);
  press = null;
  set({ pressed: null, running: { ...state.running } });
}
/** '' (no press waits), 'lit', 'word' (the button says that the game is starting). */
export const pressOf = (id) => (press && press.id === id ? (press.word ? 'word' : 'lit') : '');
/** On its way to run, so that it can be given up: the press is being looked at, or the game is starting. */
export const isStarting = (id) => state.running[id] === 'launching' || (pressOf(id) === 'word' && [undefined, 'closing'].includes(state.running[id]));
/** Hex stops waiting for a game that is only starting. What was already asked of its store may still start it. */
export function stopWaiting(id) {
  if (press && press.id === id) letGo(press);
  if (state.running[id] !== 'launching') return;
  untrackLaunch(id);
  gaveUp.add(id);
  api.launchGiveUp(started.get(id) || id).catch((e) => console.error(e));
  const r = { ...state.running };
  delete r[id];
  set({ running: r });
}
const gaveUp = new Set();   // the backend still looks out for these starts, so that a late game is followed: a new press ends that first
let helpFor = null;   // the help menu of a start that is still on its way is open for this one: it goes when the start is over
/** What the Play button says while a start is on its way. */
export const waitText = (g) => (launchPhase(g.id) === 'wait' && !['custom', 'thirdparty', 'hydra', 'emulators'].includes(g.source) ? t('play.waitFor', { app: sourceShort(g.source) }) : t('play.launching'));
/** GOG games Galaxy has not started yet (the `stage` event `late`): the tile and the copy that was started. The user decides, Hex starts nothing by itself. */
const late = new Map();
let lateAsk = null;   // the question is open for this one
async function galaxyLate(copy) {
  const id = (gameById(copy) || { id: copy }).id;
  if (state.running[id] !== 'launching') return;
  late.set(id, copy);
  set({ running: { ...state.running } });
  await leaveStage('cancel');   // the question hangs on the Play button, so the launch screen goes first
  if (!late.has(id)) return;
  if (helpBusy()) { toast(t('gog.late')); return; }   // the Play button keeps the choice
  const anchor = playButton();
  lateAsk = id;
  openMenu(anchor, [{ label: t('launch.close'), run: () => {} }, withoutGalaxy(id)],
    { byItself: true, title: t('gog.late'), onclose: () => { lateAsk = null; }, ...(anchor ? {} : { at: { x: innerWidth / 2 - 260 * unitPx(), y: innerHeight * 0.4 } }) });
}
const withoutGalaxy = (id) => ({ label: t('gog.direct'), run: async () => {
  const copy = late.get(id), g = gameById(id);
  if (!copy || !g) return;
  trackLaunch(id);
  openStage(g, { phase: () => launchPhase(id) });
  try { await api.playDirect(copy); }
  catch (e) { if (quiet(e)) return; console.error(e); await leaveStage('fail'); toast(t('launch.failTitle', { t: g.title })); }
} });
/** False too when the launcher is known to be missing (a GOG game from an offline installer): no button that opens nothing. */
export const hasLauncherApp = (g) => ownLauncher(g) && !launcherMissing(g.source);
const ownLauncher = (g) => !['custom', 'thirdparty', 'hydra', 'prism', 'emulators'].includes(g.source);
const launcherMissing = (source) => { const l = launcherInfo(source); return !!l && l.installed === false; };

// With a menu, dialog, sheet or keyboard open a help menu would be out of the gamepad's reach or replace the user's menu: use a toast.
const helpBusy = () => isMenuOpen() || isAskOpen() || isSheetOpen() || isOskOpen() || isPromptOpen();

/** Why the start failed, in plain words; '' when the backend's answer says nothing a player could use. */
const NO_MODS = /mod setup is not there/, NO_LAUNCHER = /launcher.*not installed/i;
function launchReason(e) {
  const s = String(e && e.message || e || '').toLowerCase();
  if (NO_MODS.test(s)) return t('launch.why.mods');
  if (NO_LAUNCHER.test(s)) return t('launch.why.launcher');
  if (/drive .*not connected/.test(s)) return t('emu.away');
  if (/saves are being restored/.test(s)) return t('launch.why.saves');
  if (/not supported:/.test(s)) return t('launch.why.unknown');
  if (/os error [23]\b|cannot find|not found|no such file|has no file/.test(s)) return t('launch.why.file');
  if (/os error (5|740|1223)\b|access is denied|elevation|cancell?ed by the user/.test(s)) return t('launch.why.denied');
  return '';
}

/** Windows starts an Xbox game and says nothing about how that went: a likely cause, or '' when there is none or it takes long to find. */
const xboxTrouble = (id) => Promise.race([api.xboxTrouble(id).catch(() => null), new Promise((r) => setTimeout(r, 400))]).then((c) => c || '');
let asking = null;   // the help for this one opens as soon as that is known

/** Help when a game did not start: again, check its files, open its launcher, report it, stop waiting. `failed`: the start itself failed. */
export function launchHelp(id, failed = false, error = null, copy = null, pressedAt = null, cause = null) {
  const g = copy || gameById(id);
  if (!g) return;
  const waits = !failed && ['start', 'wait'].includes(launchPhase(id));   // too early to say that the game never came
  if (helpBusy()) { toast(failed ? t('launch.failTitle', { t: g.title }) : waits ? waitText(g) : t('launch.never', { t: g.title })); return; }
  if (g.source === 'xbox' && !waits && cause == null && !(failed && launchReason(error))) {
    if (asking === id) return;
    asking = id;
    xboxTrouble(g.id).then((c) => {
      asking = null;
      // the game may have come, or somebody has pressed Play again meanwhile
      if (failed ? !state.running[id] : state.running[id] === 'launching') launchHelp(id, failed, error, copy, pressedAt, c);
    });
    return;
  }
  const anchor = playButton();
  const list = !failed && late.has(id) ? [withoutGalaxy(id)] : [];
  if (cause === 'services' && !isChild()) list.push({ label: t('launch.getServices'), run: () => api.openGamingServices().catch((e) => { console.error(e); toast(t('toast.launcherFail', { app: 'Microsoft Store' })); }) });
  if (failed && !isChild() && NO_MODS.test(String(error && error.message || error))) list.push({ label: t('mods.title'), run: () => set({ manageId: id, overlay: 'mods', modsFrom: state.overlay === 'mods' ? state.modsFrom : state.overlay }) });
  // its launcher is gone: getting it is the only thing that helps, a report about it helps nobody
  const noApp = failed && ownLauncher(g) && NO_LAUNCHER.test(String(error && error.message || error));
  if (noApp && !isChild()) { openDownload(g.source, { id, act: 'play', copy }, pressedAt ?? undefined); return; }
  const anew = (launchInfo.get(id) || {}).again || ((retry) => begin(id, null, null, null, '', retry));
  const again = { label: t('err.retry'), run: failed ? () => play(id, null, copy) : () => { stopWaiting(id); anew(true); } };
  if (!waits) list.push(again);
  // Galaxy that has not started the game yet has a way of its own on top, and the files are not to blame
  if (!failed && !waits && !late.has(id) && canManage(g) && !isChild()) list.push({ label: t('menu.verify'), run: () => verifyGame(id) });
  if (hasLauncherApp(g) && !isChild()) list.push({ label: t('launch.openApp', { app: sourceApp(g.source) }), run: () => openLauncher(g.source) });
  // too early to say it will not come: its launcher is still at work, so that comes first and nobody needs a report
  if (waits) list.push(again);
  else if (!isChild()) list.push({ label: t('bug.report'), run: () => reportBug() });
  list.push(failed ? { label: t('launch.close'), run: () => {} } : { label: t('launch.stopWaiting'), run: () => stopWaiting(id) });
  const name = g.title.length > 40 ? g.title.slice(0, 38).trimEnd() + '…' : g.title;   // the closing quote stays inside the two title lines
  const why = (failed && launchReason(error)) || (cause === 'services' ? t('launch.why.services') : cause === 'gone' ? t('launch.why.file') : '');
  const title = waits ? waitText(g) : (failed ? t('launch.failTitle', { t: name }) : t(late.has(id) ? 'gog.late' : 'launch.stuckTitle')) + (why ? '. ' + why : '');
  openMenu(anchor || null, list, { pressedAt, title, ...(failed ? {} : { onclose: () => { helpFor = null; } }), ...(anchor ? {} : { at: { x: innerWidth / 2 - 260 * unitPx(), y: innerHeight * 0.4 } }) });
  if (!failed) helpFor = id;
}

/** What can be done about a game that does not start, hangs or breaks off, asked for from the search. While it starts, the choices of the start itself. */
export function troubleMenu(id) {
  const g = gameById(id), on = g && state.running[id];
  if (!g) return;
  if (on === 'launching') { launchHelp(id); return; }
  openMenu(null, [
    ...(on === 'running' && !isOutside(id) && !isQuitting(id) ? [{ label: t('play.quit'), run: () => quitGame(id) }] : []),
    ...(canManage(g) ? [{ label: t('menu.verify'), run: () => verifyGame(id) }] : []),
    ...(g.source !== 'xbox' ? [{ label: t('mg.opts'), run: () => set({ manageId: id, overlay: 'manage' }) }] : []),
    ...(hasLauncherApp(g) ? [{ label: t('launch.openApp', { app: sourceApp(g.source) }), run: () => openLauncher(g.source) }] : []),
    { label: t('bug.report'), run: () => reportBug() },
  ], { title: g.title });
}

/** Saves the diagnostics as a file and shows it in its folder. */
export async function saveDiag() {
  try { await api.exportDiagnostics(); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  toast(t('set.d.diagDone'));
}

let reporting = false, unsent = '';   // the words of a report that did not go: the next one starts with them
/** "Сообщить о баге": asks what happened, shows everything that would go, and sends that on the user's press. Back from the report returns to the text. */
export async function reportBug(typed = '') {
  if (reporting) return;
  reporting = true;
  try {
    let text = typed || unsent, how = null, first = !!typed;
    while (!how) {
      if (!first) text = await askText({ title: t('bug.title'), hint: t('bug.hint'), placeholder: t('bug.ph'), okLabel: t('bug.next'), maxLength: 2000, value: text });
      if (!text) { unsent = ''; return; }
      first = false;
      unsent = text;
      const p = await api.bugReportPreview();
      how = await askReview({ title: t('bug.check'), hint: t('bug.checkHint'), text: `${text}\n\n${p.version} · ${p.os}\n\n${p.diagnostics}`,
        buttons: [[t('bug.send'), 'all'], [t('bug.sendText'), 'text']], backLabel: t('bug.back') });
    }
    toast(t('bug.sending'));
    const id = await api.sendBugReport(text, how === 'all');
    unsent = '';
    toast(t('bug.sent', { id: id ? '#' + id.slice(-6) : '' }));
  } catch (e) {
    console.error(e);
    if (String(e && e.message || e).includes('too many')) toast(t('bug.tooMany'));
    else toast(t(await api.exportDiagnostics(unsent).then(() => 'bug.fail', () => 'toast.saveFail')));   // not sent: the report is not lost
  } finally { reporting = false; }
}

/** An error with a way out: a menu titled with what went wrong, its one clear action first, then the report and Close. */
export function errorHelp(title, action = null, pressedAt = null) {
  if (helpBusy()) { toast(title); return; }
  const anchor = focusedButton();
  const list = [];
  if (action) list.push(action);
  if (!isChild()) list.push({ label: t('bug.report'), run: () => reportBug() });
  list.push({ label: t('launch.close'), run: () => {} });
  buzz('error');
  openMenu(anchor, list, { pressedAt, title, ...(anchor ? {} : { at: { x: innerWidth / 2 - 260 * unitPx(), y: innerHeight * 0.4 } }) });
}
const retry = (run) => ({ label: t('err.retry'), run });
/** The same for what goes over the internet: without a network the reason is known, and there is nothing to report. */
const netHelp = (title, action, pressedAt) => (state.offline ? toast(t('ap.offline')) : errorHelp(title, action, pressedAt));

/** Waits so long at most until a game that is closing has stopped. */
function settled(id, ms) {
  if (state.running[id] !== 'closing') return Promise.resolve();
  return new Promise((done) => {
    const end = () => { off(); clearTimeout(timer); done(); };
    const timer = setTimeout(end, ms);
    const off = subscribe(() => { if (state.running[id] !== 'closing') end(); });
  });
}
const CLOSING_MS = 12000;
/** Ends the last run of a game before the next one: the backend looks at once instead of at its next round, and tells the session first.
 *  False: there is no start now, and the button or a message says why. `retry`: the start that never came is asked once more. */
async function runOver(id, my, retry) {
  const from = performance.now();
  const ended = await api.gameEndNow(started.get(id) || id, retry).catch((e) => { console.error(e); return false; });
  if (retry) { if (ended) await sleep(150); return true; }   // its last `stopped` may come a moment after the answer
  await settled(id, ended ? 500 : Math.max(3000, CLOSING_MS - (performance.now() - from)));
  if (state.running[id] !== 'closing') return !state.running[id];   // it runs again by itself: the button says so
  if (ended) { const r = { ...state.running }; delete r[id]; set({ running: r }); return true; }
  if (press === my) toast(t('play.stillCloses', { t: (gameById(id) || {}).title || '' }), 5000);
  return false;
}

/** "Play this copy once": starts one copy of a tile, whichever is the tile's own. */
export function playCopy(id, copy) {
  const g = gameById(id);
  if (g) return play(g.id, null, { ...g, id: copy.id, source: copy.source, title: copy.title, installed: copy.installed, away: !!copy.away, installDir: copy.installDir, sizeBytes: copy.sizeBytes });
}

/** A game whose drive was not connected at the last look: it may be by now. Answers with the start, if there is one. */
async function playAway(g, copy) {
  if (!isChild()) { toast(t('emu.looking')); await refresh({ silent: true }); }   // a look at the whole library takes a moment
  const now = gameById(g.id), one = now && copy && (now.copies || []).find((c) => c.id === copy.id);
  if (one && isReady(one)) return () => playCopy(now.id, { ...copy, installed: true, away: false });
  if (now && !copy && isReady(now)) return () => play(now.id);
  toast(t('emu.awayHint', { t: g.title }), 5000);
  return null;
}

/** One game at a time: the running one is closed first, as by "Quit game", if the player says so. `beside`: a third way, both at once. True: go on. */
export async function closeFirst(other, title, yes, { beside = '', pressedAt = null, still = () => true } = {}) {
  const choice = await new Promise((resolve) => {
    openMenu(null, [{ label: t('ask.cancel'), run: () => resolve('') }, { label: yes, run: () => resolve('close') }, ...(beside ? [{ label: beside, run: () => resolve('beside') }] : [])],
      { title, full: true, pressedAt, onclose: () => setTimeout(() => resolve(''), 0) });
  });
  if (choice !== 'close' || !still()) return choice === 'beside' ? 'beside' : false;
  toast(t('play.closing'));
  return quitForNext(other.id);
}
let together = null;   // { id, other }: the player wants both, and is not asked again while they last
/** Another game runs that Hex can close: it asks before both share the PC. With more than one the player has said already that this is wanted. */
async function otherGame(id, pressedAt, still) {
  const on = Object.keys(state.running).filter((x) => x !== id && state.running[x] === 'running' && !isOutside(x) && !isQuitting(x)), other = on.length === 1 && gameById(on[0]);
  if (!other || (together && together.id === id && together.other === other.id)) return true;
  const go = await closeFirst(other, t('play.closeAsk', { t: other.title }), t('play.closeDo'), { beside: t('play.closeNot'), pressedAt, still });
  if (go === 'beside') together = { id, other: other.id };
  return go;
}

/** `copy`: start this copy (Game-shaped) instead of the tile's own. The launch state is kept under the tile's id. `start`: another way to start it (joining a friend); its error says itself what happened. `from`: the name of the PC the game runs on (parts/streamplay.js). */
export const play = (id, via = null, copy = null, start = null, from = '') => begin(id, via, copy, start, from);

/** `retry`: the last start is given up and asked once more ("Try again" of the help menu). */
async function begin(id, via, copy, start, from, retry = false) {
  if (String(id).startsWith('addon:')) { const { activateAddonGame } = await import('./addons.js'); return activateAddonGame(state.games.find((x) => x.id === id) || Object.values(state.addonSections).flatMap((s) => s.items).find((x) => x.id === id)); }
  const tile = gameById(id), g = copy || tile, pressedAt = performance.now();
  if (!tile) return;
  id = tile.id;
  if (press && press.id === id) return;   // the first press is being looked at
  const asks = promptOfGame(id);
  if (asks) return showPrompt(asks);   // the button says "needs your answer"
  if (isAway(g)) {
    const my = hold(id, Infinity);   // the button goes on saying that the drive is away
    let next, mine;
    try { next = await playAway(tile, copy); } finally { mine = press === my; letGo(my); }
    return mine && next ? next() : undefined;
  }
  const setup = !via && !from && !state.running[id] && launcherOf(g);
  if (setup) return setup.run();   // its launcher is on the way: the button says how far
  if (!g.installed) { if (isChild()) { toast(t('lib.notInstalled')); return; } return install(g.id); }
  if (isQuitting(id)) return;   // an impatient press does not go back into it
  if (!state.running[id] && gaveUp.has(id)) retry = true;
  const closes = state.running[id] === 'closing';   // the game just closed and the tracker has not said so yet
  if (state.running[id] && !closes) { if (['wait', 'stuck'].includes(launchPhase(id))) launchHelp(id); else if (state.running[id] === 'running') returnToGame(id); return; }
  const update = () => { const d = !closes && !start && !from && updateNow(g); if (d) openDownloads(d.id); return !!d; };
  if (update()) return;   // the store finishes it first: the button says how far it is
  const my = hold(id, closes || retry ? 0 : 150);
  let fam, again;
  try {
    const still = () => press === my, on = (ok) => ok && still();   // given up, or another game was pressed meanwhile
    if (closes) buzz('launch');   // the answer to the press: the start itself is still a moment away
    if ((closes || retry) && !on(await runOver(id, my, retry))) return;
    if (g.source === 'thirdparty' && !via) { via = await thirdPartyLauncher(g); if (!on(via)) return; }   // no launcher chosen yet: the picker calls play again
    fam = isChild() ? await import('./family.js') : null;
    again = () => play(id, via, copy, start, from);
    if (fam && !on(await fam.timeLeft(again, pressedAt))) return;   // the time of the day is over: says so before the launch screen comes
    if (!from && !retry && !on(await otherGame(id, pressedAt, still))) return;   // before the account: Steam does not change it while a game runs
    if (!on(await steamPlayGate(g, still, !!start))) return;   // a game of another Steam account: offers to switch first
    if (!on(await licenceGate(g, still))) return;   // the author's licence of an itch.io game, before anything starts
    // newer saves on another PC come first (off unless the user turned it on)
    if (['steam', 'epic', 'gog'].includes(g.source) && !from && !fam && !on(await import('./savesgate.js').then((m) => m.savesGate(g, still)))) return;
    if (state.running[id] || press !== my) return;
    if (!closes) buzz('launch');
    started.set(id, g.id);
    gaveUp.delete(id);
    quitting.delete(id);   // the run that was being closed is over
    set({ running: { ...state.running, [id]: 'launching' } });
    trackLaunch(id, (r) => begin(id, via, copy, start, from, r));
  } finally { letGo(my); }
  // the launch screen covers the store windows until the game is in front
  if (!via) openStage(g, { phase: () => launchPhase(id), from });
  try {
    const ad = state.addons.some((a) => a.enabled) ? await import('./addons.js') : null;
    const hooks = !!ad && ad.hasLaunchHooks();
    if (hooks) await ad.runLaunchHooks('before', g);
    await (start ? start() : via ? api.thirdPartyPlay(g.id.slice('thirdparty:'.length), via) : api.play(g.id));
    if (hooks) ad.runLaunchHooks('after', g);
  } catch (e) {
    // still starting in the backend (the launcher may be busy after "Stop waiting"): keep showing that
    if (quiet(e)) { set({ running: { ...state.running, [id]: 'launching' } }); trackLaunch(id, (r) => begin(id, via, copy, start, from, r)); leaveStage('cancel'); return; }
    untrackLaunch(id);
    const r = { ...state.running }; delete r[id]; set({ running: r });
    if (e === 'cancelled') return;   // the launch screen was left while the store's client was still starting (wakeup.rs)
    console.error(e); buzz('error');
    await leaveStage('fail');   // the help menu hangs on the Play button, so the launch screen goes first
    if (e && e.said) { toast(e.said, 6000); return; }
    if (fam && fam.refused(e, again, g.id, pressedAt)) return;
    if (from) { toast(t('sm.e.failed', { pc: from }), 6000); return; }
    launchHelp(id, true, e, copy, pressedAt);
  }
}

export async function install(id, { anyway = false } = {}) {
  const g = gameById(id), pressedAt = performance.now();
  if (!g) return;
  const going = downloadOf(g);
  if (going) { openDownloads(going.id); return; }
  if (state.offline) return toast(t('ap.offline'));   // before a drive is asked for: nothing would come of it
  if (launcherMissing(g.source) && storeInfo(g.source)?.level !== 'full') return openDownload(g.source, { id: g.id, act: 'install' });
  if (await installHere(g)) return;   // the drive is chosen in Hex; otherwise the store's own dialog
  const lack = anyway ? null : shortageOf(id);
  if (lack) {
    openMenu(document.querySelector('.screen.active .play') || document.body, [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('dsk.makeRoom'), run: () => import('./views/storage.js').then((m) => m.openStorage()) },
      { label: t('dsk.installAnyway'), run: () => install(id, { anyway: true }) },
    ], { title: shortageText(lack), index: lack.room.fits ? 2 : 1, pressedAt });
    return;
  }
  try { const kind = await api.install(id); toast(t(kind === 'launcher' ? 'toast.installLauncher' : 'toast.installOpen', { t: g.title })); }
  catch (e) {
    console.error(e);
    netHelp(t('toast.installFail', { t: g.title }), retry(() => install(id, { anyway: true })), pressedAt);
  }
}

export async function openLauncher(source) {
  const pressedAt = performance.now();
  try { await api.openLauncher(source); }
  catch (e) { console.error(e); hideToast(); errorHelp(t('toast.launcherFail', { app: sourceApp(source) }), { label: t('err.getApp', { app: sourceApp(source) }), run: () => openDownload(source) }, pressedAt); }
}

export async function openFolder(id) {
  try { await api.openFolder(id); }
  catch (e) { console.error(e); toast(t('toast.folderFail')); }
}

export async function toggleFavorite(id) {
  const g = gameById(id);
  if (!g) return;
  const on = !g.favorite;
  try { await api.setFavorite(id, on); toast(t(on ? 'toast.fav' : 'toast.unfav', { t: g.title })); }
  catch (e) { console.error(e); toast(t('toast.favFail')); }
}

export async function setHidden(id, hidden) {
  const g = gameById(id);
  if (!g) return;
  try {
    await api.setHidden(id, hidden);
    toast(t(hidden ? 'toast.hidden' : 'toast.unhidden', { t: g.title }));
  } catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

/** What `refresh` answers: nothing new, the library itself, or `true` when it comes as an event. Whoever waited wants it in place. */
async function putLibrary(lib, before) {
  if (lib && lib !== true) return setLibrary(lib);
  for (let i = 0; lib && libEvents === before && i < 100; i++) await new Promise((r) => { setTimeout(r, 20); });
}
let libEvents = 0;

/** "Look for games again" of the settings: the launchers too. Answers once the new library is there. */
export async function rescanLaunchers() {
  if (state.refreshing) return false;
  set({ refreshing: true });
  try { await api.detectLaunchers(); return true; } finally { set({ refreshing: false }); }
}

export async function refresh({ silent = false } = {}) {
  if (state.refreshing) return;
  const pressedAt = performance.now(), before = libEvents;
  set({ refreshing: true });
  try { await putLibrary(await api.refresh(), before); if (!silent) toast(t(state.games.length ? 'toast.refreshed' : 'home.empty')); return true; }
  catch (e) { console.error(e); if (!silent) errorHelp(t('toast.refreshFail'), retry(() => refresh()), pressedAt); return false; }
  finally { set({ refreshing: false }); }
}

/** Patch settings: only these fields are sent. Shown at once, then replaced by the stored answer. */
export async function patchSettings(patch) {
  if ('onboarded' in patch) { const { onboarded, ...rest } = patch; patch = { ...rest, setupDone: onboarded }; }
  const before = state.settings;
  set({ settings: { ...state.settings, ...patch } });
  try { await savePatch(patch); }
  catch (e) {
    console.error(e); toast(t('toast.saveFail'));
    // not saved: put back the fields this patch changed (unless something newer did), so the screen never shows a value that is lost on restart
    const back = {};
    for (const k of Object.keys(patch)) if (state.settings[k] === patch[k]) back[k] = before[k];
    if (Object.keys(back).length) set({ settings: { ...state.settings, ...back } });
  }
}

export async function loadComponents() {
  try { const list = await api.getComponents(); set({ components: Object.fromEntries(list.map((c) => [c.id, c])) }); return true; } catch (e) { console.error(e); return false; }
}

export async function installComponent(id) {
  try { const c = await api.installComponent(id); set({ components: { ...state.components, [id]: c } }); }
  catch (e) { console.error(e); toast(t('toast.compFail')); }
}

export async function removeComponent(id) {
  try { const c = await api.removeComponent(id); set({ components: { ...state.components, [id]: c } }); await patchSettings({ aiUpscale: false }); }
  catch (e) { console.error(e); }
}

export function bindBackendEvents() {
  // it can be switched in the settings of the system too: back in Hex, the page with the switch shows how it is
  window.addEventListener('focus', async () => {
    if (!document.querySelector('#settings [data-key="auto"]')) return;
    try { const { autostart } = await api.getSettings(); if (autostart !== state.settings.autostart) set({ settings: { ...state.settings, autostart } }); } catch (e) { console.error(e); }
  });
  onLibraryChanged((p) => { libEvents++; setLibrary(p); loadHexItch(); });
  onSettingsChanged((s) => set({ settings: s, sort: s.sort }));
  onBackendEvent('sync-password', () => toast(t('sync.askToast'), 9000));
  bindStage();
  onStage((e) => { if (e.phase === 'late') galaxyLate(e.id); });
  onPrepareProgress((p) => set({ prepare: p }));
  onAccountChanged((a) => putAccount(a));
  onComponentProgress((c) => {
    const was = state.components[c.id];
    set({ components: { ...state.components, [c.id]: c } });
    // a download the user started has finished: switch the enhancement on
    if (c.state === 'ready' && was && was.state === 'downloading' && !state.settings.aiUpscale) patchSettings({ aiUpscale: true });
  });
  onGameState(gameState);
}

function gameState({ id: copy, state: st, outside: far }) {
  if (far && st !== 'stopped') outside.add(copy); else outside.delete(copy);
  const tile = gameById(copy), id = tile ? tile.id : copy;
  started.set(id, copy);
  gaveUp.delete(id);   // it came after all, or it is over
  if (st === 'stopped' && together && [together.id, together.other].includes(id)) together = null;
  // stopped after the "stuck" minute without ever running: the game never showed up
  if (st === 'stopped' && state.running[id] === 'launching' && launchPhase(id) === 'stuck') { const g = gameById(id); if (g) toast(t('launch.never', { t: g.title }), 6000); }
  if (st !== 'launching') untrackLaunch(id);
  else if (!far) tellHow(id).catch((e) => console.warn('ingame', e));
  const r = { ...state.running };
  if (st === 'stopped') delete r[id]; else r[id] = st;
  set({ running: r, ...(st !== 'running' ? {} : far ? callHome(id) : { startedAt: { ...state.startedAt, [id]: Math.floor(Date.now() / 1000) } }) });
}

/** What ran before this page was there (Hex was in the tray, or the page was loaded again). */
export const loadRunning = () => api.gamesRunning().then((l) => l.forEach((g) => { if (!state.running[(gameById(g.id) || g).id]) gameState(g); })).catch((e) => console.error(e));

/** Stops a component download; falls back to remove_component, which also stops it. */
export async function cancelComponent(id) {
  try { const c = await api.cancelComponent(id); set({ components: { ...state.components, [id]: c } }); }
  catch { try { const c = await api.removeComponent(id); set({ components: { ...state.components, [id]: c } }); } catch (e) { console.error(e); } }
}

/** Show or hide one launcher everywhere. */
export async function setLauncherEnabled(source, on) {
  const off = new Set(state.settings.disabledSources || []);
  if (on) off.delete(source); else off.add(source);
  if (!on && state.launcher === source) set({ launcher: null });
  await patchSettings({ disabledSources: [...off] });
}

export async function setAutostart(on) {
  const pressedAt = performance.now();
  await patchSettings({ autostart: !!on });
  if (!on || state.settings.autostart) return;   // the backend reports the real state
  if (!state.settings.autostartBlocked) { toast(t('toast.autostartFail')); return; }
  if (await askChoice({ title: t('auto.blocked'), buttons: [[t('auto.open'), true]], pressedAt })) api.autostartOpen().catch((e) => { console.error(e); toast(t('toast.autostartFail')); });
}

// ---- store accounts (sign-in happens in a backend window on the store's site; the UI only shows state)

function putAccount(a) {
  if (!a || !a.source) return;
  const has = state.accounts.some((x) => x.source === a.source);
  set({ accounts: has ? state.accounts.map((x) => (x.source === a.source ? a : x)) : [...state.accounts, a] });
}

export async function loadAccounts() {
  try { set({ accounts: (await api.getAccounts()) || [], accLost: false }); } catch (e) { console.error(e); set({ accLost: !state.accounts.length }); }
}

/** Opens the store's login window; resolves when it is closed. */
export async function accountSignIn(source) {
  const cur = state.accounts.find((a) => a.source === source), pressedAt = performance.now();
  if (cur) putAccount({ ...cur, state: 'signingIn', error: null });
  try {
    const a = await api.signIn(source);
    putAccount(a);
    if (source === 'itch') reloadStores();
    if (a && a.state === 'signedIn') toast(t('toast.signedIn', { name: sourceName(source) }));
  } catch (e) { console.error(e); if (cur) putAccount(cur); netHelp(t('acc.err.other'), retry(() => accountSignIn(source)), pressedAt); }
}
export async function accountCancel() { try { await api.cancelSignIn(); } catch (e) { console.error(e); } }
export async function accountSignOut(source) {
  try { putAccount(await api.signOut(source)); if (source === 'itch') reloadStores(); toast(t('toast.signedOut', { name: sourceName(source) })); }
  catch (e) { console.error(e); toast(t('toast.accFail')); }
}
export async function accountSync(source) {
  const pressedAt = performance.now();
  try { putAccount(await api.syncAccount(source)); } catch (e) { console.error(e); netHelp(t('acc.err.sync'), retry(() => accountSync(source)), pressedAt); }
}
/** The network is back: the stores that did not answer are asked once more, one after the other and without a word. */
export async function syncMissed() {
  for (const a of state.accounts.filter((x) => x.error === 'network' && x.state === 'signedIn')) {
    try { putAccount(await api.syncAccount(a.source)); } catch (e) { console.error(e); return; }
  }
}
/** The launcher of a store is missing: offers to install it. `wanted`: the game it is for, { id, act }. */
export const openDownload = (source, wanted = null, pressedAt = performance.now()) => import('./getlauncher.js').then((m) => m.askLauncher(source, wanted, pressedAt));

// ---- quit a running game: a polite close first, a force only after 5 s and the user's yes

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quitting = new Map();   // tile id -> the one attempt that is on its way
/** Being closed on the user's wish: the button says so and does not lead back into the game. */
export const isQuitting = (id) => quitting.has(id) && !!state.running[id] && state.running[id] !== 'closing';
/** `my`: this attempt; without `on` it ends, unless another one has taken its place. */
function markQuit(id, my, on) {
  if (on) quitting.set(id, my); else if (quitting.get(id) === my) quitting.delete(id);
  if (state.running[id]) set({ running: { ...state.running } });   // repaints the Play buttons
}

/** True: it has closed. */
export async function quitGame(id) {
  const g = gameById(id);
  if (!g || quitting.has(id) || !state.running[id] || isOutside(id)) return;
  const copy = started.get(id) || id, my = {};
  markQuit(id, my, true);
  try {
    let n;
    try { n = await api.quitGame(copy, false); } catch (e) { console.error(e); toast(t('toast.quitFail')); return; }
    let ask = false;
    if (!n) {   // no window to ask, but a windowless game may still be running
      let procs = 0;
      try { procs = await api.gameProcessCount(copy); } catch { /* treat as none */ }
      if (!procs) { toast(t('toast.quitNothing')); return; }
      ask = true;
    }
    for (let i = 0; i < 10 && !ask; i++) {     // 5 s
      await sleep(500);
      let left = 1;
      try { left = await api.gameProcessCount(copy); } catch { /* keep waiting */ }
      if (!left || !state.running[id] || quitting.get(id) !== my) return true;   // closed, or even started again meanwhile
    }
    openMenu(null, [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('quit.force'), run: () => forceQuit(id) },
    ], { title: t('quit.ask'), byItself: true });
  } finally { markQuit(id, my, false); }
}

/** Closes it to make room for another game: true when it is over for the backend too, which then does not refuse the next start. */
export async function quitForNext(id) {
  return !!await quitGame(id) && (!state.running[id] || await api.gameEndNow(started.get(id) || id, false).catch((e) => { console.error(e); return false; }));
}

async function forceQuit(id) {
  const copy = started.get(id) || id, my = {};
  markQuit(id, my, true);
  try {
    await api.quitGame(copy, true);
    await sleep(1500);
    if (state.running[id] && (await api.gameProcessCount(copy).catch(() => 1)) > 0) toast(t('toast.quitStill'));
  } catch (e) { console.error(e); toast(t('toast.quitFail')); } finally { markQuit(id, my, false); }
}

// ---- play status and collections

export async function setStatus(id, status) {
  const g = gameById(id);
  if (!g) return;
  try {
    if (g.playNext != null && (status === 'done' || status === 'dropped')) {   // finished: it leaves "Play next" by itself, and one step brings both back
      const r = await api.updateGames([id], { kind: 'status', status });
      const next = status === 'done' ? nextGames().find((x) => x.id !== id) : null;
      offerUndo(next ? t('nx.then', { n: next.title, s: t('st.done') }) : t('nx.over', { t: g.title, s: t('st.' + status) }), { token: r.token }, next && next.id);
      return;
    }
    await api.setStatus(id, status);
    const next = status === 'done' ? nextGames()[0] : null;
    if (next) offerUndo(t('nx.then', { n: next.title, s: t('st.done') }), null, next.id);
    else toast(status ? t('toast.status', { t: g.title, s: t('st.' + status) }) : t('toast.statusOff', { t: g.title }));
  }
  catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

/** The user's own rating, 1 to 5; null removes it. */
export async function setRating(id, rating) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setRating(id, rating); toast(rating ? t('my.rated', { t: g.title, n: rating }) : t('my.unrated', { t: g.title })); }
  catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

export async function toggleCollection(id, name, on) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setInCollection(id, name, on); toast(t(on ? 'toast.collAdd' : 'toast.collDel', { t: g.title, c: name })); }
  catch (e) { console.error(e); toast(t('toast.collFail')); }
}

/** Ask for a name, create the collection and (when `id` is given) put that game into it. */
export async function newCollection(id) {
  const raw = await askText({ title: t('coll.newTitle'), hint: t('coll.newHint'), placeholder: t('coll.placeholder'), okLabel: t('coll.create'), maxLength: 40 });
  if (!raw) return;
  try {
    const name = await api.createCollection(raw);
    if (id) await api.setInCollection(id, name, true);
    toast(t('toast.collNew', { c: name }));
  } catch (e) { console.error(e); toast(t('toast.collFail')); }
}

export async function removeCollection(name) {
  try { await api.deleteCollection(name); toast(t('toast.collRemoved', { c: name })); }
  catch (e) { console.error(e); toast(t('toast.collFail')); }
}

// ---- launch options, verify files, uninstall (through the game's launcher)

const MANAGED = ['steam', 'gog'];   // launchers with a link for it (backend: launchopts.rs manage_uri)
export const canManage = (g) => isReady(g) && MANAGED.includes(g.source);
const ASKS_ITSELF = ['steam', 'epic', 'ubisoft', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'humble'];   // the client asks at once and removes the game
/** Xbox / Store games are removed on their page in Windows settings. */
export const canUninstall = (g) => canManage(g) || (isReady(g) && (g.source === 'xbox' || ASKS_ITSELF.includes(g.source) || isHexItch(g)));
/** A game Hex installed itself (itch.io, and on a Mac Epic): Hex deletes it, no launcher asks again. */
export const isHexItch = (g) => state.hexItch.includes(g.id);

export async function verifyGame(id) {
  const g = gameById(id);
  if (!g) return;
  try { await api.gameVerify(id); toast(g.source === 'steam' ? t('verify.steam', { t: g.title }) : t('verify.page', { t: g.title, app: sourceApp(g.source) })); }
  catch (e) { console.error(e); toast(t('verify.fail')); }
}

/** `setup`: the game's own uninstaller does it. */
/** Who removes the game: see parts/uninstallask.js. */
export const uninstallWay = (g, setup = false) => (isHexItch(g) ? 'hex' : setup ? 'setup' : g.source === 'xbox' ? 'windows' : ASKS_ITSELF.includes(g.source) ? 'client' : 'page');
export async function uninstallGame(id, anchor, setup = false) {
  const g = gameById(id);
  if (!g) return;
  const how = uninstallWay(g, setup);
  try { (await import('./parts/uninstallask.js')).askUninstall(id, { anchor, how, align: 'right', run: () => doUninstall(g, setup) }); } catch (e) { console.error(e); toast(t('uninstall.fail')); }
}

async function doUninstall(g, setup) {
  const own = isHexItch(g);
  if (own) toast(t('dsk.removing', { t: g.title }), 15000);   // legendary alone needs some seconds to start
  try { await api.gameUninstall(g.id); toast(own ? t('dsk.removed', { t: g.title }) : setup ? t('uninstall.setup', { t: g.title }) : ASKS_ITSELF.includes(g.source) ? t('uninstall.client', { t: g.title, app: sourceApp(g.source) }) : g.source === 'xbox' ? t('uninstall.win', { t: g.title }) : t('uninstall.page', { t: g.title, app: sourceApp(g.source) })); }
  catch (e) { console.error(e); toast(t('uninstall.fail')); }
}

// ---- third-party launchers (Minecraft and other families): one library tile, several launchers

/** Looks for launcher groups on this PC. Never throws. */
/** False when the read failed. */
export async function loadThirdParty() {
  try { set({ thirdParty: (await api.thirdPartyGroups()) || [] }); return true; } catch (e) { console.error(e); return false; }
}

const groupOf = (g) => state.thirdParty.find((x) => 'thirdparty:' + x.id === g.id) || null;

/** The launcher for a group tile: the only one, or the last picked. With several and no pick yet it opens the picker and returns null. */
async function thirdPartyLauncher(g) {
  const pressedAt = performance.now();
  if (!state.thirdParty.length) await loadThirdParty();
  const grp = groupOf(g);
  if (!grp) { toast(t('tp.gone', { g: g.title })); return null; }
  const ok = grp.launchers.filter((l) => !l.needsJava);
  if (!ok.length) { toast(t('tp.needJava', { g: grp.name })); return null; }
  if (ok.length === 1 || grp.chosen) return grp.current;
  pickThirdParty(g, grp, pressedAt);
  return null;
}

/** "Which launcher?" picker. Picking starts the game and is remembered. */
export function pickThirdParty(g, grp = groupOf(g), pressedAt = null) {
  if (!grp) return;
  const at = { x: Math.round(innerWidth * 0.34), y: Math.round(innerHeight * 0.3) };
  openMenu(null, grp.launchers.filter((l) => !l.needsJava).map((l) => ({ label: l.name, check: grp.chosen ? l.id === grp.current : undefined, run: () => play(g.id, l.id) })), { at, title: t('tp.pick', { g: grp.name }), pressedAt });
}

/** Starts one launcher from the Settings list; nothing is remembered. */
export async function openThirdParty(group, launcher, name) {
  try { await api.thirdPartyOpen(group, launcher); }
  catch (e) { console.error(e); toast(t('toast.launcherFail', { app: name })); }
}

/** Copies the game detection report for the developer. */
export async function copyDetectionReport() {
  try {
    const text = await api.detectionReport();
    await navigator.clipboard.writeText(text);
    toast(t('set.l.reportDone'), 6000);
  } catch (e) { console.error(e); toast(t('set.l.reportFail')); }
}
