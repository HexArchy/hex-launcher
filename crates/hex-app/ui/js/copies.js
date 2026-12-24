// Copies of one game from several stores: they share a tile whose id is that of the copy Play starts. That copy can change (the user
// chose another one, a store was signed out), so a screen or a running game may hold the id of a copy that is not the tile's own.

let games = null, tiles = new Map();

/** The tile a copy belongs to, for ids that are not a tile's own. `list` is replaced on every library change, never changed in place. */
export function tileOfCopy(list, id) {
  if (games !== list) {
    games = list; tiles = new Map();
    for (const g of list) if (g.copies) for (const c of g.copies) tiles.set(c.id, g);
  }
  return tiles.get(id) || null;
}

/** tile id -> id of the copy that was started from it (differs from the tile's own after "Play this copy once"). */
export const started = new Map();

/** Copies that run and were started elsewhere: Hex counts their time and never closes them. */
export const outside = new Set();
export const isOutside = (tile) => outside.has(started.get(tile) || tile);

const HELD = ['pageId', 'focusId', 'lastGameId', 'libFocusId', 'manageId', 'artPickId', 'artEditId'];
/** What to change in the state so that open screens, the focus and running games follow their tiles into a new library. */
export function followTiles(state, list) {
  const own = new Set(list.map((g) => g.id));
  const to = (id) => { const g = own.has(id) ? null : tileOfCopy(list, id); return g ? g.id : id; };
  const patch = {};
  for (const k of HELD) if (state[k] && to(state[k]) !== state[k]) patch[k] = to(state[k]);
  let moved = false;
  const running = {};
  for (const [tile, st] of Object.entries(state.running)) {
    const copy = started.get(tile) || tile, now = to(copy);
    running[now] = st;
    if (now !== tile) { moved = true; started.delete(tile); started.set(now, copy); }
  }
  if (moved) patch.running = running;
  return patch;
}
