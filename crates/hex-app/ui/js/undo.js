// The last change that can be taken back: Ctrl+Z, the left stick button, or the button in the message. state.undo holds it for a few seconds.
import { api } from './ipc.js';
import { state, set } from './state.js';
import { t, plural } from './i18n.js';
import { toast, hideToast } from './parts/toast.js';

const UNDO_MS = 12000;
let timer = 0, last = null;
/** The last change can be taken back until the next one, also after its message is gone: a row of the library's "…" menu. */
export const canUndo = () => !!last;

/** `how`: { token } of api.updateGames, or { run } that puts it back itself. */
export function offerUndo(text, how) {
  clearTimeout(timer);
  set({ undo: last = how });
  timer = setTimeout(() => set({ undo: null }), UNDO_MS);
  toast(text, UNDO_MS, { action: { label: t('sel.undo'), run: undoLast } });
}

/** `late`: also after the message is gone (the menu says what it does; a key does it only while the message is there). */
export async function undoLast(late = false) {
  const u = state.undo || (late === true ? last : null);
  if (!u) return;
  last = null;
  clearTimeout(timer);
  set({ undo: null });
  hideToast();
  try {
    if (u.run) { await u.run(); return; }
    const n = await api.undoUpdateGames(u.token);
    toast(t('sel.undone', { n: `${n} ${plural('u.game', n)}` }));
  } catch (e) { console.error(e); toast(t('sel.undoFail')); }
}
