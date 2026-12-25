// Bootstrap: load settings and the library, mount the views, wire the screens.
import { api, isTauri, onGenresUpdated } from './ipc.js';
import { mountParallax } from './parts/parallax.js';
import { staggerIn } from './parts/stagger.js';
import { landOnTile } from './parts/fly.js';
import { mountGround } from './parts/ground.js';
import { loadGenres, loadGoodFor, homeNeedsData } from './libdata.js';
import { bindOffline, onNetworkBack } from './offline.js';
import { state, set, setLibrary, subscribe, isOnboarded, onMac } from './state.js';
import { bindBackendEvents, loadRunning, refresh, loadComponents, loadThirdParty, patchSettings, syncMissed } from './actions.js';
import { toast } from './parts/toast.js';
import { loadLang, setSystemLang, t, warmLang } from './i18n.js';
import { setClock } from './util.js';
import { bindFamily, showLock } from './family.js';
import { mountBackground } from './views/background.js';
import { mountTopbar } from './parts/topbar.js';
import { offerAtStart } from './parts/places.js';
import { mountWinctl } from './parts/winctl.js';
import { mountHome } from './views/home.js';
import { loadStore, loadShopSettings, bindShopEvents } from './shop.js';
import { bindDownloads } from './downloads.js';
import { bindPrompts } from './prompts.js';
import { mountPrompts } from './parts/prompt.js';
import { bindSteamEvents, loadSteamAccounts } from './steam.js';
import { bindStream } from './stream.js';
import { bindFriendsEvents } from './friends.js';
import { lazyView, afterPicture, mountSoon } from './lazy.js';
import { mountInput } from './input.js';
import { mountIme } from './ime.js';
import { mountUpdate, loadUpdate } from './parts/update.js';
import { mountHints } from './parts/hints.js';
import { mountA11y } from './parts/a11y.js';
import { mountQuiet } from './parts/quiet.js';
import { mountIdle } from './parts/idle.js';
import { setUiScale, setScreenEdges, setTextSize, sizeForPanel } from './scale.js';
import { mountPower } from './power.js';
import { applyTheme } from './theme.js';
import { loadNotes, bindSystemEvents, tellHiddenMoved } from './system.js';
import { loadAddonTheme } from './addontheme.js';

const $ = (id) => document.getElementById(id);

async function boot() {
  mountIme();
  warmLang();
  let refused = null;   // a locked profile gives out no library
  const [settings, lib, env, platform, family] = await Promise.all([api.getSettings(), api.getLibrary().catch((e) => { refused = e; }), api.getEnvironment().catch(() => null), api.platformCapabilities().catch(() => null), api.familyState().catch(() => null)]);
  const locked = !!family && family.mode === 'locked', child = !!family && family.child;
  if (refused && !locked) throw refused;
  const update = locked ? null : api.updateView();   // not while locked: what came of an update is told once
  update?.catch(() => { /* loadUpdate */ });
  state.family = family;
  if (platform) state.platform = platform;
  if (env) { state.env = env; setSystemLang(env.systemLanguage); setClock(env.clock); }
  const hl = /[&#]lang=([a-z]{2}(?:-[A-Z]{2})?)/.exec(location.hash);   // design-time: #home/0&lang=en
  const lang = hl ? hl[1] : settings.language;   // not stored in settings, so saving them never persists it
  await loadLang(lang);
  state.settings = settings;
  const hs = /[&#]scale=(\d+)/.exec(location.hash);   // design-time: #home/0&scale=125
  setUiScale(hs ? +hs[1] : settings.uiScale);
  setScreenEdges(settings.screenEdges);
  const ht = /[&#]text=(\w+)/.exec(location.hash);   // design-time: #home/0&text=largest
  const syncText = () => setTextSize(ht ? ht[1] : state.settings.textSize, state.env?.textScale);
  // a small screen held in the hands: the very first start picks the text size, from then on it is the user's setting
  const small = !isOnboarded(settings) && (settings.textSize || 'auto') === 'auto' && sizeForPanel(env?.panelMm, screen.width, screen.height, env?.textScale);
  if (small) patchSettings({ textSize: small });
  syncText();
  mountPower();
  Object.assign(state, { segment: settings.segment, sort: settings.sort, launcher: settings.launcher, fullscreen: !!settings.startFullscreen || !!settings.bigScreen });
  applyTheme();
  if (locked) {
    mountInput({}); mountHints($('hints')); mountWinctl($('winctl')); mountA11y($('app'));
    bindFamily();
    await showLock();
    if (window.__hexReady) window.__hexReady();
    return;
  }
  // the very first start: the setup is the first picture, so its background covers the window until its file is there
  const firstStart = !child && !isOnboarded(settings) && isTauri && location.hash.length <= 1;
  if (firstStart) { $('wizard').classList.add('at-once'); $('wizard').hidden = false; }
  setLibrary(lib);
  const returned = await loadUpdate(update);   // after an update: back to where it was started from

  const app = $('app');
  $('library').setAttribute('aria-label', t('lib.title'));
  $('home').setAttribute('aria-label', t('home.games'));
  const renderTop = mountTopbar($('topbar'));
  const renderWin = mountWinctl($('winctl'));
  const bg = mountBackground($('bg'));
  mountParallax($('bg'));
  mountGround($('ground'));   // before the views: it asks what is seen of a page that is about to go
  const home = mountHome($('home'));
  const page = lazyView('screen', 'page', () => import('./views/page.js'), 'mountPage', { early: true });
  const store = lazyView('screen', 'store', () => import('./views/store.js'), 'mountStore');
  const storepage = lazyView('screen', 'storepage', () => import('./views/storepage.js'), 'mountStorePage');
  const library = lazyView('screen', 'library', () => import('./views/library.js'), 'mountLibrary', { early: true });
  const search = lazyView('overlay', 'search', () => import('./views/search.js'), 'mountSearch', { early: true });
  const settingsView = lazyView('overlay', 'settings', () => import('./views/settings.js'), 'mountSettings');
  const stats = lazyView('overlay', 'stats', () => import('./views/stats.js'), 'mountStats');
  const whatplay = lazyView('overlay', 'whatplay', () => import('./views/whatplay.js'), 'mountWhatPlay');
  const trophies = lazyView('overlay', 'trophies', () => import('./views/trophies.js'), 'mountTrophies');
  const media = lazyView('overlay', 'media', () => import('./views/media.js'), 'mountMedia');
  const gametro = lazyView('overlay', 'gametro', () => import('./views/gametro.js'), 'mountGameTrophies');
  const patchnotes = lazyView('overlay', 'patchnotes', () => import('./views/patchnotes.js'), 'mountPatchNotes');
  const downloads = lazyView('overlay', 'downloads', () => import('./views/downloads.js'), 'mountDownloads');
  const wizard = lazyView('overlay', 'wizard', () => import('./views/wizard.js'), 'mountWizard');
  const friends = lazyView('overlay', 'friends', () => import('./views/friends.js'), 'mountFriends');
  const manage = lazyView('overlay', 'manage', () => import('./views/manage.js'), 'mountManage');
  const artpick = lazyView('overlay', 'artpick', () => import('./views/artpick.js'), 'mountArtPick');
  const artedit = lazyView('overlay', 'artedit', () => import('./views/artedit.js'), 'mountArtEdit');
  const copies = lazyView('overlay', 'copies', () => import('./views/copies.js'), 'mountCopies');
  const arrange = lazyView('overlay', 'arrange', () => import('./views/arrange.js'), 'mountArrange');
  mountA11y($('app'));
  const padtest = lazyView('overlay', 'padtest', () => import('./views/padtest.js'), 'mountPadTest');
  const edges = lazyView('overlay', 'edges', () => import('./views/edges.js'), 'mountEdges');
  const storage = lazyView('overlay', 'storage', () => import('./views/storage.js'), 'mountStorage');
  const saves = lazyView('overlay', 'saves', () => import('./views/saves.js'), 'mountSaves');
  const gamehelp = lazyView('overlay', 'gamehelp', () => import('./views/gamehelp.js'), 'mountGameHelp');
  const kidgames = lazyView('overlay', 'kidgames', () => import('./views/kidgames.js'), 'mountKidGames');
  const folderscan = lazyView('overlay', 'folderscan', () => import('./views/folderscan.js'), 'mountFolderScan', { early: true });
  const mods = lazyView('overlay', 'mods', () => import('./views/mods.js'), 'mountMods');
  const gamescreen = lazyView('overlay', 'gamescreen', () => import('./views/gamescreen.js'), 'mountGameScreen');
  mountIdle();   // before the input: what wakes the interface does nothing else
  mountInput({ home, page, library, store, storepage, search, settings: settingsView, stats, trophies, gametro, wizard, friends, manage, artpick, artedit, copies, arrange, whatplay, storage, edges, saves, media, downloads, folderscan, kidgames, patchnotes, mods, gamescreen, padtest, gamehelp });
  mountHints($('hints'));
  mountQuiet();

  const screens = { home: $('home'), page: $('page'), library: $('library'), store: $('store'), storepage: $('storepage') };
  const lazyScreens = { page, library, store, storepage };
  let entering = true;   // until the first screen is known
  const syncScreen = () => {
    app.dataset.screen = state.screen;
    if (!['page', 'storepage'].includes(state.screen)) app.dataset.top = state.screen;
    const was = Object.entries(screens).find(([, el]) => el.classList.contains('active'));
    for (const [k, el] of Object.entries(screens)) { el.classList.toggle('active', k === state.screen); el.inert = k !== state.screen; }
    renderTop();
    if (was && was[0] === 'page' && state.screen === 'library') landOnTile($('library').querySelector('.lcell.focus'));
    // tiles stagger in after the content is rendered, but not when Back returns from a game / store page
    if (entering) { const el = screens[state.screen]; if (el !== screens.home) screens.home.classList.remove('first'); el.classList.add('first'); setTimeout(() => el.classList.remove('first'), 1200); }
    else if (!was || (was[0] !== state.screen && !['page', 'storepage'].includes(was[0]))) { const el = screens[state.screen]; Promise.resolve(lazyScreens[state.screen]?.ready()).then(() => requestAnimationFrame(() => staggerIn(el))); }
  };
  const osReduce = window.matchMedia('(prefers-reduced-motion: reduce)');
  const syncMotion = () => document.documentElement.classList.toggle('reduce-motion', !!state.settings.reduceMotion || osReduce.matches || location.hash.includes('static'));
  osReduce.addEventListener?.('change', () => syncMotion());

  subscribe((keys) => {
    if (keys.has('screen')) syncScreen();
    if (keys.has('overlay')) { if (state.overlay) app.dataset.overlay = state.overlay; else delete app.dataset.overlay; }
    if (keys.has('libVer') || keys.has('storeBadge') || keys.has('fullscreen') || keys.has('notes') || keys.has('friends') || keys.has('downloads') || keys.has('prompts') || keys.has('addonDownloads') || keys.has('launcherSetup') || keys.has('settings') || keys.has('offline')) renderTop();
    if (keys.has('settings')) { applyTheme(); syncMotion(); syncText(); if (!hs) setUiScale(state.settings.uiScale); setScreenEdges(state.settings.screenEdges); }
    if (keys.has('maximized')) renderWin();
  });
  syncMotion();
  // not awaited: the rest of the start goes on behind it
  const open = async () => {
    const still = /&opening(?:=(\d+))?/.exec(location.hash);
    const [m, mode] = await Promise.all([import('./parts/opening.js'), api.getLaunchMode().catch(() => null)]);
    m.playOpening($('wizard'), { sound: !(mode && mode.noSound), still: still && still[1] ? +still[1] : null });
  };
  if (firstStart) { set({ overlay: 'wizard' }); await wizard.ready(); open().catch((e) => console.warn('opening', e)); }
  syncScreen();
  const routed = location.hash.length > 1 || (settings.view === 'library' && !returned);
  if (!routed) bg.start();   // Home it is: its picture is asked for before everything below
  api.getDataNotices().then((ns) => ns.forEach((n, i) => setTimeout(() => toast(t('notice.' + n.kind, { f: n.file })), 600 + i * 3400))).catch(() => {});
  bindBackendEvents();
  bindShopEvents();
  bindFriendsEvents();
  bindSteamEvents();
  bindDownloads();
  mountPrompts();
  bindPrompts();
  mountUpdate();
  bindFamily();
  if (!child) loadSteamAccounts();
  onGenresUpdated(() => loadGenres());
  subscribe((keys) => { if (keys.has('offline')) loadGoodFor(); });   // which games need the internet
  if (!child) onNetworkBack(() => syncMissed());
  bindOffline();
  // cached genres; the rest is fetched when the Library opens (on macOS at once: Home lists the games that run here). Behind the first picture, unless Home needs them
  const genresNow = onMac() || homeNeedsData();
  if (genresNow) loadGenres({ warm: onMac() });
  loadNotes();
  bindSystemEvents();
  if (!child) {
    loadAddonTheme();
    loadStore();   // not awaited: the Store tab fills in later
    bindStream();
  }

  let typed = null;
  try {
  if (location.hash.length > 1) {   // design-time route (mock UI, or HEX_ROUTE)
    const hs = await import('./hashstate.js');
    typed = hs.applyHash(); if (location.hash.includes('&opening')) { await wizard.ready(); open(); } hs.replayKeys(); hs.forceNear();
  } else if (settings.view === 'library' && !returned) set({ screen: 'library' });
  offerAtStart(); renderTop();
  if (typed != null) search.open(typed);
  } finally {
  queueMicrotask(() => { entering = false; });   // behind the listeners of a `set` above (a start in the Library)
  if (routed) bg.start();   // library, route and focus are in place: the first frame already has the hero
  }
  let looked = false;
  const look = () => { if (looked) return; looked = true; if (isTauri && isOnboarded(settings)) refresh({ silent: true }); };
  if (!state.games.length) look();   // nothing to show yet: at once
  // what nobody sees on the first picture and nobody can ask for before it
  afterPicture(async () => {
    const more = (load, run) => load().then(run).catch((e) => console.error(e));
    delete window.__hero0;   // js/head.js
    await mountSoon();
    if (!genresNow) loadGenres();
    if (!looked) setTimeout(() => (window.requestIdleCallback || setTimeout)(look, { timeout: 1500 }), 1000);
    more(() => import('./preload.js'), (m) => m.startPreload(library.prepare));
    more(() => import('./mcp.js'), (m) => m.bindMcpEvents());
    more(() => import('./trophies.js'), (m) => m.bindTrophyEvents());
    loadRunning();
    loadThirdParty();   // launcher groups: the play picker and Settings need them
    more(() => import('./custom.js'), (m) => m.mountCustomDrop());
    more(() => import('./parts/pathpicker.js'), (m) => m.mountPathPicker());
    more(() => import('./phone.js'), (m) => m.bindPhone());
    if (child) return;
    if (isOnboarded(settings)) tellHiddenMoved();
    loadComponents();
    loadShopSettings();
    more(() => import('./addons.js'), (m) => m.bootAddons());
  });
  if (window.__hexReady) window.__hexReady();
}

boot().catch((e) => {
  console.error(e);
  window.__hexIsReady = true;
  try { window.__TAURI__ && window.__TAURI__.core.invoke('ui_log', { kind: 'error', message: 'boot: ' + (e && e.stack || e) }); } catch (_) { /* no backend */ }
  const f = $('fatal');
  f.hidden = false;
  f.textContent = t('fatal') + '\n' + (e && e.stack || e);
});
