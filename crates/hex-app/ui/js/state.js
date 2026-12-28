// The single store and its selectors. Views subscribe and patch their DOM; nothing here touches it.
import { api } from './ipc.js';
import { debounce } from './util.js';
import { lang as uiLang, locale } from './i18n.js';
import { copyIn, matcher, rulesOf, needsData } from './rules.js';
import { tileOfCopy, followTiles } from './copies.js';
import { sortTitle } from './titlekey.js';

export const SPECIAL_LIB = '#lib';

export const state = {
  games: [],
  launchers: [],
  phoneHere: false,    // a phone has the page of Hex open (js/phone.js)
  streaming: null,     // other PCs to play from and the host program here (js/stream.js)
  thirdParty: [],      // launcher groups on this PC (Minecraft and its launchers): [{ id, name, launchers, current, chosen }]
  libVer: 0,           // bumped whenever games change
  settings: {
    view: 'home', segment: 'installed', sort: 'recent', launcher: null, coverSize: 250,
    startFullscreen: false, rescanOnStart: true, reduceMotion: false,
    aiUpscale: false, setupDone: false, language: 'auto', downloadArt: true, artByTitle: true,
    autostart: false, disabledSources: [], uiScale: 100, textSize: 'auto', contrast: 'auto',
    tray: false, startMinimized: false, bigScreen: false, bigScreenOnPad: false, sameScreen: true, vibration: 'soft', uiSounds: false, padConfirm: 'auto', padDeadZone: 15, padMouse: true, padMouseSpeed: 'standard', lightBar: 'keep', theme: 'dark', accent: 'white', wallpaper: null, idleScreen: 0, fullScreenOn: null, screenEdges: 0, idleShots: false, idleFavs: false, noticeOutside: true, notifyUpdates: false, gogGalaxy: false,
    homeRows: [], homePins: [],
  },
  components: {},      // id -> ComponentInfo
  screen: 'home',      // home (Games tab) | store | storepage | page | library
  pageFrom: 'home',    // where Esc on the game page returns to
  pageOver: null,      // the overlay a game page was opened from (search, statistics, ...): { overlay, at }; Back opens it again. `on` and `to`: see screenFromOverlay
  friendsAt: null,     // the page and row of the overlay Friends was opened from
  overlayAt: null,     // what that overlay puts its focus on when it opens again (it reads and clears this)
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
  sort: 'recent',      // library: recent | added | name | time | size
  launcher: null,      // library launcher filter: Source | null
  libFocusId: null,
  libFilter: { genre: null, status: null, collection: null, text: '', timeToBeat: null, played: null, size: null, rating: null, smart: null },
  sel: null,           // library multi-select (js/select.js): null = off, else the Set of chosen game ids
  goNext: null,        // the next game of "Play next", while the message about a finished one names it (js/undo.js)
  goNextHint: null,    // what the hint bar calls that way: the next game, or the one just installed
  undo: null,          // the last change, while it can be undone (js/undo.js)
  collections: [],
  smart: [],           // smart collections (saved filters): [{ id, name, rules }], see rules.js
  hours: {},           // game id -> hours for the main story, as far as they are cached
  hltbOn: false,       // the "time to beat" switch is on
  genres: {},          // game id -> [{ id, name }] from cached Steam appdetails
  goodFor: {},         // game id -> { pad, sofa, online, offline, lang }, a missing one is unknown; read when a filter needs it or there is no network (libdata.js)
  offline: false,      // no network, and known so (offline.js)
  platforms: {},       // game id -> { windows, mac, linux } from cached Steam appdetails (Home on macOS)
  homeRows: false,     // Home shows the list of rows under the hero (Down / the chevron), not the hero
  homeRowsReady: false,// a Home row is on and has games: Home can open the list of rows
  homeMove: null,      // a pinned tile is being moved on Home: { id, pins } (js/homeprefs.js)
  homeJump: null,      // a row id Home should scroll to once (e.g. 'recent' after a new game was found)
  pageInfo: false,     // the game page opens straight on its second screen (Down on Home); Up from its top goes back where it came from
  running: {},         // id -> launching | running
  startedAt: {},       // tile id -> unix seconds: a game Hex started ran (actions.js), so Home sorts it as played before its session is saved, and also when none is (closed at once); or it was called to Home (callHome)
  pressed: null,       // tile id whose Play was pressed and is not answered yet (actions.js)
  gameWindows: {},     // id -> true: a running game with a window Hex can go back to (gamereturn.js)
  stage: null,         // launch screen (parts/stage.js): null | 'cover' (the game is starting) | 'play' (the game is in front) | 'return' (coming back)
  loading: true,
  refreshing: false,
  maximized: false,
  fullscreen: false,
  launchBig: false,    // started with --big-screen: Back on Home offers to leave the mode
  overlay: null,       // null | search | settings | wizard | stats | friends | trophies | gametro | patchnotes | manage | artpick | artedit | saves | copies | folderscan | downloads
  downloads: { active: [], recent: [], speedBps: 0 },   // downloads_view / downloads-changed
  dlRead: 'wait',      // the first downloads_view: wait | ok | lost
  dlStores: [],        // downloads_stores: what each store supports here
  prompts: [],         // questions the stores ask in their own windows: [{ source, id, title, kind }] (js/prompts.js)
  updCheck: { phase: 'none', version: '' },   // the last look for a newer Hex (src/updater.rs, Check)
  card: null,          // the card of parts/prompt.js on screen
  searchFrom: null,    // { overlay, at }: the screen of the menu the search was opened over; Back out of the search returns there
  downloadsFrom: null, // { overlay, at }: what Downloads goes back to
  dlAfter: null,       // 'sleep' | 'shutdown': what the PC does when everything is downloaded (parts/whendone.js)
  artPickId: null,     // the game of the "Картинки игры" screen
  artEditId: null,     // the game of the "Название и картинки" screen
  manageId: null,      // the game of the "Управление игрой" screen
  modsFrom: 'manage',  // the screen Back from "Mods" leads to; null: the one below
  prepare: null,       // prepare-progress (first scan, art pass)
  platform: null,      // platform_capabilities: what this OS can do (features.*); null until loaded = show everything
  env: null,           // get_environment
  family: null,        // family_state: PINs, the child profile, what waits for a PIN (js/family.js)
  scanFailed: false,
  held: false,         // the last command came from a button that is held down, not from a new press
  input: 'mouse',      // last input device: mouse | kbd | pad (hint bar glyphs, on-screen keyboard)
  padSwap: false,      // "yes" is the right button on the pad in use
  padMouse: false,     // the pad works as a mouse in a store's window (js/pads.js)
  padKind: 'xbox',     // controller family of the active pad: ps | xbox | switch | generic (button glyphs)
  accounts: [],
  noVoice: false,      // the screen should be read aloud and the system has no voice for the language (parts/a11y.js)
  accLost: null,       // true: the account list could not be read and there is none to show; null: not asked yet
  notes: { items: [], unread: 0 },   // notification centre (notes_list)
  settingsPage: null,  // settings page to open next (e.g. 'notifications' from the bell)
  friends: { enabled: false, inGame: 0, online: 0 },   // friends panel: the numbers on the top-bar icon (friends_count)
  steamKeySet: false,  // the optional Steam Web API key is stored (get_extras_settings); the key itself never comes back
  friendsCfg: null,    // FriendsConfig from friends_get_config (switches per platform, Xbox sign-in)
  trophyVer: 0,        // bumped when trophy answers change (a session ended, the library scan moved): the page line, details and overview ask again
  steamAcc: null,      // steam_accounts / steam-accounts-changed (accounts Steam remembers on this PC)
  steamVer: 0,         // bumped when the signed-in Steam account changed: owners on game pages are asked again
  steamBusy: false,    // a Steam switch is running
  wizardBack: false,   // the wizard's Back does something now (the hint bar)
  wizardStart: null,   // the wizard step to open first (#wizard/friends)
  addons: [],          // addons_list (js/addons.js)
  addonVer: 0,         // bumped whenever the addon list changes
  addonSections: {},   // addon home sections: 'addon:<id>:<section>' -> { addon, title, items } (items are Game-shaped)
  addonBroken: [],     // addons_broken: folders in the addons folder that Hex cannot use ({ folder, message })
  addonUpdates: { on: true, catalog: false, ready: [], trials: [] },   // addons_updates (js/addonupdates.js)
  addonDev: false,     // developer mode for addons (js/addondev.js)
  hexItch: [],         // ids of the itch.io games Hex installed itself (it can uninstall them)
  launcherSetup: null, // launcher_setup_view: the setup of a missing launcher on its way (js/getlauncher.js)
  launcherOffers: {},  // source -> launcher_setup_info, for the stores whose launcher is missing
  addonDownloads: [],  // downloads of addon stores, shaped like DownloadItem (js/addonstores.js)
  addonGames: [],      // games provided by addon library sources (Game-shaped, `addon` set)
  baseGames: [],       // the library as the backend sent it (built-in integrations)
  providers: [],       // addons_providers: who answers for Steam / EA / ... (built-in code or an addon)
  overridden: [],      // integrations whose library an addon answers right now: their built-in games are left out of `games`
  providerGames: [],   // games the overriding addons returned (Game-shaped, `addon.kind === 'provider'`)
  mediaOpen: null,     // how the gallery is about to be opened: { game, path, from }
  artOverrides: {},    // game id -> { cover, square, hero, logo } from an addon that overrides only the art of an integration
};

/** A game's page opened from an overlay: Back returns there, to the thing `at` names. */
export function pageFromOverlay(id, at = id) {
  set({ pageOver: { overlay: state.overlay, at }, overlay: null, pageId: id, pageFrom: state.screen === 'page' ? state.pageFrom : state.screen, screen: 'page' });
}
/** A tab opened from an overlay (a notification): Back on that tab returns there, whatever was opened on it in between. Another tab forgets it. */
export function screenFromOverlay(patch, at) {
  set({ ...patch, pageOver: { overlay: state.overlay, at, on: patch.screen, to: state.screen }, overlay: null });
}
/** Back on a tab: true when it went to the overlay the tab was opened from. */
export function backToOverlay() {
  const o = state.pageOver;
  if (!o || o.on !== state.screen) return false;
  set({ screen: o.to, pageOver: null, overlay: o.overlay, overlayAt: o.at });
  return true;
}
export function leavePage(to = state.pageFrom || 'home') {
  const o = state.pageOver;
  if (o && o.on === to) { set({ screen: to }); return; }
  set({ screen: to, pageOver: null, ...(o ? { overlay: o.overlay, overlayAt: o.at } : {}) });
}
/** A page of Settings opened from outside the menu (the bell, a panel, an empty screen): Back returns to where the user was, not to the menu. */
export const settingsFrom = (page, key = null, at = null) => set({ overlayAt: { page, key, out: { overlay: state.overlay, at } }, overlay: 'settings' });
/** Back out of an overlay to the one before it. A screen that takes nothing of `at` leaves it for nobody else. */
export function returnTo({ overlay, at }, more = {}) {
  set({ ...more, overlay, overlayAt: at });
  if (at && at.keep) setTimeout(() => { if (state.overlayAt === at) state.overlayAt = null; }, 0);
}
let place = () => null;
export const knowsPlace = (fn) => { place = fn; };
/** What `returnTo` needs to come back to the open overlay; null: none is open, or it cannot be left like that (js/input.js). */
export const placeNow = () => place();
/** For an overlay that opens: where its focus goes, once. */
export function takeOverlayAt() { const at = state.overlayAt; state.overlayAt = null; return at; }
/** The overlay comes back from the menu that Start opened over it: what it was left with (`here` of its view and the row in focus), or null. */
export const backFromMenu = () => (state.overlayAt && state.overlayAt.keep ? state.overlayAt : null);

const subs = new Set();
const dirty = new Set();
let queued = false;

export function subscribe(fn) { subs.add(fn); return () => subs.delete(fn); }

/** Mounts a view after its screen has already opened: what it subscribed is told about `key` as if it had been there. */
export function mountLate(mount, key) {
  const before = new Set(subs);
  const view = mount();
  if (key) for (const fn of [...subs]) if (!before.has(fn)) { try { fn(new Set([key])); } catch (e) { console.error(e); } }
  return view;
}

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
  const own = base.filter((g) => !over.includes(g.source)).map((g) => (art[g.id] ? { ...g, ...art[g.id], ...ownArt(g) } : g));
  return [...own, ...state.providerGames, ...state.addonGames];
}
/** Pictures the user chose win over an addon's. */
const ownArt = (g) => Object.fromEntries((g.edited || []).filter((f) => f !== 'title').flatMap((f) => (f === 'cover' ? ['cover', 'square'] : f === 'hero' ? ['hero', 'heroes'] : [f]).map((k) => [k, g[k]])));

export function setLibrary(payload) {
  const collections = payload.collections || [];
  const f = state.libFilter;
  const smart = payload.smart || [];
  if (f.smart && !smart.some((s) => s.id === f.smart)) set({ libFilter: { ...f, smart: null } });
  const games = composeGames(payload.games);
  set({ ...followTiles(state, games), baseGames: payload.games, games, launchers: payload.launchers, collections, smart, libVer: state.libVer + 1, loading: false,
    ...(f.collection && !collections.includes(f.collection) ? { libFilter: { ...state.libFilter, collection: null } } : {}) });
}

// `games` is always replaced, never changed in place, so its identity tells whether the index is current
let indexed = null, byId = new Map();
/** A tile by its id or by the id of any of its copies. */
/** Its drive is not connected: neither to be started nor installed nor removed now. An emulated game is reported as not installed then. */
export const isAway = (g) => !!g.away || (!!g.system && !g.installed);
export const isReady = (g) => !!g.installed && !g.away;

/** May a title go to the search of Steam, Microsoft and PlayStation for a picture ("Covers from the internet")? */
export const artByTitle = () => !state.settings || (state.settings.downloadArt !== false && state.settings.artByTitle !== false);

export const gameById = (id) => {
  if (indexed !== state.games) { indexed = state.games; byId = new Map(); for (const g of indexed) if (!byId.has(g.id)) byId.set(g.id, g); }
  return byId.get(id) || tileOfCopy(indexed, id);
};

// ---- selectors

// one collator for all comparisons: localeCompare with options sets one up per call (5000 titles: 330 ms instead of 8)
// The order of the interface language: pinyin in Chinese, and its own letters before the Latin ones where the language does that.
let byTitle = null, titlesOf = null;
/** Two titles in the order by name. */
export const cmpTitles = (a, b) => {
  const l = uiLang();   // asked for each of 20,000 comparisons: nothing dearer than this
  if (titlesOf !== l) { titlesOf = l; byTitle = new Intl.Collator(titlesLang(), { sensitivity: 'base', numeric: true }); }
  return byTitle.compare(a, b);
};
export const titlesLang = () => (uiLang() === 'en' ? 'ru' : locale());   // English: Cyrillic titles stay in front, as they always were
const cmpName = (a, b) => cmpTitles(sortTitle(a.title), sortTitle(b.title)) || cmpTitles(a.title, b.title);
export const cmpRecent = (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0) || cmpName(a, b);
export const SORTS = {
  recent: cmpRecent,
  added: (a, b) => (b.addedAt || 0) - (a.addedAt || 0) || cmpRecent(a, b),   // no date: was there before Hex, or came with a new launcher
  name: cmpName,
  time: (a, b) => b.playtimeSecs - a.playtimeSecs || cmpName(a, b),
  size: (a, b) => (b.sizeBytes || 0) - (a.sizeBytes || 0) || cmpName(a, b),
};

export const shown = (g) => launcherOn(g.source) && !g.hidden;   // hidden games are in the tab "Hidden" of the library and nowhere else

/** Launchers that have games (the library "Source" chip), in launcher-bar order. */
export function tabLaunchers() {
  return state.launchers.filter((l) => l.gameCount > 0 && launcherOn(l.source));
}

/** False when this system has no such part (platform_capabilities); everything is shown until that is known, but Hex's own overlay: it is switched off
 *  in the program, so nobody may see it before (or without) an answer. */
export const feature = (k) => (k === 'ingame' ? !!state.platform && state.platform.features.ingame === true : !state.platform || state.platform.features[k] !== false);
/** A child's profile is open: no store, friends, add-ons or anything that manages the computer. The backend refuses those too. */
export const isChild = () => !!state.family && state.family.child;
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

/** The user wants a tray icon and this desktop shows one. */
export const inTray = () => !!state.settings.tray && feature('tray');

/** Home is one tile row. Under it the user may turn on rows of their own: `col:<name>` for a collection, `addon:<id>:<section>` for an add-on (js/addons.js registers them), and what other
 *  features register. All are off by default; the built-in lists of 0.4.0 (`continue`, `favorites`, ...) are gone, their saved entries are ignored. */
const extraRows = [];
/** Adds rows to Home and to "Arrange Home". `list()` answers [{ id, label, games: () => Game[], hint?, on? }] and is asked each time, so rows may come and go. */
export function registerHomeRows(list) { extraRows.push(list); }
const extraDefs = () => extraRows.flatMap((f) => { try { return f() || []; } catch (e) { console.error(e); return []; } });
export const extraRow = (id) => extraDefs().find((r) => r.id === id) || null;
export const isColRow = (id) => id.startsWith('col:');
/** A row of an addon: a home section (`addon:<id>:<section>`) or the deals of a store source (`addon:<id>:store:<source>`). */
export const isAddonRow = (id) => id.startsWith('addon:');

export const smartById = (id) => state.smart.find((s) => s.id === id) || null;
export const ruleCtx = () => ({ genres: state.genres, goodFor: state.goodFor, hours: state.hours, mac: macRun, now: Date.now() / 1000 });
/** Games of a smart collection (hidden ones never). */
export function smartGames(id, list = liveAll()) { const s = smartById(id); return s ? list.filter(matcher(s.rules, ruleCtx())) : []; }
/** The same as a Home row. */
export const smartRowGames = (id) => smartGames(id, liveGames()).sort(cmpRecent).slice(0, 60);
/** Games of an ordinary collection. */
export const collectionGames = (name, list = liveAll()) => list.filter((g) => (g.collections || []).includes(name));

export function homeRowGames(id) {
  const extra = extraRow(id);
  if (extra) return extra.games();
  if (isColRow(id)) return collectionGames(id.slice(4), liveGames()).sort(cmpRecent).slice(0, 60);
  return [];
}

/** Every row the user can switch on / off, in their order: [{ id, on }]. Saved choices first (rows that can not be shown, like a deleted collection, are left
 *  out here and stay in the settings, see homeprefs.js);
 *  rows the user has not seen yet (a new collection) slot in after the row that precedes them by default, with their default switch. */
export function homeRowConfig() {
  const extra = extraDefs(), extraOn = new Map(extra.map((r) => [r.id, !!r.on]));
  const dflt = [...new Set([...state.collections.map((c) => 'col:' + c), ...extra.map((r) => r.id)])];
  const known = new Set(dflt);
  const saved = Array.isArray(state.settings.homeRows) ? state.settings.homeRows : [];
  const out = [], seen = new Set();
  for (const r of saved) if (r && known.has(r.id) && !seen.has(r.id)) { seen.add(r.id); out.push({ id: r.id, on: !!r.on }); }
  dflt.forEach((id, k) => {
    if (seen.has(id)) return;
    seen.add(id);
    const at = out.reduce((a, r, i) => (dflt.indexOf(r.id) < k ? i + 1 : a), 0);
    out.splice(at, 0, { id, on: extraOn.get(id) ?? false });
  });
  return out;
}

/** The rows that are on and have something to show. */
export function homeRows() {
  return homeRowConfig().filter((r) => r.on).map((r) => ({ id: r.id, games: homeRowGames(r.id) })).filter((r) => r.games.length);
}

const HOME_GAMES = 11;   // with the Library as the 12th tile the row just fits a 16:9 screen: the Library is seen when Home opens (js/views/row.js has the sizes)
const FRESH_DAYS = 14;
/** The user's pinned games that can be shown, in their order (also ones that are not installed). `move` is the unsaved order while a tile is being moved. */
export function pinnedGames(move = state.homeMove) {
  const ids = move ? move.pins : state.settings.homePins;
  if (!Array.isArray(ids) || !ids.length) return [];
  const live = new Set(liveAll());
  // a pin may name a copy that is no longer its tile's own, and two pinned games may have been joined
  return [...new Set(ids.map(gameById))].filter((g) => live.has(g));
}

/** When the game came to this PC: it was found new, or installed. */
export const cameAt = (g) => Math.max(g.addedAt || 0, g.installedAt || 0);
/** Home top row: pinned games, then the installed ones (all games when nothing is installed). The last played comes first, right after it games that
 *  arrived or were installed in the last two weeks, then by last played. Never played ones go by the launcher's playtime, then by name. */
export function homeGames() {
  const pins = pinnedGames(), pinned = new Set(pins);
  const list = liveGames(), inst = list.filter((g) => g.installed), usual = new Set(inst.length ? inst : list);
  const since = Date.now() / 1000 - FRESH_DAYS * 86400;
  const called = (g) => state.startedAt[g.id] || 0;   // it moves to the front when it starts, behind its launch screen, and not when the user is back
  const played = (g) => Math.max(g.lastPlayed || 0, called(g));
  const at = (g) => Math.max(played(g), cameAt(g) > since ? cameAt(g) : 0);
  const rest = liveAll().filter((g) => !pinned.has(g) && (usual.has(g) || called(g))).sort((a, b) => at(b) - at(a) || b.playtimeSecs - a.playtimeSecs || cmpName(a, b));
  const last = rest.reduce((m, g, i) => (played(g) > (m < 0 ? 0 : played(rest[m])) ? i : m), -1);
  if (last > 0) rest.unshift(...rest.splice(last, 1));
  // pinned games may fill the row alone; the game started last still has its place behind them
  return [...pins, ...rest.slice(0, Math.max(HOME_GAMES - pins.length, rest.length && called(rest[0]) ? 1 : 0))];
}
/** A game that is started, runs or was asked for from elsewhere gets a tile on Home when it has none: the first place behind the pinned ones,
 *  until Hex is closed. Answers what to change in the state, null when there is nothing to do. */
export function callHome(id) {
  const g = gameById(id);
  if (!g || !shown(g) || homeGames().includes(g)) return null;
  return { startedAt: { ...state.startedAt, [g.id]: Math.floor(Date.now() / 1000) } };
}
/** All games of the library (hidden ones never). */
export const libraryCount = () => liveAll().length;
/** What the library has besides the `tiles` games of Home. */
export const homeLeft = (tiles = homeGames().length) => libraryCount() - tiles;

/** Games played most recently (independent of the chosen Home section); falls back to the default Home list when nothing was played. */
export function recentlyPlayed(n = 8) {
  const played = liveGames().filter((g) => g.lastPlayed).sort(cmpRecent);
  return (played.length ? played : homeGames()).slice(0, n);
}

export const STATUSES = ['playing', 'done', 'planned', 'dropped'];
export const filtersActive = (f = state.libFilter) => !!f.smart || Object.keys(rulesOf(f)).length > 0;
export const NO_FILTER = () => ({ genre: null, goodFor: null, mac: null, system: null, status: null, collection: null, text: '', timeToBeat: null, played: null, size: null, rating: null, installed: null, smart: null });
/** The library list depends on genres or hours, which load after the games. */
export const filterNeedsData = (f = state.libFilter) => needsData(f) || needsData((smartById(f.smart) || {}).rules);

/** Library list for the current segment / launcher / filters / sort. */
export function libraryGames(f = state.libFilter, launcher = state.launcher) {
  const { segment, sort } = state;
  const fits = matcher(rulesOf(segment === 'installed' ? { ...f, installed: null } : f), ruleCtx());   // "not installed" stays set for the other tabs
  const saved = f.smart ? matcher((smartById(f.smart) || {}).rules, ruleCtx()) : null;
  return state.games
    .filter((g) => {
      const own = launcher ? copyIn(g, launcher) : g;
      if (!launcherOn(g.source) || !own) return false;
      if (!!g.hidden !== (segment === 'hidden')) return false;
      if ((segment === 'installed' && !own.installed) || (segment === 'favorites' && !g.favorite)) return false;
      if (saved && (g.hidden || !saved(g))) return false;
      return fits(g);
    })
    .sort(SORTS[sort] || cmpRecent);
}

/** Games hidden by the user (the "Скрытые" segment appears only when there are some). */
export const hiddenCount = () => state.games.filter((g) => g.hidden && launcherOn(g.source)).length;

/** Distinct genres known for the games of the library, by name: [{ id, name }]. */
export function knownGenres() {
  const m = new Map();
  for (const l of Object.values(state.genres)) for (const x of l) if (!m.has(x.id)) m.set(x.id, x.name);
  return [...m].map(([id, name]) => ({ id, name })).sort((a, b) => a.name.localeCompare(b.name, locale()));
}

/** Consoles of the emulated games in the library, by name. */
export const knownSystems = () => [...new Set(state.games.filter((g) => g.system && launcherOn(g.source)).map((g) => g.system))].sort((a, b) => a.localeCompare(b));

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
