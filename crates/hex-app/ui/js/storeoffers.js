// What the page of a store game offers, worked out without a screen: the giveaway that runs now, and the prices in the order they are shown.

/** The giveaway of `key` that runs now: { url, endsAt, epic }, or null. `home`: the StoreHome (state.store). */
export function giveawayOf(home, key, now = Date.now() / 1000) {
  if (!home || !key) return null;
  const g = (home.free || []).find((x) => x.key === key && x.state === 'now') || ((home.wishlist || []).find((x) => x.key === key) || {}).freeNow;
  if (!g || !g.url || (g.endsAt && g.endsAt <= now)) return null;
  return { url: g.url, endsAt: g.endsAt || null, epic: g.store === 'epic' || /^epic:/.test(g.key || '') };
}
