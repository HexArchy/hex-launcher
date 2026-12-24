// The one row about Steam's overlay in the menu of a game's page (src/overlay/others.rs). It is there only where Hex is sure that the game
// needs nothing of the overlay, or where Hex has switched it off: then it leads back.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { state, subscribe, isChild } from '../state.js';
import { toast } from './toast.js';

const ERR = { 'steam-open': 'ov.err.open', gone: 'ov.err.gone', already: 'ov.err.gone', unreadable: 'ov.err.file' };
let known = { id: null, row: null }, offered = true, busy = false;

/** Asked when a page opens, so that the menu has its answer at once. Never again once the answer was that there is nothing for any game. */
async function learn() {
  const id = state.screen === 'page' ? state.pageId : null;
  if (!offered || !id || !id.startsWith('steam:') || isChild()) return;
  if (known.id !== id) known = { id, row: null };
  try {
    const v = await api.overlayInfo(id);
    offered = v.offered;
    if (known.id === id) known.row = v.game;
  } catch (e) { console.error(e); }
}
subscribe((keys) => { if (keys.has('screen') || keys.has('pageId')) learn(); });

async function change(id, off) {
  if (busy) return;
  busy = true;
  try {
    const v = await api.overlaySet(id, off);
    if (known.id === id) known.row = v.game;
    toast(t(off ? 'ov.doneOff' : 'ov.doneBack'));
  } catch (e) {
    console.warn('overlay', e);
    toast(t(ERR[String(e)] || 'ov.err.other'), 5000);
  }
  busy = false;
}

/** The menu's item for this game, or null. */
export function overlayItem(id) {
  const row = known.id === id && !isChild() ? known.row : null;
  if (!row) return null;
  return { label: t(row.off ? 'ov.back' : 'ov.off'), desc: t(row.off ? 'ov.backHint' : 'ov.offHint'), run: () => change(id, !row.off) };
}
