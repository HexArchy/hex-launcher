// System features on the UI side: notification centre (load, live updates, open), per-game display choices, theme / wallpaper.
import { api, onNotesChanged } from './ipc.js';
import { state, set } from './state.js';
import { toast } from './parts/toast.js';
import { openStorePage } from './shop.js';
import { fmtLastPlayed } from './util.js';
import { t } from './i18n.js';

// ---- notification centre

export async function loadNotes() {
  try { set({ notes: await api.notesList() }); } catch (e) { console.error(e); }
}

/** One line for a note: the backend stores facts (kind, game title, a price / count), the words come from here. */
export function noteText(n) {
  switch (n.kind) {
    case 'price': return t('note.price', { title: n.title, price: n.body });
    case 'free': return t('note.free', { title: n.title });
    case 'found': return n.body ? t('note.foundMore', { title: n.title, n: n.body }) : t('note.found', { title: n.title });
    case 'update': return t('note.update', { v: n.title });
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
}

/** Mark read and go where the note points. */
export async function openNote(n) {
  if (!n.read) api.notesRead(n.id).then(loadNotes).catch(() => {});
  if (n.kind === 'price' && /^steam:\d+$/.test(n.key)) openStorePage(n.key, n.title);
  else if (n.kind === 'free') set({ overlay: null, screen: 'store', storeTab: 'free' });
  else if (n.kind === 'found') set({ overlay: null, screen: 'home', homeSection: 'recent' });
  else if (n.kind === 'update') toast(t('note.updateHint'));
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

/** Menu items of the "Screen while playing" submenu for one game (HDR on / a desktop mode); `mark` puts the check in front. */
export function displayItems(g, mark) {
  const d = state.display;
  if (!d) return [];
  const p = prefOf(g.id);
  const none = !p.hdr && !p.mode;
  const list = [{ label: mark(none, t('disp.none')), run: () => setDisplayPref(g.id, null) }];
  if (d.hdrSupported) list.push({ label: mark(!!p.hdr, t('disp.hdr')), run: () => setDisplayPref(g.id, { ...p, hdr: !p.hdr }) });
  for (const m of d.modes || []) list.push({ label: mark(sameMode(p.mode, m), modeText(m)), run: () => setDisplayPref(g.id, { ...p, mode: sameMode(p.mode, m) ? null : m }) });
  return list;
}
