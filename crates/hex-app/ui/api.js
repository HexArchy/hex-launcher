// The one entry point to the backend: Tauri when window.__TAURI__ exists, otherwise mock.js.
// Shapes follow docs/ARCHITECTURE.md. Nothing else may call invoke().
import { limitOf, within } from './js/patience.js';
import { zoneArgs } from './js/zones.js';
import { state } from './js/state.js';

export const isTauri = typeof window !== 'undefined' && !!window.__TAURI__;

/** A controller was used last: a choice of a file or a folder is Hex's own list, the system's dialog cannot be worked with one. */
const byPad = () => state.input === 'pad';

let backend;
async function getBackend() {
  if (backend) return backend;
  if (isTauri) {
    backend = {
      invoke: (cmd, args) => window.__TAURI__.core.invoke(cmd, args),
      listen: (ev, fn) => window.__TAURI__.event.listen(ev, fn),
    };
  } else {
    const m = await import('./mock.js');
    backend = { invoke: m.mockInvoke, listen: m.mockListen };
  }
  return backend;
}

// Store titles come with trademark marks ("REMNANT II®"); they are dropped once, here, for every store answer.
const MARKS = /[™®©]/g;
const stripMarks = (v) => {
  if (Array.isArray(v)) { for (const x of v) stripMarks(x); return v; }
  if (v && typeof v === 'object') {
    for (const k of Object.keys(v)) {
      if (k === 'title' && typeof v[k] === 'string') v[k] = v[k].replace(MARKS, '').replace(/\s{2,}/g, ' ').trim();
      else if (v[k] && typeof v[k] === 'object') stripMarks(v[k]);
    }
  }
  return v;
};
// design-time flags: #...&fmock, &tmock and &smock answer friends, trophies and Steam accounts from the mock inside the real app (a clean data folder has none; a Steam switch is never run for real that way)
const FMOCK = typeof location !== 'undefined' && /[&#]fmock(?=&|$)/.test(location.hash);
const TMOCK = typeof location !== 'undefined' && /[&#]tmock(?=&|$)/.test(location.hash);
const SMOCK_RE = /[&#]smock(?=&|$)/;   // read live: a design-time route sets the hash after the page loaded
const smock = () => typeof location !== 'undefined' && SMOCK_RE.test(location.hash);
// design-time / e2e: #...&mock=shop.accounts.friends (or &mock=all) answers those command groups from the mock, the library and settings stay real.
const MOCK_GROUPS = {
  shop: (c) => c.startsWith('shop_'), accounts: (c) => c === 'get_accounts', steam: (c) => c.startsWith('steam_'),
  friends: (c) => c.startsWith('friends_') || c.startsWith('social_'), trophies: (c) => c === 'get_trophies' || c === 'trophies_overview' || c === 'get_trophy_pins' || c === 'set_trophy_pins' || c === 'show_trophy',
  media: (c) => c.startsWith('media_'), mcp: (c) => c.startsWith('mcp_'), phone: (c) => c.startsWith('phone_'), addons: (c) => c.startsWith('addons_'), thirdparty: (c) => c.startsWith('third_party_'),
};
const mockGroups = () => {
  if (typeof location === 'undefined') return [];
  const m = /[&#]mock=([a-z.]+)/.exec(location.hash);
  if (!m) return [];
  return m[1] === 'all' ? Object.keys(MOCK_GROUPS) : m[1].split('.').filter((g) => MOCK_GROUPS[g]);
};
// design-time: #...&wait=1 waits one second for a read instead of the usual time (with &hang= of mock.js)
const waitFor = (cmd) => { const ms = limitOf(cmd), m = ms && typeof location !== 'undefined' && /[&#]wait=(\d+)/.exec(location.hash); return m ? m[1] * 1000 : ms; };
const call = (cmd, args) => within(ask(cmd, args), waitFor(cmd), cmd);
const ask = async (cmd, args) => {
  if (isTauri && mockGroups().some((g) => MOCK_GROUPS[g](cmd))) return (await import('./mock.js')).mockInvoke(cmd, args);
  if (isTauri && smock() && cmd.startsWith('steam_')) return (await import('./mock.js')).mockInvoke(cmd, args);
  if (isTauri && TMOCK && ['get_trophies', 'trophies_overview', 'get_trophy_pins', 'set_trophy_pins', 'show_trophy'].includes(cmd)) return (await import('./mock.js')).mockInvoke(cmd, args);
  if (isTauri && FMOCK && (cmd.startsWith('friends_') || cmd.startsWith('social_'))) return (await import('./mock.js')).mockInvoke(cmd, args);
  const early = isTauri && !args && window.__early && window.__early[cmd];   // asked by js/head.js; its answer counts once
  if (early) delete window.__early[cmd];
  const r = await (early || (await getBackend()).invoke(cmd, args));
  return cmd.startsWith('shop_') ? stripMarks(r) : r;
};

// The backend calls the switched-off launchers `disabledLaunchers`, the UI `disabledSources`. Send only one key (serde rejects both).
const fromBackend = (s) => { if (!s) return s; const { disabledLaunchers, ...rest } = s; return { ...rest, disabledSources: disabledLaunchers || rest.disabledSources || [] }; };
const toBackend = (s) => { const { disabledSources, disabledLaunchers, ...rest } = s; const d = disabledSources ?? disabledLaunchers; return d === undefined ? rest : { ...rest, disabledLaunchers: d }; };

export const api = {
  getLibrary: () => call('get_library'),
  refresh: () => call('refresh'),
  play: (id) => call('play', { id }),
  /** The last run of this game is only waited out: end it now. False when nothing was ended. `waiting`: its game never came and nobody waits for it any more. */
  gameEndNow: (id, waiting = false) => call('game_end_now', { id, waiting }),
  /** Nobody waits for this start any more: its launcher is not asked for the game again. */
  launchGiveUp: (id) => call('launch_give_up', { id }),
  /** "Start without Galaxy" (after the `stage` event `late`). */
  playDirect: (id) => call('play_direct', { id }),
  /** What may keep an Xbox game from starting: 'gone', 'services' (Gaming Services are missing) or null. */
  xboxTrouble: (id) => call('xbox_trouble', { id }),
  openGamingServices: () => call('open_gaming_services'),
  // launch screen (src/stage.rs)
  stageBegin: (id, away) => call('stage_begin', { id, away: !!away }),
  stageHandoff: () => call('stage_handoff'),
  stageEnd: () => call('stage_end'),
  stageShow: () => call('stage_show'),

  // questions of the stores in their own windows (src/prompts), licences of itch.io games (src/itch.rs)
  promptsView: () => call('prompts_view'),
  // the program's own update (src/updater.rs): updateView() -> { state, outcome }, updateAnswer('taken'|'yes'|'no'|'place'|'seen'|'again', place?) -> bool
  updateView: () => call('update_view'),
  updateAnswer: (answer, place = null) => call('update_answer', { answer, place }),
  promptShow: (source) => call('prompt_show', { source }),
  promptDismiss: (source) => call('prompt_dismiss', { source }),
  itchLicence: (id) => call('itch_licence', { id }),
  itchLicenceAnswer: (id, accept) => call('itch_licence_answer', { id, accept }),
  install: (id) => call('install', { id }),
  // downloads (src/downloads.rs)
  downloadsView: () => call('downloads_view'),
  downloadsStores: () => call('downloads_stores'),
  downloadsPlan: (id, action, size = null, variant = null) => call('downloads_plan', { id, action, size, variant }),
  downloadsRequest: (id, action, target, size = null, variant = null) => call('downloads_request', { id, action, target, size, variant }),
  downloadsUpdateAll: (ids) => call('downloads_update_all', { ids }),
  itchGames: () => call('itch_games'),
  downloadsClear: () => call('downloads_clear'),
  openLauncher: (source) => call('open_launcher', { source }),
  emulatorsInfo: () => call('emulators_info'),
  thirdPartyGroups: () => call('third_party_groups'),
  thirdPartyOpen: (group, launcher) => call('third_party_open', { group, launcher }),
  thirdPartyPlay: (group, launcher) => call('third_party_play', { group, launcher }),
  openFolder: (id) => call('open_folder', { id }),
  setFavorite: (id, favorite) => call('set_favorite', { id, favorite }),
  setHidden: (id, hidden) => call('set_hidden', { id, hidden }),
  setRating: (id, rating) => call('set_rating', { id, rating: rating || null }),
  gameNote: (id) => call('game_note', { id }),
  setGameNote: (id, note) => call('set_game_note', { id, note }),
  setPlayNext: (id, on, before) => call('set_play_next', { id, on, before: before || null }),
  setStatus: (id, status) => call('set_status', { id, status: status || null }),
  createCollection: (name) => call('create_collection', { name }),
  deleteCollection: (name) => call('delete_collection', { name }),
  gameCopies: (id) => call('game_copies', { id }),
  setPreferredCopy: (id, on) => call('set_preferred_copy', { id, on: !!on }),
  separateCopy: (id) => call('separate_copy', { id }),
  joinGames: (id, other) => call('join_games', { id, other }),
  setInCollection: (id, name, on) => call('set_in_collection', { id, name, on }),
  saveSmartCollection: (id, name, rules) => call('save_smart_collection', { id: id || null, name, rules }),
  deleteSmartCollection: (id) => call('delete_smart_collection', { id }),
  updateGames: (ids, change) => call('update_games', { ids, change }),
  undoUpdateGames: (token) => call('undo_update_games', { token }),
  libraryHltb: (warm) => call('library_hltb', { warm: !!warm }),
  libraryGenres: (lang) => call('library_genres', { lang }),
  libraryGoodFor: (lang) => call('library_good_for', { lang }),
  networkGone: () => call('network_gone'),
  libraryPlatforms: (lang) => call('library_platforms', { lang }),
  warmGenres: (lang) => call('warm_genres', { lang }),
  getSettings: async () => fromBackend(await call('get_settings')),
  setSettings: async (settings) => fromBackend(await call('set_settings', { settings: toBackend(settings) })),
  windowMinimize: () => call('window_minimize'),
  windowToggleMaximize: () => call('window_toggle_maximize'),
  windowClose: () => call('window_close'),
  windowIsMaximized: () => call('window_is_maximized'),
  fullScreenDisplays: () => call('full_screen_displays'),
  windowSetFullscreen: (fullscreen) => call('window_set_fullscreen', { fullscreen }),
  getComponents: () => call('get_components'),
  installComponent: (id) => call('install_component', { id }),
  removeComponent: (id) => call('remove_component', { id }),
  cancelComponent: (id) => call('cancel_component', { id }),
  getEnvironment: () => call('get_environment'),
  getDataNotices: () => call('get_data_notices').catch(() => []),
  detectLaunchers: () => call('detect_launchers'),
  detectionReport: () => call('detection_report'),
  startPreparation: () => call('start_preparation'),
  detectPlaynite: () => call('detect_playnite'),
  importPlaynite: () => call('import_playnite'),
  getAccounts: () => call('get_accounts'),
  signIn: (source) => call('sign_in', { source }),
  cancelSignIn: () => call('cancel_sign_in'),
  signOut: (source) => call('sign_out', { source }),
  syncAccount: (source) => call('sync_account', { source }),
  openStoreDownload: (source) => call('open_store_download', { source }),
  launcherSetupInfo: (source) => call('launcher_setup_info', { source }),
  launcherSetupView: () => call('launcher_setup_view'),
  launcherSetupStart: (source) => call('launcher_setup_start', { source }),
  launcherSetupOpen: () => call('launcher_setup_open'),
  launcherSetupCancel: () => call('launcher_setup_cancel'),
  getGameDetails: (id, lang) => call('get_game_details', { id, lang }),
  getGameReviews: (id, lang) => call('get_game_reviews', { id, lang }),
  getGameNews: (id, lang) => call('get_game_news', { id, lang }),
  getGamePost: (id, post, lang) => call('get_game_post', { id, post, lang }),
  helpPlaces: (id, lang) => call('help_places', { id, lang }),
  helpOpen: (id, kind, achievement, to, lang) => call('help_open', { id, kind, achievement, to, lang }),
  updatedSincePlayed: (id) => call('game_updated_since', { id }),
  getStoreSize: (id, lang) => call('get_store_size', { id, lang }),
  openExternal: (url) => call('open_external', { url }),
  quitGame: (id, force) => call('quit_game', { id, force: !!force }),
  gameWindow: (id) => call('game_window', { id }),
  gameReturn: (id) => call('game_return', { id }),
  gameProcessCount: (id) => call('game_process_count', { id }),
  // store: answers come from the cache, or empty, when the network is down
  shopHome: () => call('shop_home'),
  shopSearch: (term) => call('shop_search', { term }),
  shopTitleArt: (title) => call('shop_title_art', { title }),
  shopArtSearch: (term) => call('shop_art_search', { term }),
  /** `cached`: only what is on disk, at once; without it the shops are asked. Both name the shops still to come in `pending`. */
  shopPage: (key, title, lang, cached = false) => call('shop_page', { key, title, lang, cached }),
  shopCatalog: (query) => call('shop_catalog', { query }),
  shopCatalogMeta: (lang) => call('shop_catalog_meta', { lang }),
  shopFront: (lang) => call('shop_front', { lang }),
  shopRelated: (key, lang) => call('shop_related', { key, lang }),
  shopRates: () => call('shop_rates'),
  shopIgnore: (key, on) => call('shop_ignore', { key, on }),
  shopWishlistAdd: (key, title) => call('shop_wishlist_add', { key, title }),
  shopWishlistRemove: (key) => call('shop_wishlist_remove', { key }),
  shopWishlistImportSteam: () => call('shop_wishlist_import_steam'),
  shopGetSettings: () => call('shop_get_settings'),
  shopSetSettings: (settings) => call('shop_set_settings', { settings }),
  redeemOpen: (source) => call('redeem_open', { source }),
  shopOpenExternal: (url) => call('shop_open_external', { url }),
  shopMarkSeen: () => call('shop_mark_seen'),
  shopWishlistTarget: (key, minor) => call('shop_wishlist_target', { key, minor }),
  shopRecent: () => call('shop_recent'),
  shopWishlistImportProfile: (input) => call('shop_wishlist_import_profile', { input }),
  shopCatalogExtra: (source) => call('shop_catalog_extra', { source }),
  shopSales: () => call('shop_sales'),
  shopRefresh: (force) => call('shop_refresh', { force: !!force }),
  shopHardware: (key, lang) => call('shop_hardware', { key, lang }),
  shopWontRun: (lang) => call('shop_wont_run', { lang }),
  cacheInfo: () => call('cache_info'),
  clearCache: (kind) => call('clear_cache', { kind }),
  exportDiagnostics: (text = null) => call('export_diagnostics', { text }),
  bugReportPreview: () => call('bug_report_preview'),
  sendBugReport: (text, withDiagnostics = true) => call('send_bug_report', { text, withDiagnostics }),
  backupCreate: () => call('backup_create'),
  backupList: () => call('backup_list'),
  backupOpenFolder: () => call('backup_open_folder'),
  backupPreview: (name, pin) => call('backup_preview', { name, pin }),
  syncStatus: () => call('sync_status'),
  syncChoose: (path, title) => call('sync_choose', { path, title, own: byPad() }),
  syncEnable: (on) => call('sync_enable', { on }),
  syncNow: () => call('sync_now'),
  syncBackups: (on) => call('sync_backups', { on }),
  // a Mac may type an accented letter as two characters: the same password has to be the same on all PCs
  syncProtect: (password) => call('sync_protect', { password: password.normalize('NFKC') }),
  syncUnlock: (password) => call('sync_unlock', { password: password.normalize('NFKC') }),
  syncUnprotect: () => call('sync_unprotect'),
  signinShareStatus: () => call('signin_share_status'),
  signinShareEnable: (on) => call('signin_share_enable', { on }),
  signinShareFolder: (path, title) => call('signin_share_folder', { path, title, own: byPad() }),
  signinShareFind: () => call('signin_share_find'),
  signinShareAsk: () => call('signin_share_ask'),
  signinShareCancel: () => call('signin_share_cancel'),
  signinShareGive: (id, code) => call('signin_share_give', { id, code }),
  signinShareIgnore: (id) => call('signin_share_ignore', { id }),
  signinShareUnlink: (id) => call('signin_share_unlink', { id }),
  signinShareSkip: (store) => call('signin_share_skip', { store }),
  backupRestore: (name, parts, replace, pin) => call('backup_restore', { name, parts, replace, pin }),
  listWallpapers: () => call('list_wallpapers'),
  openWallpapersFolder: () => call('open_wallpapers_folder'),
  notesList: () => call('notes_list'),
  notesRead: (id) => call('notes_read', { id: id == null ? null : id }),
  notesClear: () => call('notes_clear'),
  profilesList: () => call('profiles_list'),
  profileCreate: (name) => call('profile_create', { name }),
  profileRename: (id, name, pin) => call('profile_rename', { id, name, pin: pin || null }),
  profileDelete: (id, pin) => call('profile_delete', { id, pin: pin || null }),
  profileSwitch: (id, pin) => call('profile_switch', { id, pin: pin || null }),
  // PINs and child profiles (src/family/mod.rs); each answers with the new state
  familyState: () => call('family_state'),
  familyUnlock: (pin) => call('family_unlock', { pin }),
  familyLock: () => call('family_lock'),
  familyHidden: (open, pin) => call('family_hidden', { open, pin: pin || null }),
  familyPinSet: (profile, pin, next) => call('family_pin_set', { profile, pin: pin || null, next: next || null }),
  familyPinAsks: (enter, hidden, pin) => call('family_pin_asks', { enter, hidden, pin: pin || null }),
  familyParent: (pin) => call('family_parent', { pin }),
  familyParentEnd: () => call('family_parent_end'),
  familyChildNew: (name) => call('family_child_new', { name }),
  // rules: { games, minutes, until, freeMinutes, freeUntil (null: as on other days, 0: no limit), freeDays (bit 0 is Monday) }
  familyChildSet: (profile, rules) => call('family_child_set', { profile, rules }),
  familyWeek: (profile) => call('family_week', { profile, tzOffsetMin: -new Date().getTimezoneOffset() }),
  familyChildEnd: (profile) => call('family_child_end', { profile }),
  // { board, steps, ages: { id: { age, by } or null (no rating); not there: not known yet } }; fetch: Steam is asked about the first id
  familyAges: (ids, lang, fetch) => call('family_ages', { ids, lang, fetch }),
  familyMore: (minutes, profile, pin) => call('family_more', { minutes, profile: profile || null, pin: pin || null }),
  displayInfo: (id) => call('display_info', { id }),
  // a child's question (src/family/ask.rs); true: it waits on a parent's phone and `family-answer` { a } tells the end
  familyAsk: (game, lang) => call('family_ask', { game: game || null, lang }),
  familyAskEnd: () => call('family_ask_end'),
  familyAllow: (game, pin) => call('family_allow', { game, pin }),
  displaySetPref: (id, pref) => call('display_set_pref', { id, pref: pref || null }),
  displayTry: (screen, mode) => call('display_try', { screen, mode }),
  displayTryEnd: (keep) => call('display_try_end', { keep }),
  quitApp: () => call('quit_app'),
  couchStatus: () => call('couch_status'),
  couchVolume: ({ volume = null, muted = null }) => call('couch_volume', { volume, muted }),
  couchOutput: (id) => call('couch_output', { id }),
  /** Sleep or shut down when the downloads are done; null forgets it. */
  couchTimer: (minutes) => call('couch_timer', { minutes }),
  couchLater: (action) => call('couch_later', { action }),
  /** A shortcut to a game on the desktop; answers its name. */
  shortcutMake: (id) => call('shortcut_make', { id }),
  couchPower: (action, withGame) => call('couch_power', { action, withGame }),
  // what this OS can do: { os, capabilities: [{ capability, support }], features: { display, haptics, notifications, tray, streaming, mcp, playnite, webviewRepair, windowsGames, accounts, steamSwitch } }
  platformCapabilities: () => call('platform_capabilities'),
  // is a screen reader running, and a voice for systems whose web view has none ('' = stop, or: is there one?)
  screenReader: () => call('screen_reader'),
  speakAloud: (text, lang) => call('speak_aloud', { text, lang }),
  getLaunchMode: () => call('get_launch_mode'),
  enterBigScreen: () => call('enter_big_screen_cmd'),
  // gamepad haptics (name = focus edge select back open launch error trophy preview); false = the page may use the Gamepad API itself
  haptic: (name) => call('haptic', { name }),
  hapticStatus: () => call('haptic_status'),
  // the pad as a mouse in a store's window: { usable, allowed, ready }; pad_is_ours: does a press belong to Hex although another window has the focus?
  padMouseView: () => call('pad_mouse_view'),
  padMouseAsk: () => call('pad_mouse_ask'),
  padIsOurs: () => call('pad_is_ours'),
  padTouched: () => call('pad_touched'),   // the minutes until the screen goes off start again
  macPads: () => call('mac_pads'),
  vibepolloStatus: () => call('vibepollo_status'),
  vibepolloAdd: () => call('vibepollo_add'),
  vibepolloRemove: () => call('vibepollo_remove'),
  // playing from another PC (src/stream): the PCs, starting there, waking one; and single games on the list of the host program here
  streamView: () => call('stream_view'),
  streamStart: (pc, how, id) => call('stream_start', { pc, how, id: id || null }),
  cloudStart: (id) => call('cloud_start', { id }),
  bluetoothOpen: () => call('bluetooth_open'),
  autostartOpen: () => call('autostart_open'),
  streamOpen: () => call('stream_open'),
  streamSite: () => call('stream_site'),
  streamSetMac: (pc, mac) => call('stream_set_mac', { pc, mac }),
  streamReach: (pc) => call('stream_reach', { pc }),
  streamWake: (pc) => call('stream_wake', { pc }),
  streamWakeStop: () => call('stream_wake_stop'),
  streamTell: (on) => call('stream_tell', { on: !!on }),
  streamHostGames: (ids) => call('stream_host_games', { ids }),
  getLaunchOptions: (id) => call('get_launch_options', { id }),
  setLaunchOptions: (id, args, exe, skip) => call('set_launch_options', { id, args, exe: exe || null, skip: !!skip }),
  gameVerify: (id) => call('game_verify', { id }),
  gameUninstall: (id) => call('game_uninstall', { id }),
  /** Steam's own window of an installed Steam game: branch, language, add-ons. */
  steamProperties: (id) => call('steam_properties', { id }),
  // disk space (src/storage.rs)
  storageOverview: () => call('storage_overview'),
  storageMeasure: (force) => call('storage_measure', { force: !!force }),
  storageCancel: () => call('storage_cancel'),
  storageRemove: (id) => call('storage_remove', { id }),
  storageRoom: (source, need) => call('storage_room', { source, need }),
  getStats: (month) => call('get_stats', { ...zoneArgs(), month: month || null }),
  playHistory: (to = null) => call('play_history', { ...zoneArgs(), to }),   // to: "2026-09-14", every day down to that one
  yearReview: (period) => call('year_review', { period, ...zoneArgs() }),   // period: "2026" or "2026-12"
  yearTrophies: (period, lang) => call('year_trophies', { period, ...zoneArgs(), lang }),
  yearCanCopy: () => call('year_picture_can_copy'),
  yearPictureSave: (period, png) => call('year_picture_save', { period, png }),   // png: base64; answers with the path
  yearPictureCopy: (period, png) => call('year_picture_copy', { period, png }),
  yearPictureShow: (path) => call('year_picture_show', { path }),
  // `ask` = { minutes, mode } or null for the last answers
  suggestGames: (ask, lang) => call('suggest_games', { minutes: ask ? ask.minutes : null, mode: ask ? ask.mode : null, lang }),
  suggestRefuse: (id) => call('suggest_refuse', { id }),
  suggestReset: () => call('suggest_reset'),
  gameSessions: (id) => call('game_sessions', { id }),
  /** `id`: the copy it was played on; `secs`: how long the session counts from now on (0 takes it out). */
  sessionFix: (id, start, secs, pin = null) => call('session_fix', { id, start, secs, pin }),
  gamesRunning: () => call('games_running'),
  /** How games run (src/frames.rs): `{ available, on, access, given }`; the last time of one game, or null. */
  framesView: () => call('frames_view'),
  framesSet: (on) => call('frames_set', { on }),
  /** The right of this Windows account to see frames: gives it and switches on, or takes back what Hex gave and switches off. Windows asks too. */
  framesAllow: (on) => call('frames_allow', { on }),
  framesLast: (id) => call('frames_last', { id }),
  // game saves (src/saves.rs)
  savesInfo: (id) => call('saves_info', { id }),
  savesBackup: (id, allowLarge) => call('saves_backup', { id, allowLarge: !!allowLarge }),
  savesRestore: (id, backup) => call('saves_restore', { id, backup }),
  savesDelete: (id, backup) => call('saves_delete', { id, backup }),
  savesSet: (patch) => call('saves_set', { id: null, auto: null, autoAll: null, keep: null, travel: null, travelAll: null, ...patch }),
  savesSettings: () => call('saves_settings'),
  savesReady: (id) => call('saves_ready', { id }),
  savesChoose: (id, token, second) => call('saves_choose', { id, token, second }),
  savesSkip: (id) => call('saves_skip', { id }),
  savesPlace: (id, key, what) => call('saves_place', { id, key, what }),
  savesOpenBackups: (id) => call('saves_open_backups', { id }),
  savesPickFolder: (id, title) => call('saves_pick_folder', { id, title, own: byPad() }),
  // mods of a game (src/mods.rs)
  modsInfo: (id) => call('mods_info', { id }),
  modsNames: (id) => call('mods_names', { id }),
  modsChoose: (id, way) => call('mods_choose', { id, way }),
  modsOpen: (id, group, what, item) => call('mods_open', { id, group, what, item: item || null }),
  modsSeen: (id, key) => call('mods_seen', { id, key }),
  getPcgw: (id) => call('get_pcgw', { id }),
  // the user's screenshots and clips. A game's own list also has those of a hidden game; media_seen without an id: all were looked at
  mediaList: (rescan, game) => call('media_list', { rescan: !!rescan, game: game || null }),
  mediaGame: (id) => call('media_game', { id }),
  mediaSeen: (id) => call('media_seen', { id: id || null }),
  mediaFavourite: (path, on) => call('media_favourite', { path, on: !!on }),
  mediaDelete: (path) => call('media_delete', { path }),
  mediaTrimInfo: (path) => call('media_trim_info', { path }),   // null: this clip cannot be cut
  mediaTrim: (path, from, to) => call('media_trim', { path, from, to }),
  mediaSend: (path, device) => call('media_send', { path, device }),
  phoneHere: () => call('phone_here'),
  mediaReveal: (path) => call('media_reveal', { path }),
  mediaCopy: (path) => call('media_copy', { path }),
  mediaPoster: (path, jpeg) => call('media_poster', { path, jpeg }),
  mediaSetWallpaper: (path) => call('media_set_wallpaper', { path }),   // the path of its copy, for the setting
  mediaSetBackdrop: (id, path) => call('media_set_backdrop', { id, path }),
  getHltb: (id, title) => call('get_hltb', { id, title: title || null }),
  steamAccounts: (light) => call('steam_accounts', { light: !!light }),   // light: without `avatar` and `games`
  steamGameOwner: (id) => call('steam_game_owner', { id }).catch(() => null),
  steamSwitch: (steamId, playId) => call('steam_switch', { steamId, playId: playId || null }),
  steamForget: (steamId) => call('steam_forget', { steamId }),
  // Hex as an entry of the Steam library: { available, installed, running }
  steamEntryStatus: () => call('steam_entry_status'),
  steamEntrySet: (on) => call('steam_entry_set', { on }),
  // favourites, hidden games and collections of Steam's own library: { favorites, hidden, collections: [{ name, games, partly }], leftOut } or null
  steamShelvesPreview: () => call('steam_shelves_preview'),
  steamShelvesTake: () => call('steam_shelves_take'),
  steamShelvesUndo: () => call('steam_shelves_undo'),
  protonInfo: (id) => call('proton_info', { id }),
  protonSet: (id, tool, anyway) => call('proton_set', { id, tool: tool || null, anyway: !!anyway }),
  protonOpen: (id) => call('proton_open', { id }),
  /** The overlays of others, for all games (src/overlay/others.rs): `{ off, steam, bar, steamOpen, byHand: [name] }`. */
  overlayInfo: () => call('overlay_info'),
  overlaySet: ({ steam, bar }) => call('overlay_set', { steam: steam ?? null, bar: bar ?? null }),
  /** Hex's own overlay (src/overlay/ingame.rs): `{ offered, on, call, counter, corner }`; for one game `{ offered, guarded, choice: true | false | null, all }`. */
  ingameView: () => call('ingame_view'),
  ingameSet: (change) => call('ingame_set', { change }),
  ingameGame: (id) => call('ingame_game', { id }),
  ingameGameSet: (id, choice) => call('ingame_game_set', { id, choice }),
  /** The call of Discord in the overlay (src/overlay/discord.rs): `{ linked, stale, app, shared }`. An empty `app` links through Hex's own application (`shared`: there is one). Linking waits for the person's answer in Discord. */
  discordView: () => call('discord_view'),
  discordPage: () => call('discord_page'),
  discordLink: (app) => call('discord_link', { app }),
  discordCancel: () => call('discord_cancel'),
  discordUnlink: () => call('discord_unlink'),
  getTrophies: (id, lang) => call('get_trophies', { id, lang }),
  getTrophyPins: (id) => call('get_trophy_pins', { id }),
  showTrophy: (id, trophy, lang) => call('show_trophy', { id, trophy, lang }),
  setTrophyPins: (id, pins) => call('set_trophy_pins', { id, pins }),
  retroAccount: () => call('retro_account'),
  setRetroAccount: (user, key) => call('set_retro_account', { user, key }),
  trophiesOverview: (lang, mode) => call('trophies_overview', { lang, mode: mode || 'view' }),
  friendsGet: (refresh) => call('friends_get', { refreshNow: !!refresh }),
  friendsCount: () => call('friends_count'),
  friendsGetConfig: () => call('friends_get_config'),
  friendsSetConfig: (patch) => call('friends_set_config', { enabled: null, invites: null, platform: null, on: null, ...patch }),
  friendsLink: (key, other) => call('friends_link', { key, other }),
  friendsUnlink: (key) => call('friends_unlink', { key }),
  friendsOpen: (platform, id, action) => call('friends_open', { platform, id, action }),
  socialGames: (key) => call('social_games', { key }),
  socialCheck: (key, id) => call('social_check', { key, id }),
  socialSession: (id) => call('social_session', { id }),
  socialJoin: (key) => call('social_join', { key }),
  socialMute: (key, on) => call('social_mute', { key, on: !!on }),
  socialSet: (patch) => call('social_set', { on: null, announce: null, unmute: null, ...patch }),
  friendsXboxSignIn: () => call('friends_xbox_sign_in'),
  friendsXboxCancel: () => call('friends_xbox_cancel'),
  friendsXboxSignOut: () => call('friends_xbox_sign_out'),
  pickGameFile: (title, filter) => call('pick_game_file', { title, filter, own: byPad() }),
  addCustomGame: (path) => call('add_custom_game', { path }),
  previewCustomGame: (path) => call('preview_custom_game', { path }),
  updateCustomGame: (id, title, path) => call('update_custom_game', { id, title: title ?? null, path: path || null }),
  removeCustomGame: (id) => call('remove_custom_game', { id }),
  getCustomInfo: (id) => call('get_custom_info', { id }).catch(() => null),
  folderList: () => call('folder_list'),
  folderForget: (path) => call('folder_forget', { path }),
  pathList: (dir) => call('path_list', { dir }),
  pathPicked: (path) => call('path_picked', { path }),
  folderPick: (title) => call('folder_pick', { title, own: byPad() }),
  folderScanStart: (path) => call('folder_scan_start', { path }),
  folderScanState: () => call('folder_scan_state'),
  folderScanCancel: () => call('folder_scan_cancel'),
  folderScanEdit: (id, { title, program, path }) => call('folder_scan_edit', { id, title: title ?? null, program: program ?? null, path: path ?? null }),
  folderScanAdd: (ids) => call('folder_scan_add', { ids }),
  folderScanUndo: () => call('folder_scan_undo'),
  artCandidates: (id, query, auto) => call('art_candidates', { id, query: query || null, auto: !!auto }),
  setArtLink: (id, appid) => call('set_art_link', { id, appid: appid ?? null }),
  setUserTitle: (id, title) => call('set_user_title', { id, title: title || null }),
  pickUserArt: (id, kind, title, filter) => call('pick_user_art', { id, kind, title, filter, own: byPad() }),
  setUserArtFromSteam: (id, kind, appid) => call('set_user_art_from_steam', { id, kind, appid }),
  resetUserEdit: (id, kind) => call('reset_user_edit', { id, kind: kind || null }),
  mcpGet: () => call('mcp_get'),
  mcpSetEnabled: (enabled) => call('mcp_set_enabled', { enabled: !!enabled }),
  mcpRevoke: () => call('mcp_revoke'),
  mcpForgetClients: () => call('mcp_forget_clients'),
  mcpAudit: (limit) => call('mcp_audit', { limit: limit || 50 }),
  mcpAuditClear: () => call('mcp_audit_clear'),
  mcpAnswer: (id, decision) => call('mcp_answer', { id, decision }),
  // Hex on the phone (Settings > Phone, js/phone.js): { enabled, active, net: off|on|public|none|busy, knowsPublic, networkSettings, addresses, code: { code, left }|null, devices: [{ id, name, seen, here, answers }], full }
  phoneStatus: () => call('phone_status'),
  phoneSetEnabled: (enabled) => call('phone_set_enabled', { enabled: !!enabled }),
  phoneCode: (show) => call('phone_code', { show: !!show }),
  phoneRemove: (id) => call('phone_remove', { id }),
  phoneAnswers: (id, on) => call('phone_answers', { id, on: !!on }),
  phoneReport: (report, lang) => call('phone_report', { report, lang }),
  phoneNetworkSettings: () => call('phone_network_settings'),
  getExtrasSettings: () => call('get_extras_settings'),
  setExtrasSettings: (patch) => call('set_extras_settings', { enabled: null, key: null, profile: null, hltb: null, ...patch }),
  // addons (docs/addons.md)
  addonsList: () => call('addons_list'),
  addonsInstall: (path, older, otherAuthor) => call('addons_install', { path, older: !!older, otherAuthor: !!otherAuthor }),
  addonsPick: (folder, title, filter) => call('addons_pick', { folder, title, filter, own: byPad() }),
  addonsRemove: (id) => call('addons_remove', { id }),
  addonsSetEnabled: (id, enabled) => call('addons_set_enabled', { id, enabled }),
  addonsSetPermission: (id, perm, on) => call('addons_set_permission', { id, perm, on }),
  addonsGrantAll: (id) => call('addons_grant_all', { id }),
  addonsEntry: (id) => call('addons_entry', { id }),
  addonsCall: (id, method, params) => call('addons_call', { id, method, params }),
  addonsSanitize: (id, kind, value) => call('addons_sanitize', { id, kind, value }),
  addonsLaunch: (id, launch, confirm) => call('addons_launch', { id, launch, confirm: confirm === true }),
  addonsAddExeRoot: (id, path) => call('addons_add_exe_root', { id, path }),
  addonsRemoveExeRoot: (id, path) => call('addons_remove_exe_root', { id, path }),
  addonsSetSetting: (id, key, value) => call('addons_set_setting', { id, key, value }),
  addonsThemes: () => call('addons_themes'),
  addonsActiveTheme: () => call('addons_active_theme').catch(() => null),
  addonsSetTheme: (addon, theme) => call('addons_set_theme', { addon: addon || null, theme: theme || null }),
  addonsStrike: (id, reason) => call('addons_strike', { id, reason }),
  addonsOpenFolder: () => call('addons_open_folder'),
  // integration providers: built-in code or an addon answers for Steam / EA / ...
  addonsProviders: () => call('addons_providers'),
  addonsSetOverride: (builtin, addon, acknowledged) => call('addons_set_override', { builtin, addon, acknowledged }),
  addonsClearOverride: (builtin) => call('addons_clear_override', { builtin }),
  addonsRoute: (builtin, cap) => call('addons_route', { builtin, cap }),
  addonsProviderFailed: (builtin, reason) => call('addons_provider_failed', { builtin, reason }),
  addonsProviderOk: (builtin) => call('addons_provider_ok', { builtin }),
  addonsProviderSanitize: (addon, builtin, cap, value) => call('addons_provider_sanitize', { addon, builtin, cap, value }),
  addonsSanitizeRich: (id, kind, value) => call('addons_sanitize_rich', { id, kind, value }),
  addonsTasksDue: () => call('addons_tasks_due'),
  addonsWarnings: () => call('addons_warnings'),
  addonsWallpaperApply: (addon, id) => call('addons_wallpaper_apply', { addon, id }),
  addonsBroken: () => call('addons_broken'),
  addonsEvent: (name, data) => call('addons_event', { name, data }),
  addonsStoreAnswer: (id, store, kind, value) => call('addons_store_answer', { id, store, kind, value: value === undefined ? null : value }),
  addonsDrives: () => call('addons_drives'),
  // updates, the catalogue, the author's key
  addonsUpdates: () => call('addons_updates'),
  addonsLook: (pressed) => call('addons_look', { pressed: !!pressed }),
  addonsSetLooks: (on) => call('addons_set_looks', { on }),
  addonsUpdate: (id, seen, grant) => call('addons_update', { id, seen, grant: !!grant }),
  addonsUpdateResult: (id, started) => call('addons_update_result', { id, started }),
  addonsCatalog: (pressed) => call('addons_catalog', { pressed: !!pressed }),
  addonsCatalogOpen: (id) => call('addons_catalog_open', { id }),
  addonsCatalogInstall: (id, older, otherAuthor) => call('addons_catalog_install', { id, older: !!older, otherAuthor: !!otherAuthor }),
  addonsDevKey: () => call('addons_dev_key'),
  addonsDevKeyCreate: () => call('addons_dev_key_create'),
  // developer mode for addons
  addonsDevGet: () => call('addons_dev_get'),
  addonsDevSet: (on) => call('addons_dev_set', { on }),
  addonsDevLink: (path) => call('addons_dev_link', { path }),
  addonsDevCreate: (path, name) => call('addons_dev_create', { path, name }),
  addonsDevReload: (id) => call('addons_dev_reload', { id }),
  addonsDevPoll: () => call('addons_dev_poll'),
  addonsDevCheck: (target) => call('addons_dev_check', { target }),
  addonsDevPack: (id) => call('addons_dev_pack', { id }),
  addonsDevLog: (id, after) => call('addons_dev_log', { id, after: after || 0 }),
  addonsDevLogClear: (id) => call('addons_dev_log_clear', { id }),
  addonsDevNote: (id, level, text) => call('addons_dev_note', { id, level, text }),
};

/** Subscribe to a backend event by name (for one that has no function of its own here). Returns Promise<unlisten>. */
export async function onBackendEvent(name, fn) {
  return (await getBackend()).listen(name, (e) => fn(e.payload));
}

let heard = null;
const libraryFns = new Set();   // one listener for all: thousands of games are parsed once
/** Subscribe to `library-changed` (payload: LibraryPayload, or the same as a JSON string). Returns Promise<unlisten>.
 *  The backend is told once that this page listens: what it sent before was lost. */
export async function onLibraryChanged(fn) {
  libraryFns.add(fn);
  heard ||= (async () => {
    await (await getBackend()).listen('library-changed', (e) => {
      const p = typeof e.payload === 'string' ? JSON.parse(e.payload) : e.payload;
      for (const f of [...libraryFns]) try { f(p); } catch (x) { console.error(x); }
    });
    call('library_heard').catch(() => { /* a locked profile: the library is read after the PIN */ });
  })();
  await heard;
  return () => libraryFns.delete(fn);
}

/** Subscribe to `details-updated` (payload: { id, kind: 'details' | 'reviews' }): a newer answer is on disk. */
export async function onDetailsUpdated(fn) {
  return (await getBackend()).listen('details-updated', (e) => fn(e.payload));
}
/** Subscribe to `storage-changed` (payload: the measuring progress; sizes or removals may have changed too). */
export async function onStorageChanged(fn) {
  return (await getBackend()).listen('storage-changed', (e) => fn(e.payload));
}
/** Subscribe to `genres-updated` (the background fetch of Steam genres stored something new). */
export async function onGenresUpdated(fn) {
  return (await getBackend()).listen('genres-updated', (e) => fn(e.payload));
}
/** Subscribe to `stage` (payload: {id, phase: 'game'|'back', reason}). Returns Promise<unlisten>. */
export async function onStage(fn) {
  return (await getBackend()).listen('stage', (e) => fn(e.payload));
}

/** Subscribe to `game-state` (payload: {id, state}). */
export async function onGameState(fn) {
  return (await getBackend()).listen('game-state', (e) => fn(e.payload));
}

/** Turn a Game image field into an <img src>: file paths go through the `heximg` protocol
 *  (Windows http://heximg.localhost/<path>, Linux and macOS heximg://localhost/<path>); data:/http(s): pass through. */
export function imgUrl(path, width, height) {
  if (!path) return null;
  if (/^(data:|blob:|https?:|file:)/i.test(path)) return path;
  // `?w=` asks for a copy no wider than needed (device pixels), `&h=` for one cut to about that shape
  const base = location.protocol === 'tauri:' ? 'heximg://localhost/' : 'http://heximg.localhost/';
  return base + encodeURIComponent(path) + (width > 0 ? '?w=' + Math.round(width) + (height > 0 ? '&h=' + Math.round(height) : '') : '');
}

/** Subscribe to `component-progress` (payload: ComponentInfo). Returns Promise<unlisten>. */
export async function onComponentProgress(fn) {
  return (await getBackend()).listen('component-progress', (e) => fn(e.payload));
}

/** Subscribe to `prepare-progress` (payload: PrepareState) while the first scan and the art pass run. */
export async function onPrepareProgress(fn) {
  return (await getBackend()).listen('prepare-progress', (e) => fn(e.payload));
}

/** Subscribe to `shop-changed` (payload: { what: home|wishlist|free|badge }). */
export async function onShopChanged(fn) {
  return (await getBackend()).listen('shop-changed', (e) => fn(e.payload));
}
/** Subscribe to `shop-target-hit` (payload: [{ key, title, to }]): wishlist games that reached their target price. */
export async function onShopTargetHit(fn) {
  return (await getBackend()).listen('shop-target-hit', (e) => fn(e.payload));
}
/** Subscribe to `shop-badge` (payload: boolean). */
export async function onShopBadge(fn) {
  return (await getBackend()).listen('shop-badge', (e) => fn(e.payload));
}

/** Subscribe to `notes-changed` (payload: unread count). */
export async function onNotesChanged(fn) {
  return (await getBackend()).listen('notes-changed', (e) => fn(e.payload));
}

/** Subscribe to `account-changed` (payload: AccountInfo) on every sign-in / sync state change. */
export async function onAccountChanged(fn) {
  return (await getBackend()).listen('account-changed', (e) => fn(e.payload));
}

/** Subscribe to `social-joinable` (payload: { key, name, title, platform, gameId }): a friend on Steam who can be joined. */
export async function onSocialJoinable(fn) {
  if (isTauri && FMOCK) return (await import('./mock.js')).mockListen('social-joinable', fn);
  return (await getBackend()).listen('social-joinable', (e) => fn(e.payload));
}
/** Subscribe to `friends-changed` (payload: { enabled, inGame, online }): after every refresh of the friends list. */
export async function onFriendsChanged(fn) {
  if (isTauri && FMOCK) return (await import('./mock.js')).mockListen('friends-changed', fn);
  return (await getBackend()).listen('friends-changed', (e) => fn(e.payload));
}

/** Subscribe to `media-changed`: the scan for screenshots and clips finished, or found something new. */
export async function onMediaChanged(fn) {
  return (await getBackend()).listen('media-changed', (e) => fn(e.payload));
}

/** Subscribe to `trophies-changed` (payload: { scan } while the library is read, or { gameId, title, gained: [names], count } after a game). */
export async function onTrophiesChanged(fn) {
  if (isTauri && TMOCK) return (await import('./mock.js')).mockListen('trophies-changed', fn);
  return (await getBackend()).listen('trophies-changed', (e) => fn(e.payload));
}

/** Subscribe to `prompts-changed` (payload: { items: [{ source, id, title, kind }], died: Source | null }). */
export async function onPromptsChanged(fn) {
  return (await getBackend()).listen('prompts-changed', (e) => fn(e.payload));
}

/** Subscribe to `downloads-changed` (payload: the same object as `downloads_view`). */
export async function onDownloadsChanged(fn) {
  return (await getBackend()).listen('downloads-changed', (e) => fn(e.payload));
}

/** Subscribe to `launcher-setup-changed` (payload: the same object as `launcher_setup_view`, or null). */
export async function onLauncherSetupChanged(fn) {
  return (await getBackend()).listen('launcher-setup-changed', (e) => fn(e.payload));
}

/** Subscribe to `big-screen` (payload: { launch, play }): the window was brought up fullscreen (second start with --big-screen, or a pad was plugged in). */
export async function onBigScreen(fn) {
  return (await getBackend()).listen('big-screen', (e) => fn(e.payload));
}

/** Subscribe to `steam-accounts-changed` (payload: the same object as `steam_accounts`): after a switch and when Steam has signed the account in. */
export async function onSteamAccountsChanged(fn) {
  if (isTauri && smock()) return (await import('./mock.js')).mockListen('steam-accounts-changed', fn);
  return (await getBackend()).listen('steam-accounts-changed', (e) => fn(e.payload));
}

/** Subscribe to `custom-drop` (files dropped on the window were added as custom games; payload: {added: [{id, title, existing}], rejected}). */
export async function onCustomDrop(fn) {
  return (await getBackend()).listen('custom-drop', (e) => fn(e.payload));
}

/** Subscribe to `pick-path` (payload: { title, folder }): the system has no dialog, the page shows its own list and answers with `path_picked`. */
export async function onPickPath(fn) {
  return (await getBackend()).listen('pick-path', (e) => fn(e.payload));
}

/** Subscribe to `folder-scan` (payload: { phase, done, total }): progress of the folder search; any phase but `scan` means "ask for the state again". */
export async function onFolderScan(fn) {
  return (await getBackend()).listen('folder-scan', (e) => fn(e.payload));
}

/** Subscribe to `folder-drop` (payload: the path of a folder dropped on the window). */
export async function onFolderDrop(fn) {
  return (await getBackend()).listen('folder-drop', (e) => fn(e.payload));
}

/** Subscribe to `mcp-confirm` (payload: { id, client, gameId, title }): an AI assistant asks to start a game; answer with api.mcpAnswer. */
export async function onMcpConfirm(fn) {
  return (await getBackend()).listen('mcp-confirm', (e) => fn(e.payload));
}

/** Subscribe to `signin-share-changed`: a request, an answer or a removal of the sign-in transfer. */
export async function onSigninShareChanged(fn) {
  return (await getBackend()).listen('signin-share-changed', () => fn());
}

/** Subscribe to `settings-changed` (payload: Settings): another PC changed them, through sync. */
export async function onSettingsChanged(fn) {
  return (await getBackend()).listen('settings-changed', (e) => fn(e.payload));
}

/** Subscribe to `sync-changed`: a sync between PCs started or ended. */
export async function onSyncChanged(fn) {
  return (await getBackend()).listen('sync-changed', () => fn());
}

/** Subscribe to `library-save` (payload: { ok }): library changes cannot be written to the disk (full, read-only), or can again. */
export async function onLibrarySave(fn) {
  return (await getBackend()).listen('library-save', (e) => fn(e.payload));
}

/** Subscribe to `saves-changed` (payload: { id }): a backup or restore of that game ended, also an automatic one. */
export async function onSavesChanged(fn) {
  return (await getBackend()).listen('saves-changed', (e) => fn(e.payload));
}

/** Hex on the phone. `phone-changed` { active, paired }, `phone-step` { step, screen, overlay, layer }, `phone-text` { field, text, done }, `phone-play` and `phone-note` a game id. */
export async function onPhone(name, fn) {
  return (await getBackend()).listen('phone-' + name, (e) => fn(e.payload));
}
/** Subscribe to `mcp-changed`: the MCP switch, trusted assistants or the audit log changed. */
export async function onMcpChanged(fn) {
  return (await getBackend()).listen('mcp-changed', (e) => fn(e.payload));
}
