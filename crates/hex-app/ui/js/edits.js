// What the user changed about how a game looks: its name, cover, background, logo and icon (backend: artedit.rs).
import { api } from './ipc.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';

export const PICTURES = ['cover', 'hero', 'logo', 'icon'];
export const isEdited = (g, field) => !!(g && g.edited && g.edited.includes(field));
/** The name stores know the game by. A game added by hand is known only by the user's own name. */
export const storeTitle = (g) => (g.source === 'custom' ? g.title : g.originalTitle || g.title);

const CODES = ['not-image', 'too-big', 'too-small', 'network', 'full', 'none', 'offline'];
/** Runs a change and says how it went; true when it was made. A picture dialog closed without a choice says nothing. */
export async function edit(run, done = 'ed.saved') {
  try { if (await run() === false) return false; toast(t(done)); return true; }
  catch (e) { console.error(e); const c = String(e); toast(t(CODES.includes(c) ? 'ed.e.' + c : 'toast.saveFail'), 5000); return false; }
}
export const resetEdit = (id, field = null) => edit(() => api.resetUserEdit(id, field), 'ed.resetDone');
