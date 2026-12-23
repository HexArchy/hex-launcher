// Bootstrap: load settings and the library, mount the views, wire the screens.
import { api, isTauri, onGenresUpdated } from './ipc.js';
import { mountParallax } from './parts/parallax.js';
import { staggerIn } from './parts/stagger.js';
import { loadGenres } from './libfilter.js';
import { state, set, setLibrary, subscribe, isOnboarded, onMac } from './state.js';
import { bindBackendEvents, refresh, loadComponents, loadThirdParty } from './actions.js';
import { toast } from './parts/toast.js';
import { setLang, setSystemLang, t } from './i18n.js';
import { mountBackground } from './views/background.js';
import { mountTopbar } from './parts/topbar.js';
import { offerAtStart } from './parts/places.js';
import { mountWinctl } from './parts/winctl.js';
import { mountHome } from './views/home.js';
import { mountPage } from './views/page.js';
import { mountLibrary } from './views/library.js';
import { mountSearch } from './views/search.js';
import { mountStore } from './views/store.js';
import { mountStorePage } from './views/storepage.js';
import { loadStore, loadShopSettings, bindShopEvents } from './shop.js';
import { mountSettings } from './views/settings.js';
import { mountStats } from './views/stats.js';
import { mountWhatPlay } from './views/whatplay.js';
import { mountTrophies } from './views/trophies.js';
import { mountMedia } from './views/media.js';
import { mountGameTrophies } from './views/gametro.js';
import { mountDownloads } from './views/downloads.js';
import { bindDownloads } from './downloads.js';
import { bindTrophyEvents } from './trophies.js';
import { bindSteamEvents, loadSteamAccounts } from './steam.js';
import { mountWizard } from './views/wizard.js';
import { mountFriends } from './views/friends.js';
import { mountManage } from './views/manage.js';
import { mountArtPick } from './views/artpick.js';
import { mountArtEdit } from './views/artedit.js';
import { mountCopies } from './views/copies.js';
import { mountArrange } from './views/arrange.js';
import { mountStorage } from './views/storage.js';
import { mountSaves } from './views/saves.js';
import { mountCustomDrop } from './custom.js';
import { mountFolderScan } from './views/folderscan.js';
import { bindFriendsEvents } from './friends.js';
import { bindMcpEvents } from './mcp.js';
import { mountInput } from './input.js';
import { mountHints } from './parts/hints.js';
import { mountAnnounce } from './parts/announce.js';
import { mountQuiet } from './parts/quiet.js';
import { startPreload } from './preload.js';
import { setUiScale, setTextSize } from './scale.js';
import { applyTheme } from './theme.js';
import { loadNotes, bindSystemEvents, loadDisplay } from './system.js';
import { bootAddons } from './addons.js';

const $ = (id) => document.getElementById(id);

async function boot() {
  const [settings, lib, env, platform] = await Promise.all([api.getSettings(), api.getLibrary(), api.getEnvironment().catch(() => null), api.platformCapabilities().catch(() => null)]);
  if (platform) state.platform = platform;
  if (env) { state.env = env; setSystemLang(env.systemLanguage); }
  const hl = /[&#]lang=(en|ru)/.exec(location.hash);   // design-time: #home/0&lang=en
  const lang = hl ? hl[1] : settings.language;   // not stored in settings, so saving them never persists it
  setLang(lang);
  state.settings = settings;
  const hs = /[&#]scale=(\d+)/.exec(location.hash);   // design-time: #home/0&scale=125
  setUiScale(hs ? +hs[1] : settings.uiScale);
  const ht = /[&#]text=(\w+)/.exec(location.hash);   // design-time: #home/0&text=largest
  const syncText = () => setTextSize(ht ? ht[1] : state.settings.textSize, state.env?.textScale);
  syncText();
  Object.assign(state, { segment: settings.segment, sort: settings.sort, launcher: settings.launcher, fullscreen: !!settings.startFullscreen || !!settings.bigScreen });
  applyTheme();
  setLibrary(lib);
  loadThirdParty();   // launcher groups: the play picker and Settings need them

  const app = $('app');
  $('library').setAttribute('aria-label', t('lib.title'));
  $('home').setAttribute('aria-label', t('home.games'));
  const renderTop = mountTopbar($('topbar'));
  const renderWin = mountWinctl($('winctl'));
  const bg = mountBackground($('bg'));
  mountParallax($('bg'));
  const home = mountHome($('home'));
  const page = mountPage($('page'));
  const store = mountStore($('store'));
  const storepage = mountStorePage($('storepage'));
  const library = mountLibrary($('library'));
  const search = mountSearch($('search'));
  const settingsView = mountSettings($('settings'));
  const stats = mountStats($('stats'));
  const whatplay = mountWhatPlay($('whatplay'));
  const trophies = mountTrophies($('trophies'));
  const media = mountMedia($('media'));
  const gametro = mountGameTrophies($('gametro'));
  const downloads = mountDownloads($('downloads'));
  const wizard = mountWizard($('wizard'));
  const friends = mountFriends($('friends'));
  const manage = mountManage($('manage'));
  const artpick = mountArtPick($('artpick'));
  const artedit = mountArtEdit($('artedit'));
  const copies = mountCopies($('copies'));
  mountCustomDrop();
  const arrange = mountArrange($('arrange'));
  mountAnnounce($('app'));
  const storage = mountStorage($('storage'));
  const saves = mountSaves($('saves'));
  const folderscan = mountFolderScan($('folderscan'));
  mountInput({ home, page, library, store, storepage, search, settings: settingsView, stats, trophies, gametro, wizard, friends, manage, artpick, artedit, copies, arrange, whatplay, storage, saves, media, downloads, folderscan });
  mountHints($('hints'));
  mountQuiet();

  const screens = { home: $('home'), page: $('page'), library: $('library'), store: $('store'), storepage: $('storepage') };
  const syncScreen = () => {
    app.dataset.screen = state.screen;
    const was = Object.entries(screens).find(([, el]) => el.classList.contains('active'));
    for (const [k, el] of Object.entries(screens)) { el.classList.toggle('active', k === state.screen); el.inert = k !== state.screen; }
    renderTop();
    // tiles stagger in after the content is rendered, but not when Back returns from a game / store page
    if (!was || (was[0] !== state.screen && !['page', 'storepage'].includes(was[0]))) { const el = screens[state.screen]; requestAnimationFrame(() => staggerIn(el)); }
  };
  const osReduce = window.matchMedia('(prefers-reduced-motion: reduce)');
  const syncMotion = () => document.documentElement.classList.toggle('reduce-motion', !!state.settings.reduceMotion || osReduce.matches || location.hash.includes('static'));
  osReduce.addEventListener?.('change', () => syncMotion());

  subscribe((keys) => {
    if (keys.has('screen')) syncScreen();
    if (keys.has('overlay')) { if (state.overlay) app.dataset.overlay = state.overlay; else delete app.dataset.overlay; }
    if (keys.has('libVer') || keys.has('storeBadge') || keys.has('fullscreen') || keys.has('notes') || keys.has('friends') || keys.has('downloads') || keys.has('addonDownloads') || keys.has('settings')) renderTop();
    if (keys.has('settings')) { applyTheme(); syncMotion(); syncText(); if (!hs) setUiScale(state.settings.uiScale); }
    if (keys.has('maximized')) renderWin();
  });
  syncScreen(); syncMotion();
  api.getDataNotices().then((ns) => ns.forEach((n, i) => setTimeout(() => toast(t('notice.' + n.kind, { f: n.file })), 600 + i * 3400))).catch(() => {});
  bindBackendEvents();
  bindShopEvents();
  bindFriendsEvents();
  bindMcpEvents();
  bindTrophyEvents();
  bindSteamEvents();
  bindDownloads();
  loadSteamAccounts();
  onGenresUpdated(() => loadGenres());
  // cached genres now; the rest is fetched when the Library opens (on macOS at once: Home lists the games that run here)
  loadGenres({ warm: onMac() });
  loadComponents();
  loadShopSettings();
  loadNotes();
  bindSystemEvents();
  loadDisplay();
  bootAddons();
  loadStore();   // not awaited: the Store tab fills in later

  let typed = null;
  try {
  if (location.hash.length > 1) {   // design-time route (mock UI, or HEX_ROUTE)
    const hs = await import('./hashstate.js');
    typed = hs.applyHash(); hs.replayKeys(); hs.forceNear();
  } else if (settings.view === 'library') set({ screen: 'library' });
  offerAtStart(); renderTop();
  if (!isOnboarded(settings) && isTauri && location.hash.length <= 1) set({ overlay: 'wizard' });   // first launch
  if (typed != null) search.open(typed);
  if (settings.rescanOnStart && isTauri && isOnboarded(settings)) refresh({ silent: true });
  } finally {
  bg.start();   // library, route and focus are in place: the first frame already has the hero
  }
  startPreload();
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
