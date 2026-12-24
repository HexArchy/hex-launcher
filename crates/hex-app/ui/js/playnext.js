// "Play next": the short ordered list the user makes. A game in it has `playNext`, its place (smaller = sooner); the backend keeps the places
// (hex-store/src/playnext.rs) and takes a finished game out. The list is the first page of "What to play?" (views/playnext.js).
import { api } from './ipc.js';
import { gameById } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { offerUndo } from './undo.js';
import { nextGames, isNext } from './nextlist.js';

export const NEXT_MAX = 10;   // hex-core PLAY_NEXT_MAX

export { nextGames, isNext };

/** Puts `id` before the game `before`, or last. True when it worked. */
export async function placeNext(id, before = null) {
  try { await api.setPlayNext(id, true, before); return true; }
  catch (e) { console.error(e); toast(/full/.test(String(e)) ? t('nx.full', { n: NEXT_MAX }) : t('nx.fail')); return false; }
}

export async function addNext(id) {
  const g = gameById(id);
  if (g && await placeNext(id)) toast(t('nx.added', { t: g.title }), 5000);
}

export async function removeNext(id) {
  const g = gameById(id), list = nextGames(), after = list[list.findIndex((x) => x.id === id) + 1];
  if (!g) return;
  try { await api.setPlayNext(id, false, null); }
  catch (e) { console.error(e); toast(t('nx.fail')); return; }
  offerUndo(t('nx.removed', { t: g.title }), { run: async () => { if (await placeNext(id, after ? after.id : null)) toast(t('nx.back', { t: g.title })); } });
}
