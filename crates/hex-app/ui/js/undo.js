// The last change that can be taken back: Ctrl+Z, the left stick button, or the button in the message. state.undo holds it for a few seconds.
// After a finished game the same message names the next one of "Play next"; F2 or View goes there while it is on the screen (state.goNext).
// The message about a game that was just installed leads to its page the same way.
import { api } from './ipc.js';
import { state, set, gameById } from './state.js';
import { t, numbered } from './i18n.js';
import { toast, hideToast } from './parts/toast.js';

const UNDO_MS = 12000;
let timer = 0, last = null;
/** The last change can be taken back until the next one, also after its message is gone: a row of the library's "…" menu. */
export const canUndo = () => !!last;

/** `how`: { token } of api.updateGames, or { run } that puts it back itself; null: only the way to the game `next`. `hint`: what the hint bar calls that way. */
export function offerUndo(text, how, next = null, hint = 'nx.goHint') {
  clearTimeout(timer);
  if (how) last = how;
  timer = setTimeout(() => set({ undo: null, goNext: null }), UNDO_MS);
  toast(text, UNDO_MS, { gone: () => { if (state.goNext) set({ goNext: null }); }, action: [...(next ? [{ label: t('nx.go'), run: goToNext, key: nextFree() ? 'filters' : '' }] : []), ...(how ? [{ label: t('sel.undo'), run: undoLast, key: 'undo' }] : [])] });
  set({ undo: how, goNext: next, goNextHint: hint });   // after the message: the one before it takes its own way with it
}

/** F2 or View goes to the next game now; where the button has another job (choosing games, moving a tile, the store) it keeps that. */
const nextFree = () => !state.overlay && !state.sel && !state.homeMove && ['home', 'library', 'page'].includes(state.screen);
export const canGoNext = () => !!state.goNext && nextFree();

/** Opens the page of the game the message named. */
export function goToNext() {
  const id = state.goNext;
  if (!id) return false;
  set({ goNext: null });
  hideToast();
  if (!gameById(id)) return false;
  set({ pageId: id, pageOver: null, pageFrom: state.screen === 'page' ? state.pageFrom : state.screen, screen: 'page', overlay: null });
  return true;
}

/** `late`: also after the message is gone (the menu says what it does; a key does it only while the message is there). */
export async function undoLast(late = false) {
  const u = state.undo || (late === true ? last : null);
  if (!u) return;
  last = null;
  clearTimeout(timer);
  set({ undo: null, goNext: null });
  hideToast();
  try {
    if (u.run) { await u.run(); return; }
    const n = await api.undoUpdateGames(u.token);
    toast(t('sel.undone', { n: numbered('u.game', n) }));
  } catch (e) { console.error(e); toast(t('sel.undoFail')); }
}
