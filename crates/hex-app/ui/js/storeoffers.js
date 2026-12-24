// What the page of a store game offers, worked out without a screen: the giveaway that runs now, and the prices in the order they are shown.

/** The giveaway of `key` that runs now: { url, endsAt, epic }, or null. `home`: the StoreHome (state.store). */
export function giveawayOf(home, key, now = Date.now() / 1000) {
  if (!home || !key) return null;
  const g = (home.free || []).find((x) => x.key === key && x.state === 'now') || ((home.wishlist || []).find((x) => x.key === key) || {}).freeNow;
  if (!g || !g.url || (g.endsAt && g.endsAt <= now)) return null;
  return { url: g.url, endsAt: g.endsAt || null, epic: g.store === 'epic' || /^epic:/.test(g.key || '') };
}

const OFFICIAL = { steam: 1, gog: 1, epic: 1 };
/** The StorePage a tile already tells: name, price, whose it is. `item`: a StoreItem or WishItem; `url`: its page in the store. The rest is `pending`. */
export function tilePage(key, title, item, url, settings, active = {}) {
  if (!item || !item.ownership || typeof item.inWishlist !== 'boolean') return null;   // a tile that does not know whose the game is
  const store = String(key).split(':')[0], price = item.freeNow ? null : item.priceNow || item.price || null;
  const offer = price && OFFICIAL[store] ? { provider: store, type: 'official', title: item.title || title, url, price, buyable: true, regions: [] } : null;
  return { key, title: item.title || title, image: item.image || null, hero: item.hero || null, ownership: item.ownership,
    inWishlist: item.inWishlist, ignored: !!item.ignored, best: null, steam: store === 'steam' ? offer : null, low: null, verdict: 'unknown', inflated: !!item.inflated,
    plati: { offers: [], hiddenCount: 0, note: 'noData' }, official: offer && store !== 'steam' ? [{ store, offer, note: null }] : [], settings: settings || null, info: null,
    history: [], historyCurrency: null, target: item.target || null, comingSoon: !!item.comingSoon, pending: ['steam', 'gog', 'epic', 'plati'].filter((s) => active[s]) };
}

/** A page from the disk over what the tile said: a price the disk does not know, or knows an older one of, stays the tile's. */
export function overTile(page, tile) {
  if (!tile || (page.ownership && page.ownership.owned)) return page;
  const newer = (a, b) => (!a || (b && (b.price.fetchedAt || 0) > (a.price.fetchedAt || 0)) ? b : a) || null;
  const steam = newer(page.steam, tile.steam), known = page.official || [];
  const official = [...known.map((o) => { const mine = tile.official.find((x) => x.store === o.store); return mine ? { ...o, offer: newer(o.offer, mine.offer) } : o; }), ...tile.official.filter((x) => !known.some((o) => o.store === x.store))];
  const best = page.best && page.best.provider !== 'plati' ? [steam, ...official.map((o) => o.offer)].find((o) => o && o.provider === page.best.provider) || page.best : page.best;
  return { ...page, steam, official, best };
}

/** Where the row "comparing" stands while shops are still to come: on top for sellers of keys, who are mostly the cheapest, below the known prices for the
 *  other stores; so a price that comes takes the place that waited for it. Null: nobody is waited for. */
export function waitsAt(page) {
  const wait = page.pending || [];
  return wait.includes('plati') ? 'top' : wait.length ? 'end' : null;
}

/** The name of an offer's row: the focus stays on it when the prices around it change. */
export const offerKey = (o) => (o.provider === 'plati' ? 'plati:' + o.url : o.provider);

/** The offers of a StorePage: `first` the best one, Steam and the other stores, `more` the other sellers of keys. No offer stands twice. */
export function offersOf(page) {
  const seen = new Set(), fresh = (o) => { const id = o && o.provider + ' ' + o.url; return !!o && !seen.has(id) && !!seen.add(id); };
  const steam = page.settings && page.settings.active && page.settings.active.steam === false ? null : page.steam;   // switched off in the settings
  const first = [page.best, steam, ...(page.official || []).map((x) => x.offer)].filter(fresh);
  return { first, more: page.plati && page.plati.note === 'ok' ? page.plati.offers.filter(fresh) : [] };
}
