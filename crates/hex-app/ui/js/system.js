// System features on the UI side: notification centre (load, live updates, open), per-game display choices, theme / wallpaper.
import { api, onNotesChanged, onBigScreen, onLibrarySave, onBackendEvent } from './ipc.js';
import { isStageOpen } from './parts/stage.js';
import { closeMenu } from './parts/menu.js';
import { state, set, screenFromOverlay, gameById, isChild } from './state.js';
import { toast } from './parts/toast.js';
import { openStorePage } from './shop.js';
import { fmtLastPlayed } from './util.js';
import { t } from './i18n.js';

// ---- notification centre

export async function loadNotes() {
  try { set({ notes: await api.notesList() }); return true; } catch (e) { console.error(e); return false; }
}

/** One line for a note: the backend stores facts (kind, game title, a price / count), the words come from here. */
export function noteText(n) {
  switch (n.kind) {
    case 'price': return t('note.price', { title: n.title, price: n.body });
    case 'free': return t('note.free', { title: n.title });
    case 'release': return t('note.release', { title: n.title });
    case 'found': return n.body ? t('note.foundMore', { title: n.title, n: n.body }) : t('note.found', { title: n.title });
    case 'folder': return n.body ? t('note.folderMore', { title: n.title, n: n.body }) : t('note.folder', { title: n.title });
    case 'update': return t('note.update', { v: n.title });
    case 'time': return t(n.body === 'evening' ? 'note.time.evening' : 'note.time.day', { n: n.title });
    default: return n.title;
  }
}
export const noteAge = (n) => fmtLastPlayed(n.at);

export function bindSystemEvents() {
  onNotesChanged(async (unread) => {
    const before = state.notes.unread;
    await loadNotes();
    const fresh = state.notes.items.find((n) => !n.read);
    // a quiet in-app message for something new while the window is open
    if (unread > before && fresh && state.overlay !== 'wizard') toast(noteText(fresh));
  });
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
  // a pad the page sees (the backend also watches XInput while the window is hidden); the backend checks the option
  window.addEventListener('gamepadconnected', () => { if (state.settings.bigScreenOnPad && !state.fullscreen) api.enterBigScreen().catch(() => {}); });
}

/** The start came from a game's own entry in Moonlight on another screen (hex-app/src/stream/host.rs). */
function playAsked(id) {
  const g = gameById(id);
  if (state.overlay === 'wizard') return;
  if (!g) { if (isChild()) import('./family.js').then((m) => m.refused('family:game', () => playAsked(id), id)); return; }   // a shortcut to a game a parent has not allowed
  set({ focusId: g.id, lastGameId: g.id });
  setTimeout(() => import('./actions.js').then((m) => m.play(g.id)), 600);   // Home is in place, so the launch screen has something to grow from
}

/** Mark read and go where the note points. From the list of notes Back returns to the note, wherever it led. */
export async function openNote(n) {
  if (!n.read) api.notesRead(n.id).then(loadNotes).catch(() => {});
  const at = state.overlay === 'settings' ? { page: 'notifications', key: 'note-' + n.id } : null;
  const tab = (patch) => (at ? screenFromOverlay(patch, at) : set({ ...patch, overlay: null }));
  if ((n.kind === 'price' || n.kind === 'release') && /^steam:\d+$/.test(n.key)) openStorePage(n.key, n.title, null, at);
  else if (n.kind === 'free') tab({ screen: 'store', storeTab: 'free' });
  else if (n.kind === 'found') tab({ screen: 'home', homeJump: 'recent' });
  else if (n.kind === 'folder') import('./views/folderscan.js').then((m) => m.openFolderScan(null, at && { overlay: 'settings', at }));
  else if (n.kind === 'update') import('./parts/update.js').then((m) => m.askAgain());
}

export async function markAllRead() { try { await api.notesRead(null); await loadNotes(); } catch (e) { console.error(e); } }
export async function clearNotes() { try { await api.notesClear(); await loadNotes(); } catch (e) { console.error(e); } }

// ---- display per game

export async function loadDisplay() {
  try {
    const d = await api.displayInfo();
    set({ display: d && (d.hdrSupported || (d.modes || []).length > 1) ? d : null });
  } catch (e) { console.error(e); set({ display: null }); }
}

const sameMode = (a, b) => !!a && !!b && a.w === b.w && a.h === b.h && a.hz === b.hz;
export const modeText = (m) => `${m.w}×${m.h} · ${m.hz} ${t('disp.hz')}`;
export const prefOf = (id) => (state.display && state.display.prefs && state.display.prefs[id]) || {};

/** Short text for the game's current choice ("HDR · 2560×1440 · 165 Гц"), or null for none. */
export function prefText(id) {
  const p = prefOf(id);
  const parts = [p.hdr ? 'HDR' : null, p.mode ? modeText(p.mode) : null].filter(Boolean);
  return parts.length ? parts.join('  ·  ') : null;
}

export async function setDisplayPref(id, pref) {
  const empty = !pref || (!pref.hdr && !pref.mode);
  try { await api.displaySetPref(id, empty ? null : pref); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  const prefs = { ...(state.display ? state.display.prefs : {}) };
  if (empty) delete prefs[id]; else prefs[id] = pref;
  set({ display: { ...state.display, prefs } });
  toast(empty ? t('disp.off') : t('disp.saved'));
}

/** One row per resolution, at its highest refresh rate (the chosen mode stands in for its resolution), at most SHORT_MODES rows. */
const SHORT_MODES = 5;
function shortModes(modes, cur) {
  const best = new Map();
  for (const m of modes) {
    const k = m.w + 'x' + m.h;
    const have = best.get(k);
    if (!have || m.hz > have.hz) best.set(k, m);
  }
  if (cur) best.set(cur.w + 'x' + cur.h, cur);
  let list = [...best.values()].sort((a, b) => b.w * b.h - a.w * a.h || b.hz - a.hz);
  if (list.length > SHORT_MODES) {
    const keep = list.slice(0, SHORT_MODES);
    if (cur && !keep.includes(cur)) keep[SHORT_MODES - 1] = cur;
    list = keep;
  }
  return list;
}

/** Menu items of the "Screen while playing" submenu for one game (HDR on / a desktop mode). `more` opens the full mode list. */
export function displayItems(g, more) {
  const d = state.display;
  if (!d) return [];
  const p = prefOf(g.id);
  const none = !p.hdr && !p.mode;
  const modeItem = (m) => ({ label: modeText(m), check: sameMode(p.mode, m), run: () => setDisplayPref(g.id, { ...p, mode: sameMode(p.mode, m) ? null : m }) });
  const list = [{ label: t('disp.none'), check: none, run: () => setDisplayPref(g.id, null) }];
  if (d.hdrSupported) list.push({ label: t('disp.hdr'), check: !!p.hdr, run: () => setDisplayPref(g.id, { ...p, hdr: !p.hdr }) });
  const all = d.modes || [];
  const short = shortModes(all, p.mode);
  short.forEach((m, i) => { const it = modeItem(m); if (i === 0) it.sep = true; list.push(it); });
  if (more && all.length > short.length) list.push({ label: t('disp.more'), run: more });
  return list;
}

/** The full list of modes (every refresh rate), for the "Other modes..." row. */
export function allModeItems(g) {
  const p = prefOf(g.id);
  const modes = [...((state.display && state.display.modes) || [])].sort((a, b) => b.w * b.h - a.w * a.h || b.hz - a.hz);
  return modes.map((m) => ({ label: modeText(m), check: sameMode(p.mode, m), run: () => setDisplayPref(g.id, { ...p, mode: sameMode(p.mode, m) ? null : m }) }));
}
