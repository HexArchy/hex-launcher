// What the user decided about Home: pinned games at the front of the tile row, and the order of the rows under it.
// Both live in Settings (homePins, homeRows), so every profile has its own. Entries this build can not show right now
// (an uninstalled source, a switched-off add-on, a row from a newer version) keep their place in the saved lists.
import { state, set, homeRowConfig, pinnedGames, gameById } from './state.js';
import { patchSettings } from './actions.js';
import { toast } from './parts/toast.js';
import { t } from './i18n.js';

export const PINS_MAX = 20;
const ROWS_MAX = 80;   // Settings::HOME_ROWS_MAX

/** A pin follows its game when another store's copy stands for the tile (js/copies.js). */
const saved = () => [...new Set((Array.isArray(state.settings.homePins) ? state.settings.homePins : []).map((id) => (gameById(id) || { id }).id))];
export const isPinned = (id) => saved().includes(id);

/** `all` with the entries of `order` rearranged among themselves; every other entry keeps its slot. */
export function weave(all, order) {
  const mine = new Set(order), next = order.slice();
  return all.map((id) => (mine.has(id) ? next.shift() : id));
}

/** `next` plus the entries of `old` it does not know, each right after the entry it followed. */
export function keepUnknown(old, next) {
  const has = new Set(next.map((r) => r.id)), out = next.slice();
  old.forEach((r, i) => {
    if (!r || !r.id || has.has(r.id)) return;
    has.add(r.id);
    out.splice(i ? out.findIndex((x) => x.id === old[i - 1].id) + 1 : 0, 0, r);
  });
  for (let i = out.length - 1; i >= 0 && out.length > ROWS_MAX; i--) if (!next.includes(out[i])) out.splice(i, 1);
  return out;
}

/** `list` with the item at `from` moved to `to` (clamped). */
export function moved(list, from, to) {
  const out = list.slice(), [x] = out.splice(from, 1);
  out.splice(Math.max(0, Math.min(out.length, to)), 0, x);
  return out;
}

export function togglePin(id) {
  const pins = saved();
  if (pins.includes(id)) return patchSettings({ homePins: pins.filter((x) => x !== id) });
  if (pins.length >= PINS_MAX) { toast(t('home.pinsFull', { n: PINS_MAX })); return Promise.resolve(); }
  toast(t('home.pinned'));
  return patchSettings({ homePins: [...pins, id] });
}

/** Save a new order of the pins that are on the screen. */
export const savePinOrder = (ids) => patchSettings({ homePins: weave(saved(), ids) });

// ---- moving a pinned tile on Home: the order lives in state.homeMove until it is confirmed, so held arrows do not write settings
export function startPinMove(id) {
  const pins = pinnedGames().map((g) => g.id);
  if (pins.length > 1 && pins.includes(id)) set({ focusId: id, lastGameId: id, homeMove: { id, pins } });
}
export function stepPin(to) {
  const m = state.homeMove, from = m.pins.indexOf(m.id);
  to = Math.max(0, Math.min(m.pins.length - 1, to));
  if (from >= 0 && to !== from) set({ homeMove: { id: m.id, pins: moved(m.pins, from, to) } });
}
export function endPinMove() {
  const m = state.homeMove;
  if (!m) return;
  const was = pinnedGames(null).map((g) => g.id);
  if (was.join('|') !== m.pins.join('|')) savePinOrder(m.pins);   // the settings change at once, the write follows
  set({ homeMove: null });
}

export const saveRows = (next) => patchSettings({ homeRows: keepUnknown(Array.isArray(state.settings.homeRows) ? state.settings.homeRows : [], next) });
export const toggleRow = (id) => saveRows(homeRowConfig().map((r) => (r.id === id ? { ...r, on: !r.on } : r)));
