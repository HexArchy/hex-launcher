// Background warm-up: once the app is idle after start-up, fetches the data and pictures of the screens the user is likely
// to open next, so Store, Home and a game page open with their art already there.
// Bounded (counts per stage, memory cap in parts/artcache.js), paced and quiet: nothing runs while a game is running or
// the window is hidden, and remote pictures are skipped with "download art" off.
import { state, subscribe, homeRows, homeGames, recentlyPlayed, isChild } from './state.js';
import { warmSearch } from './libsearch.js';
import { imgUrl } from './ipc.js';
import { warm, wireArtCache, stats } from './parts/artcache.js';
import { isQuiet } from './parts/quiet.js';
import { itemArt, storeArtUrls } from './parts/storecard.js';
import { tileSrc, heroSrc, ROW_TILE } from './parts/art.js';
import { startNextup } from './parts/nextup.js';
import { cat, loadFront } from './catalog.js';
import { loadStore } from './shop.js';
import { warmScreens } from './lazy.js';

const START_DELAY = 3500;   // the first screen gets the CPU and the network first
const LOCAL_DELAY = 1500;
const LIMITS = { deals: 24, free: 10, wish: 16, front: 8, home: 14, covers: 3 };

const idle = (fn, timeout = 1500) => (window.requestIdleCallback ? window.requestIdleCallback(fn, { timeout }) : setTimeout(fn, 60));
const first = (item, n = 1) => storeArtUrls(itemArt(item)).slice(0, n);
const ok = () => !isQuiet() && !document.hidden;

/** Store sections (deals, free, wishlist) and the hero of the Store screen, in the order they open. */
export function warmStore(prio = 0) {
  const home = state.store;
  if (!home) return 0;
  const urls = [];
  const deals = (home.deals || []).slice(0, LIMITS.deals);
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

/** Catalogue front rows: top sellers, new releases, coming soon. */
export function warmFront(prio = 0) {
  const f = cat.front;
  if (!f) return 0;
  const urls = [];
  for (const list of [f.topSellers, f.newReleases, f.comingSoon]) for (const it of (list || []).slice(0, LIMITS.front)) urls.push(...first(it));
  warm(urls, prio);
  return urls.length;
}

/** The first tiles of every Home row in the shape Home draws them, then the covers of the games in reach (their backdrops: parts/nextup.js). */
export function warmHome(prio = 0) {
  const urls = [];
  const rows = homeRows();
  const seen = new Set();
  const add = (g, sq) => { const s = tileSrc(g, sq, sq ? 1 : ROW_TILE); if (s && !seen.has(s)) { seen.add(s); urls.push(s); } };
  const top = recentlyPlayed(LIMITS.home);
  top.forEach((g) => add(g, true));
  for (const r of rows) r.games.slice(0, LIMITS.home).forEach((g) => add(g, false));
  warm(urls, prio, { owner: 'home' });
  const covers = top.slice(0, LIMITS.covers).map((g) => imgUrl(g.cover, Math.round(innerWidth * (devicePixelRatio || 1) * 0.35))).filter(Boolean);
  warm(covers, 0, { hold: false, owner: 'home' });
  return urls.length;
}

/** Once the window is looked at and no game is in front of it; no timer, Hex may lie in the tray for days. */
function whenOk(fn) {
  const events = [[document, 'visibilitychange'], [window, 'focus']];
  const look = () => setTimeout(() => { if (!waiting || !ok()) return; waiting = false; off(); events.forEach(([e, n]) => e.removeEventListener(n, look)); fn(); }, 0);
  let waiting = true;
  events.forEach(([e, n]) => e.addEventListener(n, look));
  const off = subscribe((keys) => { if (keys.has('running')) look(); });
}

/** The backdrop the next start will most likely show first: the start asks for it before the page is there. */
function noteFirst() {
  const src = state.settings.wallpaper || isChild() ? null : heroSrc(homeGames()[0]);
  try {
    if (src) localStorage.setItem('hex.hero0', JSON.stringify({ url: src, vw: innerWidth, vh: innerHeight, dpr: devicePixelRatio }));
    else localStorage.removeItem('hex.hero0');
  } catch { /* quota */ }
}

let started = false, timer = 0;
const debounced = (fn, ms) => () => { clearTimeout(timer); timer = setTimeout(() => idle(fn), ms); };

/** Call once, when the first screen is up. `prepare` draws what the first screen left out. */
export function startPreload(prepare = () => {}) {
  if (started) return;
  started = true;
  wireArtCache();
  startNextup();
  // the user's own computer, no network and no pictures: the library list, the files of the other screens, the search index
  setTimeout(() => idle(() => { prepare(); warmScreens(idle); idle(warmSearch, 4000); idle(() => import('./savesgate.js').catch(() => {})); }, 4000), LOCAL_DELAY);
  const run = async () => {
    if (!ok()) { whenOk(() => idle(run, 4000)); return; }
    if (isChild()) { idle(() => { warmHome(); }, 3000); return; }   // no store there
    try { await loadStore(); } catch (e) { /* offline: the cached answer is what it is */ }
    warmStore();
    idle(() => { warmHome(); }, 3000);
    // the backend answers from its cache and goes to the network only when that is old
    idle(async () => { if (!ok()) return; try { await loadFront(); } catch (e) { /* offline */ } warmFront(); }, 6000);
  };
  setTimeout(() => idle(run, 4000), START_DELAY);
  noteFirst();
  // new store, library or catalogue data warms its own art
  const again = debounced(() => { if (ok()) { warmStore(); warmHome(); } }, 2500);
  subscribe((keys) => {
    if (keys.has('libVer') || keys.has('settings')) idle(noteFirst);
    if (keys.has('store') || keys.has('libVer') || keys.has('settings')) again();
    if (keys.has('catVer') && cat.front) idle(() => warmFront(), 2000);
    // what the opened Store tab shows goes first
    if ((keys.has('storeTab') || (keys.has('screen') && state.screen === 'store')) && state.store) warmStore(1);
  });
}

export { stats as preloadStats };
