// Catalogue state: the front rows, the filtered grid with paging, and the filter query. store.js draws it.
// Every backend call may fail: the screen then shows its offline state with a Retry, never a stack trace.
import { api } from './ipc.js';
import { state, set } from './state.js';
import { lang, t } from './i18n.js';
import { moneyText } from './parts/priceline.js';

export const SORTS = ['popular', 'new', 'discount', 'rating'];
export const DISCOUNTS = [0, 25, 50, 75];
export const RATINGS = [0, 70, 80, 90];

export const defaultQuery = () => ({
  sort: 'popular', start: 0, tags: [], maxPrice: null, minDiscount: 0, minRating: 0,
  releasedOnly: true, comingSoon: false, freeToPlay: false, ru: 'any', deck: 'any', controller: false,
  hideOwned: false, hideIgnored: true, lang: lang(),
});

/** The user-facing filters: everything except sort, lang and the paging cursor. */
const FILTER_KEYS = ['tags', 'maxPrice', 'minDiscount', 'minRating', 'releasedOnly', 'comingSoon', 'freeToPlay', 'ru', 'deck', 'controller', 'hideOwned', 'hideIgnored'];

export const cat = {
  mode: 'front',          // 'front' (rows) or 'grid' (filtered list)
  query: defaultQuery(),
  items: [],
  nextStart: 0,
  hasMore: false,
  total: 0,
  loading: false,
  loaded: false,          // the first page arrived or failed
  offline: false,
  stale: false,
  front: null,
  frontLoading: false,
  frontFailed: false,
  meta: null,             // genres, tags, price steps
  metaFailed: false,      // asked for and not answered: the names of the filters are missing
};

let token = 0;
const bump = () => set({ catVer: (state.catVer || 0) + 1 });

export function filtersActive(q = cat.query) {
  const d = defaultQuery();
  return FILTER_KEYS.some((k) => JSON.stringify(q[k]) !== JSON.stringify(d[k]));
}

export async function loadFront(force = false) {
  if (cat.frontLoading || (cat.front && !force && !cat.front.offline)) return;
  cat.frontLoading = true;
  if (force) cat.frontFailed = false;   // a try nobody asked for leaves the text and its button where they are
  bump();
  try { cat.front = await api.shopFront(lang()); cat.frontFailed = !!(cat.front && cat.front.offline); }
  catch (e) { console.error(e); cat.frontFailed = true; }
  cat.frontLoading = false;
  bump();
}

/** The network is back: what is on the screen without an answer asks again, what is there stays. */
export function refillCatalog() {
  if (cat.metaFailed || cat.meta && cat.meta.offline) loadMeta();
  if (cat.mode === 'front') { if (cat.front || cat.frontFailed) loadFront(); }
  else if (!cat.loading && (cat.offline || cat.stale) && !cat.query.start) loadPage(true);
}

export async function loadMeta() {
  if (cat.meta && !cat.meta.offline) return cat.meta;
  try { cat.meta = await api.shopCatalogMeta(lang()); cat.metaFailed = false; } catch (e) { console.error(e); cat.metaFailed = true; }
  bump();
  return cat.meta;
}

/** Open the grid with a fresh query (`patch` on top of the defaults). */
export function openGrid(patch = {}) {
  cat.query = { ...defaultQuery(), ...patch };
  cat.mode = 'grid';
  cat.items = []; cat.nextStart = 0; cat.hasMore = false; cat.total = 0; cat.loaded = false; cat.offline = false;
  loadMeta();
  loadPage(true);
}

export function backToFront() {
  token++;
  cat.mode = 'front'; cat.loading = false;
  bump();
  loadFront();
}

/** Apply the filter sheet's query, keeping the sort. */
export function applyQuery(q) {
  cat.query = { ...q, sort: cat.query.sort, lang: lang() };
  cat.mode = 'grid';
  cat.items = []; cat.nextStart = 0; cat.hasMore = false; cat.loaded = false;
  loadPage(true);
}

export function setSort(sort) {
  if (cat.query.sort === sort && cat.mode === 'grid') return;
  cat.query = { ...cat.query, sort };
  cat.mode = 'grid';
  cat.items = []; cat.nextStart = 0; cat.hasMore = false; cat.loaded = false;
  loadPage(true);
}

export const resetFilters = () => applyQuery({ ...defaultQuery(), sort: cat.query.sort });

export function loadMore() {
  if (cat.loading || !cat.hasMore) return;
  loadPage(false);
}

/** Read a page. An empty page while more exists is followed up a few times so the grid is never a dead end. */
async function loadPage(first, hops = 0) {
  const my = ++token;
  cat.loading = true; cat.query = { ...cat.query, lang: lang(), start: first ? 0 : cat.nextStart };
  if (first || !cat.items.length) bump(); else set({ catMore: (state.catMore || 0) + 1 });   // a next page: only the button below the list says so
  let p = null;
  try { p = await api.shopCatalog(cat.query); } catch (e) { console.error(e); }
  if (my !== token) return;
  cat.loading = false; cat.loaded = true;
  if (!p) { cat.offline = true; cat.stale = false; bump(); return; }
  cat.offline = !!p.offline; cat.stale = !!p.stale;
  const kept = first ? [] : cat.items, seen = new Set(kept.map((i) => i.key));
  cat.items = [...kept, ...p.items.filter((i) => !seen.has(i.key))];
  cat.nextStart = p.nextStart; cat.hasMore = !!p.hasMore; cat.total = p.total || 0;
  bump();
  if (!p.items.length && p.hasMore && hops < 3) loadPage(false, hops + 1);
}

/** Hide (or unhide) a game; it leaves the lists at once. */
export async function ignoreItem(key, on) {
  try { await api.shopIgnore(key, on); } catch (e) { console.error(e); return false; }
  const drop = (l) => (l || []).filter((i) => i.key !== key);
  if (on && cat.query.hideIgnored) {
    cat.items = drop(cat.items);
    if (cat.front) cat.front = { ...cat.front, topSellers: drop(cat.front.topSellers), newReleases: drop(cat.front.newReleases), comingSoon: drop(cat.front.comingSoon) };
  } else {
    const flip = (l) => (l || []).map((i) => (i.key === key ? { ...i, ignored: on } : i));
    cat.items = flip(cat.items);
  }
  bump();
  return true;
}

/** The short summary under the toolbar: "Action · up to 500 ₽ · +2", with at most `most` filters by name. */
export function summary(q = cat.query, meta = cat.meta, most = 3) {
  const parts = [];
  const tagName = (id) => { const f = meta && (meta.tags.find((x) => x.id === id) || meta.genres.find((x) => x.id === id)); return f ? f.name : '#' + id; };
  q.tags.forEach((id) => parts.push(tagName(id)));
  if (q.comingSoon) parts.push(t('cat.sum.soon')); else if (!q.releasedOnly) parts.push(t('cat.sum.unreleased'));
  if (q.freeToPlay) parts.push(t('cat.sum.free'));
  if (q.maxPrice != null) parts.push(t('cat.sum.price', { price: moneyText({ minor: q.maxPrice, currency: (meta && meta.currency) || 'RUB' }) }));
  if (q.minDiscount) parts.push(t('cat.sum.disc', { n: q.minDiscount }));
  if (q.minRating) parts.push(t('cat.sum.rating', { n: q.minRating }));
  if (q.ru !== 'any') parts.push(t({ interface: 'sheet.ruInterface', voice: 'sheet.ruVoice', subtitles: 'sheet.ruSubs' }[q.ru]));
  if (q.deck !== 'any') parts.push('Deck: ' + t(q.deck === 'verified' ? 'sheet.deckVerified' : 'sheet.deckPlayable'));
  if (q.controller) parts.push(t('cat.sum.pad'));
  if (q.hideOwned) parts.push(t('cat.sum.hideOwned'));
  if (!q.hideIgnored) parts.push(t('cat.sum.showIgnored'));
  return parts.length > most ? [...parts.slice(0, most), t('cat.sum.more', { n: parts.length - most })].join(' · ') : parts.join(' · ');
}

/** How many filters are set, as many as the summary names. "Coming soon" is one choice that changes two fields, every genre is one of its own. */
export function filtersCount(q = cat.query) {
  const d = defaultQuery();
  return FILTER_KEYS.filter((k) => !(k === 'releasedOnly' && q.comingSoon) && JSON.stringify(q[k]) !== JSON.stringify(d[k])).length + Math.max(0, q.tags.length - 1);
}
