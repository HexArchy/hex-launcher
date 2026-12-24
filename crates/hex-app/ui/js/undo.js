// The last change that can be taken back: Ctrl+Z, the left stick button, or the button in the message. state.undo holds it for a few seconds.
// After a finished game the same message names the next one of "Play next"; F2 or View goes there while it is on the screen (state.goNext).
import { api } from './ipc.js';
import { state, set, gameById } from './state.js';
import { t, plural } from './i18n.js';
import { toast, hideToast } from './parts/toast.js';

const UNDO_MS = 12000;
let timer = 0;

/** `how`: { token } of api.updateGames, or { run } that puts it back itself; null: only the way to the game `next`. */
export function offerUndo(text, how, next = null) {
  clearTimeout(timer);
  set({ undo: how, goNext: next });
  timer = setTimeout(() => set({ undo: null, goNext: null }), UNDO_MS);
  toast(text, UNDO_MS, { action: [...(next ? [{ label: t('nx.go'), run: goToNext }] : []), ...(how ? [{ label: t('sel.undo'), run: undoLast }] : [])] });
}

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

export async function undoLast() {
  const u = state.undo;
  if (!u) return;
  clearTimeout(timer);
  set({ undo: null, goNext: null });
  hideToast();
  try {
    if (u.run) { await u.run(); return; }
    const n = await api.undoUpdateGames(u.token);
    toast(t('sel.undone', { n: `${n} ${plural('u.game', n)}` }));
  } catch (e) { console.error(e); toast(t('sel.undoFail')); }
}
