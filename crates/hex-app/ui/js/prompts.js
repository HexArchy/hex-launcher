// What the stores ask in windows of their own (src/prompts): the state, the words, and the one action "show me that window".
// The user answers there; Hex never does.
import { api, onPromptsChanged } from './ipc.js';
import { state, set, gameById } from './state.js';
import { faceName } from './parts/glyphs.js';
import { askPadMouse } from './pads.js';
import { t } from './i18n.js';
import { sourceApp } from './util.js';
import { toast } from './parts/toast.js';

// a fresh `running` object repaints the Play buttons
const take = (items) => set({ prompts: items || [], running: { ...state.running } });

/** What the pad can do in the window this is about. The system's permission prompt and a game's own pre-launcher are never touched. */
export const padText = (kind) => (state.padMouse && kind !== 'admin' && kind !== 'game' ? t('pr.padMouse', { b: faceName('back'), x: faceName('menu') }) : t('pr.pad'));

export async function bindPrompts() {
  askPadMouse();
  onPromptsChanged(({ items, died }) => {
    take(items);
    askPadMouse();   // the permission of a Mac may have been given since
    if (died) toast(t('pr.died', { app: sourceApp(died) }), 5000);
  });
  try { const items = await api.promptsView(); if (items && items.length) take(items); } catch (e) { console.error(e); }
}

const tileOf = (id) => gameById(id)?.id || id;
export const promptOfGame = (id) => state.prompts.find((p) => p.id && tileOf(p.id) === tileOf(id)) || null;

export const promptTitle = (kind, source) => t('pr.k.' + kind, { app: sourceApp(source) });
export const promptHint = (kind, source) => t(['agreement', 'signIn', 'admin', 'silent'].includes(kind) ? 'pr.h.' + kind : 'pr.h.window', { app: sourceApp(source) });
export const showLabel = (p) => p.canShow === false ? '' : t(p.kind === 'silent' ? 'pr.open' : 'pr.show', { app: sourceApp(p.source) });

export async function showPrompt(p) {
  // the system's own prompt is above everything already: say so instead of doing nothing
  if (p.canShow === false) { toast(promptHint(p.kind, p.source), 5000); return; }
  let ok = false;
  try { ok = await api.promptShow(p.source); } catch (e) { console.error(e); }
  if (!ok) toast(t('pr.refused', { app: sourceApp(p.source) }), 5000);
}
export const dropPrompt = (p) => api.promptDismiss(p.source).catch((e) => console.error(e));

/** The licence of an itch.io game, once, before its first start. True: nothing to ask, or the user has accepted. */
export async function licenceGate(g, still = () => true) {
  if (g.source !== 'itch') return true;
  const slow = setTimeout(() => toast(t('pr.lic.asking'), 6000), 500);
  let text;
  try { text = await api.itchLicence(g.id); }
  catch (e) { console.error(e); toast(t('pr.lic.fail'), 5000); return false; }
  finally { clearTimeout(slow); }
  if (text == null) return true;
  if (!still()) return false;   // given up meanwhile
  const { askLicence } = await import('./parts/prompt.js');
  const yes = await askLicence(g.title, text);
  try {
    if (await api.itchLicenceAnswer(g.id, yes)) return true;
    toast(t(yes ? 'pr.lic.fail' : 'pr.lic.declined'), 4200);
  } catch (e) { console.error(e); toast(t(yes ? 'pr.lic.fail' : 'pr.lic.declined'), 4200); }
  return false;
}
