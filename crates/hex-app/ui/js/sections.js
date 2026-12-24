// One rule for LB / RB (Ctrl + Left / Right) in the whole app: they switch the sections of the screen one is on, and stop at the first and
// the last. A screen without sections ignores them, and so does everything behind a viewer, a sheet or a menu.
/** The section beside `now` in `list`, or null where there is none. */
export const beside = (list, now, d) => { const i = list.indexOf(now); return i < 0 ? null : list[i + d] ?? null; };
