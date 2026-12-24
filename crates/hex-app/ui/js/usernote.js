// What the user says about a game: a rating of one to five (or none) and one private note. Rows of the "Manage game" screen, next to
// hiding; the place on Home is behind its "More...". The rating travels with the game (state.games); the note does not: it is read for this screen
// and for the line on the game page (parts/noteline.js), so nothing that lists games (search, add-ons, assistants) can carry it along.
import { t } from './i18n.js';
import { set, pinnedGames } from './state.js';
import { api } from './ipc.js';
import { setRating, setHidden } from './actions.js';
import { openMenu } from './parts/menu.js';
import { askText } from './parts/ask.js';
import { toast } from './parts/toast.js';
import { isPinned, startPinMove } from './homeprefs.js';

const NOTE_MAX = 1000;   // hex-core game.rs
const RATINGS = [5, 4, 3, 2, 1];
let note = { id: null, text: null, failed: false };

/** The screen was opened: read the note again (another PC may have changed it). */
export const forgetNote = () => { note = { id: null, text: null, failed: false }; };

async function load(id, done) {
  const mine = note = { id, text: null, failed: false };
  try { mine.text = (await api.gameNote(id)) || ''; } catch (e) { console.error('note', e); mine.failed = true; }
  if (note === mine) done();
}

/** Asks for the note of `g` and saves it; resolves with the new text, or null when nothing changed. */
export async function askNote(g, old) {
  const text = await askText({ title: t('my.noteAsk'), hint: t('my.noteHint'), okLabel: t('lo.save'), maxLength: NOTE_MAX, value: old || '', lines: 4, empty: true, oneStep: true });
  if (text == null || text === (old || '')) return null;
  try { await api.setGameNote(g.id, text); toast(t(text ? 'my.noteSaved' : 'my.noteGone')); return text; }
  catch (e) { console.error('note', e); toast(t('toast.saveFail')); return null; }
}

async function editNote(g, done) {
  const text = await askNote(g, note.text);
  if (text == null) return;
  if (note.id === g.id) note.text = text;
  done();
}

/** Rows for `g`. `rl` is the row list of the screen, `done` draws it again. */
export function ownRows(g, rl, done) {
  if (note.id !== g.id) load(g.id, done);
  const line = (note.text || '').replace(/\s+/g, ' ');
  return [
    { key: 'rating', kind: 'action', chev: true, label: t('my.rating'), value: g.rating ? t('my.of', { n: g.rating }) : t('my.none'),
      run: () => {
        const items = [...RATINGS.map((n) => ({ label: t('my.of', { n }), check: g.rating === n, run: () => setRating(g.id, n) })), { label: t('my.none'), check: !g.rating, run: () => setRating(g.id, null) }];
        openMenu(rl.el('rating'), items, { title: t('my.rating'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
      } },
    { key: 'note', kind: 'action', chev: true, label: t('my.note'), desc: line ? (line.length > 90 ? line.slice(0, 90) + '…' : line) : t('my.noteAdd'),
      run: () => { if (note.failed) { toast(t('my.noteFail')); load(g.id, done); } else if (note.text != null) editNote(g, done); } },
    { key: 'hide', kind: 'toggle', label: t('menu.hide'), desc: t('my.hideHint'), on: !!g.hidden, run: () => setHidden(g.id, !g.hidden) },
  ];
}

/** Another place among the pinned games, when there is more than one. */
export const pinRows = (g) => (isPinned(g.id) && pinnedGames().length > 1 ? [{ key: 'pinmove', kind: 'action', label: t('menu.pinMove'), desc: t('my.moveHint'), run: () => { set({ overlay: null, screen: 'home' }); startPinMove(g.id); } }] : []);
