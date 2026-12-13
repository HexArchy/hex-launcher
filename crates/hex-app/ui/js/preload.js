// Background warm-up: after start-up, when the app is idle, fetch the data and the pictures of the screens the user is likely to open next,
// so that Store, Home and a game page open with their art already there (cached content shows at once; the backend refreshes behind it).
// Bounded (counts per stage, a memory cap in parts/artcache.js), paced (3 pictures at a time, started from idle time), and quiet: nothing runs
// while a game is running or the window is hidden, and remote pictures are skipped with "download art" off.
import { state, subscribe, homeRows, recentlyPlayed } from './state.js';
import { imgUrl } from './ipc.js';
import { warm, wireArtCache, stats } from './parts/artcache.js';
import { isQuiet } from './parts/quiet.js';
import { itemArt, storeArtUrls } from './parts/storecard.js';
import { tileSrc, heroSrc } from './parts/art.js';
import { cat, loadFront } from './catalog.js';
import { loadStore } from './shop.js';

const START_DELAY = 3500;   // after boot: the first screen gets the CPU and the network first
const LIMITS = { deals: 24, free: 10, wish: 16, front: 8, home: 14, heroes: 3 };

const idle = (fn, timeout = 1500) => (window.requestIdleCallback ? window.requestIdleCallback(fn, { timeout }) : setTimeout(fn, 60));
const first = (item, n = 1) => storeArtUrls(itemArt(item)).slice(0, n);
const ok = () => !isQuiet() && !document.hidden;

/** Store sections: Deals, Free, Wishlist (what StoreHome holds) and the hero of the Store screen. Order = what opens first. */
export function warmStore(prio = 0) {
  const home = state.store;
  if (!home) return 0;
  const urls = [];
  const deals = [...(home.deals || [])].sort((a, b) => b.discountPercent - a.discountPercent).slice(0, LIMITS.deals);
  const hero = home.hero && (home.hero.kind === 'freeGame' ? home.hero.free : home.hero.item);
  if (hero) urls.push(...storeArtUrls([hero.hero, hero.image]).slice(0, 1));
  const tab = state.storeTab;
  const groups = {
    deals: deals.map((d) => d.item),
    free: (home.free || []).filter((g) => !g.mystery).slice(0, LIMITS.free).map((g) => ({ key: g.key, image: g.image })),
    wishlist: (home.wishlist || []).slice(0, LIMITS.wish),
  };
  const order = [tab, 'wishlist', 'deals', 'free'].filter((k, i, a) => groups[k] && a.indexOf(k) === i);
  for (const k of order) for (const it of groups[k]) urls.push(...first(it));
  warm(urls, prio);
  return urls.length;
}

/** Catalogue front rows (top sellers, new, coming soon, GOG / Epic extras are left to their own screen). */
export function warmFront(prio = 0) {
  const f = cat.front;
  if (!f) return 0;
  const urls = [];
  for (const list of [f.topSellers, f.newReleases, f.comingSoon]) for (const it of (list || []).slice(0, LIMITS.front)) urls.push(...first(it));
  warm(urls, prio);
  return urls.length;
}

/** Home rows: the first tiles of every row, in the shape Home draws them (library cover / square art), then the heroes of the games in reach. */
export function warmHome(prio = 0) {
  const urls = [];
  const rows = homeRows(false);
  const seen = new Set();
  const add = (g, sq) => { const s = tileSrc(g, sq); if (s && !seen.has(s)) { seen.add(s); urls.push(s); } };
  const top = recentlyPlayed(LIMITS.home);
  top.forEach((g) => add(g, true));
  for (const r of rows) r.games.slice(0, LIMITS.home).forEach((g) => add(g, false));
  warm(urls, prio);
  // game page / Home backdrop: window-sized hero of the games most likely to be focused next (decoded once, not kept)
  const heroes = top.slice(0, LIMITS.heroes).map(heroSrc).filter(Boolean);
  const covers = top.slice(0, LIMITS.heroes).map((g) => imgUrl(g.cover, Math.round(innerWidth * (devicePixelRatio || 1) * 0.35))).filter(Boolean);
  warm([...heroes, ...covers], 0, { hold: false });
  return urls.length + heroes.length;
}

let started = false, timer = 0;
const debounced = (fn, ms) => () => { clearTimeout(timer); timer = setTimeout(() => idle(fn), ms); };

/** Call once the first screen is up. */
export function startPreload() {
  if (started) return;
  started = true;
  wireArtCache();
  const run = async () => {
    if (!ok()) { setTimeout(run, 5000); return; }   // a game is running / the window is hidden: try again later
    try { await loadStore(); } catch (e) { /* offline: the cached answer is what it is */ }
    warmStore();
    idle(() => { warmHome(); }, 3000);
    // the catalogue front (a cached answer from the backend; it goes to the network only when its own cache is old)
    idle(async () => { if (!ok()) return; try { await loadFront(); } catch (e) { /* offline */ } warmFront(); }, 6000);
  };
  setTimeout(() => idle(run, 4000), START_DELAY);
  // follow the data: a new StoreHome / library / catalogue answer warms its own art (debounced, low priority)
  const again = debounced(() => { if (ok()) { warmStore(); warmHome(); } }, 2500);
  subscribe((keys) => {
    if (keys.has('store') || keys.has('libVer') || keys.has('settings')) again();
    if (keys.has('catVer') && cat.front) idle(() => warmFront(), 2000);
    // the user opened a Store tab / the Store: what it shows now goes first
    if ((keys.has('storeTab') || (keys.has('screen') && state.screen === 'store')) && state.store) warmStore(1);
  });
}

export { stats as preloadStats };
