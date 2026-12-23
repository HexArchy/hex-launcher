// Is there room for a game that is about to be installed? Judged only when the store's size is already known (page.js asks for it),
// so an install never waits for a network answer.
import { api } from './ipc.js';
import { t } from './i18n.js';
import { fmtSize } from './util.js';

const known = new Map();   // game id -> { need, room } with room = { short: { name, free }, fits } or null

/** Checks the drives for a game of `need` bytes; the answer is also kept for the install question. */
export async function checkRoom(g, need) {
  if (!need || g.installed || g.addon) { known.delete(g.id); return null; }
  try {
    const room = await api.storageRoom(g.source, need);
    known.set(g.id, { need, room });
    return room ? known.get(g.id) : null;
  } catch (e) { console.error(e); known.delete(g.id); return null; }
}

/** Bytes this game needs, when its page has learned it, else null. */
export const needOf = (id) => (known.get(id) || {}).need || null;

/** The shortage found for this game, else null. */
export const shortageOf = (id) => { const k = known.get(id); return k && k.room ? k : null; };

/** "На D: свободно 12 ГБ, нужно около 60 ГБ. Поместится на E:" */
export function shortageText({ need, room }) {
  const s = t('dsk.short', { d: room.short.name, f: fmtSize(room.short.free), n: fmtSize(need) });
  return room.fits ? s + ' ' + t('dsk.fits', { d: room.fits.name }) : s;
}
