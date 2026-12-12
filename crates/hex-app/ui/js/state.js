// Single store + selectors. Views subscribe and patch their DOM; nothing here touches the DOM.
import { api } from './ipc.js';
import { normalize, debounce } from './util.js';

export const SPECIAL_LIB = '#lib';

export const state = {
  games: [],
  launchers: [],
  libVer: 0,           // bumped whenever games change
  settings: {
    view: 'home', segment: 'installed', sort: 'recent', launcher: null, coverSize: 250,
    showHidden: false, startFullscreen: false, rescanOnStart: true, reduceMotion: false,
    aiUpscale: false, setupDone: false, language: 'auto', downloadArt: true,
    autostart: false, disabledSources: [], uiScale: 100,
  },
  components: {},      // id -> ComponentInfo
  screen: 'home',      // home (Games tab) | store | storepage | page | library
  pageFrom: 'home',    // where Esc on the game page returns to
  pageId: null,        // game shown on the game page
  storeTab: 'wishlist',// store sub-tab: wishlist | free | deals
  storePageKey: null,  // store key (steam:<appid>) shown on the store game page
  storePageTitle: null,// title hint for that page while it loads
  storeFrom: 'store',  // screen Esc on the store page returns to
  store: null,         // StoreHome from shop_home
  catVer: 0,           // bumped whenever the catalogue state (js/catalog.js) changes
  storeBadge: false,   // dot on the Store tab: a wishlist game got cheaper / a new free game
  shopSettings: null,  // ShopSettings (region, ...)
  backdrop: null,      // art of the focused store item: { id, hero, cover } (see shop.js)
  focusId: null,       // focused tile on home: game id or SPECIAL_LIB
  lastGameId: null,    // last focused real game (keeps the background while a special tile is focused)
  segment: 'installed',// library: installed | all | favorites
  sort: 'recent',      // library: recent | name | time | size
  launcher: null,      // library launcher filter: Source | null
  libFocusId: null,
  running: {},         // id -> launching | running
  loading: true,
  refreshing: false,
  maximized: false,
  fullscreen: false,
  overlay: null,       // null | search | settings | wizard
  prepare: null,       // PrepareState from prepare-progress (first scan, art pass)
  env: null,           // Environment from get_environment
  scanFailed: false,
  input: 'mouse',      // last input device: mouse | kbd | pad (hint bar glyphs, on-screen keyboard)
  accounts: [],        // AccountInfo[] from get_accounts / account-changed
};

const subs = new Set();
const dirty = new Set();
let queued = false;

export function subscribe(fn) { subs.add(fn); return () => subs.delete(fn); }

export function set(patch) {
  let any = false;
  for (const k of Object.keys(patch)) {
    if (state[k] !== patch[k]) { state[k] = patch[k]; dirty.add(k); any = true; }
  }
  if (any && !queued) {
    queued = true;
    queueMicrotask(() => {
      queued = false;
      const keys = new Set(dirty);
      dirty.clear();
      for (const fn of subs) fn(keys);
    });
  }
}

export function setLibrary(payload) {
  set({ games: payload.games, launchers: payload.launchers, libVer: state.libVer + 1, loading: false });
}

export const gameById = (id) => state.games.find((g) => g.id === id) || null;

// ---- selectors

const cmpName = (a, b) => a.title.localeCompare(b.title, 'ru', { sensitivity: 'base', numeric: true });
const cmpRecent = (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0) || cmpName(a, b);
export const SORTS = {
  recent: cmpRecent,
  name: cmpName,
  time: (a, b) => b.playtimeSecs - a.playtimeSecs || cmpName(a, b),
  size: (a, b) => (b.sizeBytes || 0) - (a.sizeBytes || 0) || cmpName(a, b),
};

const shown = (g) => launcherOn(g.source) && (!g.hidden || state.settings.showHidden);

/** Launchers that have games (the library "Source" chip), in launcher-bar order. */
export function tabLaunchers() {
  return state.launchers.filter((l) => l.gameCount > 0 && launcherOn(l.source));
}

/** Home row: installed games by last played; all of them only if none is installed. */
export function homeGames() {
  const list = state.games.filter((g) => !g.hidden && launcherOn(g.source));
  const inst = list.filter((g) => g.installed);
  return (inst.length ? inst : list).sort(cmpRecent);
}

/** Library list for the current segment / launcher filter / sort. */
export function libraryGames() {
  const { segment, launcher, sort } = state;
  return state.games
    .filter((g) => shown(g) && (!launcher || g.source === launcher)
      && (segment !== 'installed' || g.installed) && (segment !== 'favorites' || g.favorite))
    .sort(SORTS[sort] || cmpRecent);
}

export function searchGames(query) {
  const q = normalize(query.trim());
  if (!q) return [];
  return state.games.filter((g) => shown(g) && normalize(g.title).includes(q)).sort(cmpRecent);
}

export function launcherInfo(source) { return state.launchers.find((l) => l.source === source) || null; }

// ---- persistence of view settings

export function currentSettings(patch = {}) {
  const s = state;
  return { ...s.settings, view: s.screen === 'library' ? 'library' : 'home', segment: s.segment, sort: s.sort, launcher: s.launcher, ...patch };
}

const persist = debounce(() => {
  api.setSettings(currentSettings()).then((v) => { state.settings = v; }).catch(() => {});
}, 600);
export function persistView() { persist(); }

// ---- launchers the user switched off (wizard / settings) and the first-run flag

/** The backend writes `setupDone`; `onboarded` is accepted as an alias on read. */
export const isOnboarded = (s = state.settings) => (s.setupDone ?? s.onboarded) === true;
export const launcherOn = (source) => !(state.settings.disabledSources || []).includes(source);
/** A launcher counts as found when it is detected or already has games. */
export const launcherFound = (l) => !!l && (l.installed || l.gameCount > 0);
