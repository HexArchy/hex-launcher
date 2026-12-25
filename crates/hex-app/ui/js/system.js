// System features on the UI side: notification centre (load, live updates, open), per-game display choices, theme / wallpaper.
import { api, onNotesChanged, onBigScreen, onLibrarySave, onBackendEvent } from './ipc.js';
import { isStageOpen } from './parts/stage.js';
import { closeMenu } from './parts/menu.js';
import { sound, syncSounds } from './haptics.js';
import { state, set, subscribe, settingsFrom, screenFromOverlay, gameById, isChild, hiddenCount } from './state.js';
import { hiddenWaiting } from './family.js';
import { openMedia } from './media.js';
import { patchSettings } from './actions.js';
import { toast } from './parts/toast.js';
import { offerUndo } from './undo.js';
import { openStorePage } from './shop.js';
import { fmtLastPlayed } from './util.js';
import { t } from './i18n.js';
import { bindGameReturn } from './gamereturn.js';

// ---- notification centre

export async function loadNotes() {
  try { set({ notes: await api.notesList() }); return true; } catch (e) { console.error(e); return false; }
}

/** What was damaged at the start (`get_data_notices`, a note of kind `data`). `file`: what the backend read; the page speaks of settings and library, not of files. */
export const dataText = (kind, file) => t(/^undo/.test(kind) ? 'notice.' + kind : `notice.${file.startsWith('settings') ? 'settings' : 'library'}.${kind}`);
const WORST = ['undoLost', 'reset', 'mended', 'restored', 'undone'];
/** One message, the worst of them; each has its note behind the bell. */
export async function tellDamaged() {
  const list = await api.getDataNotices().catch(() => []), n = list.sort((a, b) => WORST.indexOf(a.kind) - WORST.indexOf(b.kind))[0];
  if (n) setTimeout(() => toast(dataText(n.kind, n.file)), 600);
}

/** One line for a note: the backend stores facts (kind, game title, a price / count), the words come from here. */
export function noteText(n) {
  switch (n.kind) {
    case 'price': return t('note.price', { title: n.title, price: n.body });
    case 'free': return t('note.free', { title: n.title });
    case 'release': return t('note.release', { title: n.title });
    case 'found': return n.body ? t('note.foundMore', { title: n.title, n: n.body }) : t('note.found', { title: n.title });
    case 'folder': return n.body ? t('note.folderMore', { title: n.title, n: n.body }) : t('note.folder', { title: n.title });
    case 'done': return doneText(n.title, n.body);
    case 'stayed': return t('note.stayed.' + n.title, { why: t('note.why.' + n.body) });
    case 'update': return t('note.update', { v: n.title });
    case 'signin': return t('note.signin', { p: n.title });
    case 'data': return dataText(n.title, n.key);
    case 'time': return n.title === '0' ? t('note.time.over') : t(n.body === 'evening' ? 'note.time.evening' : 'note.time.day', { n: n.title });
    default: return n.title;
  }
}
/** `title` is empty for games the user hid. */
function doneText(title, more) {
  if (title) return more ? t('note.doneMore', { title, n: more }) : t('note.done', { title });
  return t(more ? 'note.doneMany' : 'note.doneOne');
}
/**
 * Hidden games used to show in the lists for those who had switched it on (0.4 and older). Said once, when the window is seen, and the old
 * switch is off from then on. Nothing hidden, or a child: nothing to say.
 */
export async function tellHiddenMoved() {
  if (!state.settings.showHidden || isChild() || !(hiddenCount() || hiddenWaiting())) return;
  if (document.visibilityState === 'hidden') { document.addEventListener('visibilitychange', tellHiddenMoved, { once: true }); return; }
  await patchSettings({ showHidden: false });
  if (!state.settings.showHidden) toast(t('lib.hiddenMoved'), 10000);
}

/** A download ended while Hex is in front. One new game: the message leads to its page, unless it would push out a change that can still be taken back. */
export function tellDone(m) {
  const text = m.more || !m.title ? doneText(m.title, m.more) : t('dl.t.' + m.kind, { t: m.title });
  const g = m.kind === 'install' && !m.more && m.title ? gameById(m.id) : null;   // its id may be that of a copy inside a joined tile
  const here = g && state.screen === 'page' && state.pageId === g.id;
  if (g && !here && !state.undo && !state.overlay) offerUndo(text, null, g.id, 'nx.openHint');
  else toast(text, 5000);
}

export const noteAge = (n) => fmtLastPlayed(n.at);

export function bindSystemEvents() {
  bindGameReturn();
  onNotesChanged(async (unread) => {
    const before = state.notes.unread;
    await loadNotes();
    const fresh = state.notes.items.find((n) => !n.read);
    // a quiet in-app message for something new while the window is open
    const waits = fresh && fresh.kind === 'signin' && Object.keys(state.running).length > 0;   // over a game it only stands in the bell
    if (unread > before && fresh && !waits && state.overlay !== 'wizard') { sound('note'); toast(noteText(fresh)); }
  });
  syncSounds();
  subscribe((keys) => { if (keys.has('settings')) syncSounds(); });
  onBackendEvent('download-done', tellDone);
  onBackendEvent('note-open', openTold);
  onBackendEvent('couch-later', (p) => import('./parts/goodnight.js').then((m) => m.showNight(p)));
  // macOS: the green button and the Window menu change full screen without asking the page
  onBackendEvent('window-fullscreen', (on) => { if (on !== state.fullscreen && !isStageOpen()) set({ fullscreen: on }); });
  onLibrarySave((r) => toast(t(r.ok ? 'toast.libSaved' : 'toast.libSaveFail'), r.ok ? undefined : 8000));
  bindBigScreen();
}

// ---- big-screen mode (started by Vibepollo with --big-screen, or a pad was plugged in)

export function bindBigScreen() {
  api.getLaunchMode().then((m) => { if (m && m.bigScreen) set({ launchBig: true, fullscreen: true }); if (m && m.play) playAsked(m.play); }).catch(() => {});
  // the window came up fullscreen: Home, nothing open on top (the first-run wizard is left alone)
  onBigScreen((p) => {
    closeMenu();
    set({ fullscreen: true, screen: 'home', overlay: state.overlay === 'wizard' ? 'wizard' : null, ...(p && p.launch ? { launchBig: true } : {}) });
    if (p && p.play) playAsked(p.play);
  });
  // a shortcut on the desktop was used while Hex runs
  onBackendEvent('play-asked', () => api.getLaunchMode().then((m) => { if (m && m.play) playAsked(m.play); }).catch((e) => console.error(e)));
  // "pictures" was chosen in the overlay over a game; a gallery that is open shows that game's now
  onBackendEvent('ingame-pictures', (id) => { if (state.overlay === 'wizard' || !gameById(id)) return; closeMenu(); openMedia({ from: null, game: id }); });
  // a pad the page sees (the backend also watches XInput while the window is hidden); the backend checks the option
  window.addEventListener('gamepadconnected', () => { if (state.settings.bigScreenOnPad && !state.fullscreen) api.enterBigScreen().catch(() => {}); });
}

/** The start came from a game's own entry in Moonlight on another screen (hex-app/src/stream/host.rs), or from its shortcut on the desktop. */
async function playAsked(id) {
  const g = gameById(id);
  if (state.overlay === 'wizard') return;
  if (!g) {
    const f = await import('./family.js');
    if (isChild()) f.refused('family:game', () => playAsked(id), id);   // a shortcut to a game a parent has not allowed
    else if (!f.hiddenWaiting()) toast(t('cut.gone'));
    else if (await f.openHidden() && gameById(id)) playAsked(id);
    return;
  }
  set({ focusId: g.id, lastGameId: g.id });
  setTimeout(() => import('./actions.js').then((m) => m.play(g.id)), 600);   // Home is in place, so the launch screen has something to grow from
}

/** Mark read and go where the note points. From the list of notes Back returns to the note, wherever it led. `jump`: how that list opens another page of Settings;
 *  `out`: what that list was opened over (the bell), for the Back after that. */
export async function openNote(n, jump = null, out = null) {
  if (!n.read) api.notesRead(n.id).then(loadNotes).catch(() => {});
  const at = state.overlay === 'settings' ? { page: 'notifications', key: 'note-' + n.id, ...(out ? { out } : {}) } : null;
  const tab = (patch) => (at ? screenFromOverlay(patch, at) : set({ ...patch, overlay: null }));
  if ((n.kind === 'price' || n.kind === 'release') && /^steam:\d+$/.test(n.key)) openStorePage(n.key, n.title, null, at);
  else if (n.kind === 'free') tab({ screen: 'store', storeTab: 'free' });
  else if (n.kind === 'found') tab({ screen: 'home', homeJump: 'recent' });
  else if (n.kind === 'folder') import('./views/folderscan.js').then((m) => m.openFolderScan(null, at && { overlay: 'settings', at }));
  else if (n.kind === 'done') { const g = gameById(n.key); tab(g ? { screen: 'page', pageId: g.id, pageOver: null, pageFrom: state.screen === 'page' ? state.pageFrom : state.screen } : { screen: 'home', homeJump: 'recent' }); }
  else if (n.kind === 'update') import('./parts/update.js').then((m) => m.askAgain());
  else if (n.kind === 'signin') (jump || settingsFrom)('stores', 'nav-store-' + n.key);
  else if (n.kind === 'data') (jump || settingsFrom)('backups');
}

/** The system notification of this note was clicked; the window is in front already. A note that is gone by now leads nowhere. */
export async function openTold(id) {
  await loadNotes();
  const n = state.notes.items.find((x) => x.id === id);
  if (!n || state.overlay === 'wizard') return;
  closeMenu();
  await openNote(n);
}

export async function markAllRead() { try { await api.notesRead(null); await loadNotes(); } catch (e) { console.error(e); } }
export async function clearNotes() { try { await api.notesClear(); await loadNotes(); } catch (e) { console.error(e); } }

