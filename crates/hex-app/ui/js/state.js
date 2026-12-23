// The single store and its selectors. Views subscribe and patch their DOM; nothing here touches it.
import { api } from './ipc.js';
import { normalize, debounce } from './util.js';
import { fuzzyMatch } from './fuzzy.js';

export const SPECIAL_LIB = '#lib';

export const state = {
  games: [],
  launchers: [],
  thirdParty: [],      // launcher groups on this PC (Minecraft and its launchers): [{ id, name, launchers, current, chosen }]
  libVer: 0,           // bumped whenever games change
  settings: {
    view: 'home', segment: 'installed', sort: 'recent', launcher: null, coverSize: 250,
    showHidden: false, startFullscreen: false, rescanOnStart: true, reduceMotion: false,
    aiUpscale: false, setupDone: false, language: 'auto', downloadArt: true,
    autostart: false, disabledSources: [], uiScale: 100,
    tray: false, startMinimized: false, bigScreen: false, bigScreenOnPad: false, vibration: 'soft', lightBar: 'keep', theme: 'dark', accent: 'white', wallpaper: null,
    homeRows: [], homePins: [],
  },
  components: {},      // id -> ComponentInfo
  screen: 'home',      // home (Games tab) | store | storepage | page | library
  pageFrom: 'home',    // where Esc on the game page returns to
  pageId: null,
  storeTab: 'wishlist',// store sub-tab: wishlist | free | deals
  storePageKey: null,  // store key (steam:<appid>) shown on the store game page
  storePageArt: null,  // { cover, hero } of the tile the page was opened from, shown while the page loads
  storePageTitle: null,// title shown while it loads
  storeFrom: 'store',  // screen Esc on the store page returns to
  store: null,         // shop_home answer
  catVer: 0,           // bumped whenever the catalogue state (js/catalog.js) changes
  storeBadge: false,   // dot on the Store tab: a wishlist game got cheaper / a new free game
  shopSettings: null,
  shopRates: null,     // CBR rates { date, perRub } for "show prices in" (loaded on demand)
  backdrop: null,      // art of the focused store item: { id, hero, cover } (see shop.js)
  focusId: null,       // focused tile on home: game id or SPECIAL_LIB
  lastGameId: null,    // last focused real game (keeps the background while a special tile is focused)
  segment: 'installed',// library: installed | all | favorites | hidden
  sort: 'recent',      // library: recent | name | time | size
  launcher: null,      // library launcher filter: Source | null
  libFocusId: null,
  libFilter: { genre: null, status: null, collection: null, text: '' },
  collections: [],
  genres: {},          // game id -> [{ id, name }] from cached Steam appdetails
  platforms: {},       // game id -> { windows, mac, linux } from cached Steam appdetails (Home on macOS)
  homeRows: false,     // Home shows the list of rows under the hero (Down / the chevron), not the hero
  homeRowsReady: false,// a Home row is on and has games: Home can open the list of rows
  homeMove: null,      // a pinned tile is being moved on Home: { id, pins } (js/homeprefs.js)
  homeJump: null,      // a row id Home should scroll to once (e.g. 'recent' after a new game was found)
  pageInfo: false,     // the game page opens straight on its second screen (Down on Home); Up from its top goes back where it came from
  recsVer: 0,          // bumped when the store recommendations for the Home row arrive
  running: {},         // id -> launching | running
  stage: null,         // launch screen (parts/stage.js): null | 'cover' (the game is starting) | 'play' (the game is in front) | 'return' (coming back)
  loading: true,
  refreshing: false,
  maximized: false,
  fullscreen: false,
  launchBig: false,    // started with --big-screen: Back on Home offers to leave the mode
  overlay: null,       // null | search | settings | wizard | stats | friends | trophies | gametro | manage | artpick
  artPickId: null,     // the game of the "Картинки игры" screen
  manageId: null,      // the game of the "Управление игрой" screen
  prepare: null,       // prepare-progress (first scan, art pass)
  platform: null,      // platform_capabilities: what this OS can do (features.*); null until loaded = show everything
  env: null,           // get_environment
  scanFailed: false,
  input: 'mouse',      // last input device: mouse | kbd | pad (hint bar glyphs, on-screen keyboard)
  padKind: 'xbox',     // controller family of the active pad: ps | xbox | switch | generic (button glyphs)
  accounts: [],
  notes: { items: [], unread: 0 },   // notification centre (notes_list)
  settingsPage: null,  // settings page to open next (e.g. 'notifications' from the bell)
  display: null,       // display_info (null until loaded or when unavailable)
  friends: { enabled: false, inGame: 0, online: 0 },   // friends panel: the numbers on the top-bar icon (friends_count)
  steamKeySet: false,  // the optional Steam Web API key is stored (get_extras_settings); the key itself never comes back
  friendsCfg: null,    // FriendsConfig from friends_get_config (switches per platform, Xbox sign-in)
  trophyVer: 0,        // bumped when trophy answers change (a session ended, the library scan moved): the page line, details and overview ask again
  steamAcc: null,      // steam_accounts / steam-accounts-changed (accounts Steam remembers on this PC)
  steamVer: 0,         // bumped when the signed-in Steam account changed: owners on game pages are asked again
  steamBusy: false,    // a Steam switch is running
  wizardStart: null,   // design-time: the wizard step to open first (#wizard/friends)
  addons: [],          // addons_list (js/addons.js)
  addonVer: 0,         // bumped whenever the addon list changes
  addonSections: {},   // addon home sections: 'addon:<id>:<section>' -> { addon, title, items } (items are Game-shaped)
  addonGames: [],      // games provided by addon library sources (Game-shaped, `addon` set)
  baseGames: [],       // the library as the backend sent it (built-in integrations)
  providers: [],       // addons_providers: who answers for Steam / EA / ... (built-in code or an addon)
  overridden: [],      // integrations whose library an addon answers right now: their built-in games are left out of `games`
  providerGames: [],   // games the overriding addons returned (Game-shaped, `addon.kind === 'provider'`)
  artOverrides: {},    // game id -> { cover, square, hero, logo } from an addon that overrides only the art of an integration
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
      for (const fn of subs) { try { fn(keys); } catch (e) { console.error(e); } }   // one broken screen must not starve the others
    });
  }
}

/** The library the UI shows: the built-in games (minus those of an integration an addon answers for, with art from an art-only override),
 *  the overriding addons' games, and the games of addon library sources. */
export function composeGames(base = state.baseGames) {
  const over = state.overridden, art = state.artOverrides;
  const own = base.filter((g) => !over.includes(g.source)).map((g) => (art[g.id] ? { ...g, ...art[g.id] } : g));
  return [...own, ...state.providerGames, ...state.addonGames];
}

export function setLibrary(payload) {
  const collections = payload.collections || [];
  const f = state.libFilter;
  set({ baseGames: payload.games, games: composeGames(payload.games), launchers: payload.launchers, collections, libVer: state.libVer + 1, loading: false,
    ...(f.collection && !collections.includes(f.collection) ? { libFilter: { ...f, collection: null } } : {}) });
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

const cmpAdded = (a, b) => (b.addedAt || 0) - (a.addedAt || 0) || cmpName(a, b);
const NEW_DAYS = 60, BACK_DAYS = 30;
export const onMac = () => !!(state.platform && state.platform.os === 'macos');
/** CrossOver or Whisky is on this Mac (its source was detected). */
export const hasCrossover = () => (state.launchers || []).some((l) => l.source === 'crossover' && l.installed);
/** How a game runs on this Mac: 'native', 'crossover' (in a bottle, or ProtonDB platinum/gold), 'maybe' (silver/bronze),
 *  'no' (borked), or null when nothing is known (no Steam app behind it, data not fetched yet). */
export const macRun = (g) => {
  if (!g) return null;
  if (g.source === 'crossover') return 'crossover';
  const p = state.platforms[g.id];
  if (!p) return null;
  if (p.mac) return 'native';
  return { platinum: 'crossover', gold: 'crossover', silver: 'maybe', bronze: 'maybe', borked: 'no' }[p.wine] || null;
};
/** macOS: does the game run here? Installed and custom games do; a store game only when its Steam page lists macOS. Games
 *  without store data (Riot, Battle.net, not fetched yet) are left out: the Library still shows everything. */
export const runsHere = (g) => {
  if (!onMac() || g.installed || g.source === 'custom') return true;
  const r = macRun(g);
  // Wine-friendly Windows games count once CrossOver / Whisky is here
  return r === 'native' || (r === 'crossover' && hasCrossover());
};
const liveAll = () => state.games.filter((g) => !g.hidden && !g.addon && launcherOn(g.source));
/** Home lists: on macOS only what runs on this Mac, unless that leaves nothing (store data not loaded yet). */
const liveGames = () => {
  const all = liveAll();
  if (!onMac()) return all;
  const here = all.filter(runsHere);
  return here.length ? here : all;
};

/** Home rows under the hero: `col:<name>` for every collection, `addon:<id>:<section>` for add-ons, and what other features register. All are off until the
 *  user turns them on (an add-on's row is on: installing it was the choice). `continue` of older versions repeated the tile row above it and is gone. */
const extraRows = [];
/** Adds rows to Home and to "Arrange Home". `list()` answers [{ id, label, games: () => Game[], hint?, on? }] and is asked each time, so rows may come and go. */
export function registerHomeRows(list) { extraRows.push(list); }
const extraDefs = () => extraRows.flatMap((f) => { try { return f() || []; } catch (e) { console.error(e); return []; } });
export const extraRow = (id) => extraDefs().find((r) => r.id === id) || null;
export const isColRow = (id) => id.startsWith('col:');
/** An addon's home section (`addon:<id>:<section>`); its store deals live in the same map but are not Home rows. */
export const isAddonRow = (id) => id.startsWith('addon:') && !id.includes(':store:');
const addonRowIds = () => Object.keys(state.addonSections).filter(isAddonRow);

export function homeRowGames(id) {
  if (isAddonRow(id)) return ((state.addonSections[id] || {}).items || []).slice();   // an addon's own row
  const extra = extraRow(id);
  if (extra) return extra.games();
  const list = liveGames();
  if (id === 'favorites') return list.filter((g) => g.favorite).sort(cmpRecent);
  if (id === 'recent') {
    const since = Date.now() / 1000 - NEW_DAYS * 86400;
    return list.filter((g) => g.addedAt && g.addedAt > since).sort(cmpAdded).slice(0, 30);
  }
  if (id === 'notInstalled') return list.filter((g) => !g.installed && g.owned !== false).sort((a, b) => b.playtimeSecs - a.playtimeSecs || cmpName(a, b)).slice(0, 60);
  if (id === 'back') {   // played for real once, not lately, not finished: what the tile row has pushed out of sight
    const before = Date.now() / 1000 - BACK_DAYS * 86400;
    return list.filter((g) => g.installed && g.lastPlayed && g.lastPlayed < before && g.playtimeSecs >= 3600 && g.status !== 'done' && g.status !== 'dropped')
      .sort((a, b) => b.playtimeSecs - a.playtimeSecs || cmpName(a, b)).slice(0, 30);
  }
  if (id === 'unplayed') return list.filter((g) => g.installed && !g.lastPlayed && g.playtimeSecs < 60).sort(cmpAdded).slice(0, 60);
  if (isColRow(id)) { const c = id.slice(4); return list.filter((g) => (g.collections || []).includes(c)).sort(cmpRecent).slice(0, 60); }
  return [];
}

/** Every row the user can switch on / off, in their order: [{ id, on }]. Saved choices first (rows that can not be shown, like a deleted collection, are left
 *  out here and stay in the settings, see homeprefs.js);
 *  rows the user has not seen yet (a new collection) slot in after the row that precedes them by default, with their default switch. */
export function homeRowConfig() {
  const extra = extraDefs(), extraOn = new Map(extra.map((r) => [r.id, !!r.on]));
  const dflt = [...new Set(['favorites', 'recent', 'back', 'unplayed', ...state.collections.map((c) => 'col:' + c), ...extra.map((r) => r.id), 'notInstalled', 'recs', ...addonRowIds()])];
  const known = new Set(dflt);
  const saved = Array.isArray(state.settings.homeRows) ? state.settings.homeRows : [];
  const out = [], seen = new Set();
  for (const r of saved) if (r && known.has(r.id) && !seen.has(r.id)) { seen.add(r.id); out.push({ id: r.id, on: !!r.on }); }
  dflt.forEach((id, k) => {
    if (seen.has(id)) return;
    seen.add(id);
    const at = out.reduce((a, r, i) => (dflt.indexOf(r.id) < k ? i + 1 : a), 0);
    out.splice(at, 0, { id, on: extraOn.get(id) ?? isAddonRow(id) });
  });
  return out;
}

/** The rows that are on and have something to show. `recs` has no library games: it is filled from the store (see recs.js) and is listed when there is a genre to go on. */
export function homeRows(recsReady = false) {
  return homeRowConfig().filter((r) => r.on).map((r) => ({ id: r.id, games: homeRowGames(r.id) })).filter((r) => (r.id === 'recs' ? recsReady : r.games.length));
}

const HOME_TILES = 40;   // the tile row ends with the Library: past this it is quicker there
const FRESH_DAYS = 14;
/** The user's pinned games that can be shown, in their order (also ones that are not installed). `move` is the unsaved order while a tile is being moved. */
export function pinnedGames(move = state.homeMove) {
  const ids = move ? move.pins : state.settings.homePins;
  if (!Array.isArray(ids) || !ids.length) return [];
  const all = new Map(liveAll().map((g) => [g.id, g]));
  return ids.map((id) => all.get(id)).filter(Boolean);
}

/** Home top row: pinned games, then the installed ones (all games when nothing is installed). The last played comes first, right after it games that
 *  arrived in the last two weeks and were never started, then by last played. Never played ones go by the launcher's playtime, then by name. */
export function homeGames() {
  const pins = pinnedGames(), pinned = new Set(pins.map((g) => g.id));
  const list = liveGames(), inst = list.filter((g) => g.installed);
  const since = Date.now() / 1000 - FRESH_DAYS * 86400;
  const at = (g) => g.lastPlayed || (g.addedAt > since ? g.addedAt : 0);
  const rest = (inst.length ? inst : list).filter((g) => !pinned.has(g.id)).sort((a, b) => at(b) - at(a) || b.playtimeSecs - a.playtimeSecs || cmpName(a, b));
  const last = rest.findIndex((g) => g.lastPlayed);
  if (last > 0) rest.unshift(...rest.splice(last, 1));
  return [...pins, ...rest.slice(0, Math.max(0, HOME_TILES - pins.length))];
}

/** Games played most recently (independent of the chosen Home section); falls back to the default Home list when nothing was played. */
export function recentlyPlayed(n = 8) {
  const played = liveGames().filter((g) => g.lastPlayed).sort(cmpRecent);
  return (played.length ? played : homeGames()).slice(0, n);
}

export const STATUSES = ['playing', 'done', 'planned', 'dropped'];
export const filtersActive = (f = state.libFilter) => f.genre != null || !!f.status || !!f.collection || !!f.text.trim();
export const NO_FILTER = () => ({ genre: null, status: null, collection: null, text: '' });

/** Library list for the current segment / launcher / filters / sort. */
export function libraryGames() {
  const { segment, launcher, sort, libFilter: f } = state;
  const q = normalize(f.text.trim());
  return state.games
    .filter((g) => {
      if (!launcherOn(g.source) || (launcher && g.source !== launcher)) return false;
      if (segment === 'hidden') { if (!g.hidden) return false; } else if (g.hidden && !state.settings.showHidden) return false;
      if ((segment === 'installed' && !g.installed) || (segment === 'favorites' && !g.favorite)) return false;
      if (f.status && g.status !== f.status) return false;
      if (f.collection && !(g.collections || []).includes(f.collection)) return false;
      if (f.genre != null && !(state.genres[g.id] || []).some((x) => x.id === f.genre)) return false;
      return !q || normalize(g.title).includes(q);
    })
    .sort(SORTS[sort] || cmpRecent);
}

/** Games hidden by the user (the "Скрытые" segment appears only when there are some). */
export const hiddenCount = () => state.games.filter((g) => g.hidden && launcherOn(g.source)).length;

/** Distinct genres known for the games of the library, by name: [{ id, name }]. */
export function knownGenres() {
  const m = new Map();
  for (const l of Object.values(state.genres)) for (const x of l) if (!m.has(x.id)) m.set(x.id, x.name);
  return [...m].map(([id, name]) => ({ id, name })).sort((a, b) => a.name.localeCompare(b.name, 'ru'));
}

export function searchGames(query) {
  const q = normalize(query.trim());
  if (!q) return [];
  const exact = state.games.filter((g) => shown(g) && normalize(g.title).includes(q)).sort(cmpRecent);
  // then close matches: a typo, a missing letter, a title typed in Cyrillic (fuzzy.js)
  const have = new Set(exact.map((g) => g.id));
  return [...exact, ...state.games.filter((g) => shown(g) && !have.has(g.id) && fuzzyMatch(query, g.title)).sort(cmpRecent).slice(0, 6)];
}

export function launcherInfo(source) { return state.launchers.find((l) => l.source === source) || null; }

// ---- persistence of view settings

/** Only the view fields: the rest of the settings is never sent from here, so it can not be overwritten with an old copy. */
export function viewPatch() {
  const s = state;
  return { view: s.screen === 'library' ? 'library' : 'home', segment: s.segment, sort: s.sort, launcher: s.launcher };
}

let settingsSeq = 0;
/** Save a patch (only the fields given). The answer is the full stored settings; only the newest answer is applied, so replies
 *  arriving out of order can not bring back an older state. Throws when the backend refuses. */
export async function savePatch(patch) {
  const seq = ++settingsSeq;
  const v = await api.setSettings(patch);
  if (seq === settingsSeq) set({ settings: { ...v } });
  return v;
}

const persist = debounce(() => { savePatch(viewPatch()).catch(() => {}); }, 600);
export function persistView() { persist(); }

// ---- launchers the user switched off (wizard / settings) and the first-run flag

/** The backend writes `setupDone`; `onboarded` is accepted as an alias on read. */
export const isOnboarded = (s = state.settings) => (s.setupDone ?? s.onboarded) === true;
export const launcherOn = (source) => !(state.settings.disabledSources || []).includes(source);
/** A launcher counts as found when it is detected or already has games. */
export const launcherFound = (l) => !!l && (l.installed || l.gameCount > 0);

/** Games of a launcher: the library's own count; before the library is loaded (first run), the scan's count. */
export function launcherGameCount(source, scanned = 0) {
  if (state.games.length) { const l = launcherInfo(source); return l ? l.gameCount : scanned || 0; }
  return scanned || 0;
}
