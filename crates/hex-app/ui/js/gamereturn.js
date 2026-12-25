// "Back to game": the Play button and the system menu lead to the window of a running game (src/gamereturn.rs). The button only says so
// while the backend sees such a window; else it says "In game", as on systems that let no program switch windows.
import { api } from './ipc.js';
import { state, set, subscribe, gameById } from './state.js';
import { started } from './copies.js';
import { toast } from './parts/toast.js';
import { t } from './i18n.js';

const copyOf = (id) => started.get(id) || id;
export const canReturn = (id) => state.running[id] === 'running' && !!state.gameWindows[id];

/** The running game the system menu is about: one that can be gone back to comes first, of several the one that came last (`running` is in that order). */
export function gameNow() {
  const ids = Object.keys(state.running).reverse().filter((id) => state.running[id] === 'running' && gameById(id));
  return ids.find(canReturn) || ids[0] || null;
}

/** Asks which running games have a window now. */
export async function lookForWindows() {
  const ids = Object.keys(state.running).filter((id) => state.running[id] === 'running');
  const seen = await Promise.all(ids.map((id) => api.gameWindow(copyOf(id)).catch((e) => { console.error(e); return false; })));
  const next = Object.fromEntries(ids.filter((_, i) => seen[i]).map((id) => [id, true]));
  // a fresh `running` object repaints the Play buttons
  if (Object.keys(next).join() !== Object.keys(state.gameWindows).join()) set({ gameWindows: next, running: { ...state.running } });
}

let going = false;
export async function returnToGame(id) {
  if (going) return;
  going = true;
  try {
    if (await api.gameReturn(copyOf(id))) {
      const { [id]: st, ...rest } = state.running;
      if (st) set({ running: { ...rest, [id]: st } });   // it was in front last
      return;
    }
  } catch (e) { console.error(e); } finally { going = false; }
  toast(t('play.backFail'), 5000);
  lookForWindows();
}

export function bindGameReturn() {
  let sig = '';
  subscribe((keys) => {
    if (!keys.has('running')) return;
    const now = JSON.stringify(state.running);
    if (now !== sig) { sig = now; lookForWindows(); }
  });
  // the player has come back from the game: its window is there by now
  window.addEventListener('focus', () => { if (sig.length > 2) lookForWindows(); });
}
