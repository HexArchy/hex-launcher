// What the search finds besides settings: the screens of the menu, the tabs of the library and the store, the system menu, and what can be
// done with one game. Each opens the place where it is done; nothing here installs, deletes or switches anything by itself.
// Names are the names of the places (i18n), the words people use for them are in searchwords.js.
import { api } from './ipc.js';
import { state, set, isChild, isReady, hiddenCount, persistView, pageFromOverlay, screenFromOverlay } from './state.js';
import { hiddenWaiting, openHidden, canAllowKid } from './family.js';
import { openWhatPlay, openStats, openTrophies, openStorage, openTemp, openManage, openGameHelp, openGameTrophies } from './open.js';
import { openFriends } from './friends.js';
import { openMedia } from './media.js';
import { openDownloads, canMove } from './downloads.js';
import { openCouch } from './parts/couch.js';
import { openMenu, gameMenuItems } from './parts/menu.js';
import { canManage, canUninstall, troubleMenu } from './actions.js';
import { NOT_A_STORE } from './util.js';
import { canSwitchSteam } from './steam.js';

const adult = () => !isChild();
/** Whether Playnite is on this PC: asked once, when the search opens. */
let playnite = null;
export async function lookForPlaynite() { if (playnite == null && adult()) { playnite = false; const p = await api.detectPlaynite(); playnite = !!(p && p.found); } }
const playniteFound = () => !!playnite;
// Back on the tab leads to the results again
const toTab = (patch, { q = '', id = null } = {}) => screenFromOverlay(patch, { q, id });
const tab = (segment) => async (at) => {
  if (segment === 'hidden' && !(await openHidden())) return;   // they may ask for the PIN first
  toTab({ screen: 'library', segment, libFocusId: null }, at);
  persistView();
};
const library = (at) => toTab({ screen: 'library', libFocusId: null }, at);
const store = (storeTab) => (at) => toTab({ screen: 'store', storeTab }, at);

/** id -> [name, run or { page, key } of the settings, condition, the name of the screen it stands on: the menu, when left out]. */
export const PLACES = {
  library: ['lib.title', library, null, 'set.cat.home'],
  settings: ['set.title', { page: 'menu', key: 'nav-root' }],
  whatplay: ['wp.title', () => openWhatPlay()],
  friends: ['fr.title', () => openFriends(), adult],
  stats: ['set.cat.stats', () => openStats()],
  trophies: ['set.cat.trophies', () => openTrophies(), adult],
  media: ['pl.shots', () => openMedia({ from: null })],
  downloads: ['dl.title', () => openDownloads(), adult],
  storage: ['dsk.title', () => openStorage(), adult],
  temp: ['set.d.clear', () => openTemp(), adult, 'dsk.title'],
  notifications: ['set.cat.notifications', { page: 'menu', key: 'nav-notifications' }, null, 'hint.menu'],
  installed: ['lib.installed', tab('installed'), null, 'lib.title'],
  owned: ['lib.all', tab('all'), () => state.games.some((g) => !g.installed), 'lib.title'],
  favorites: ['lib.favorites', tab('favorites'), null, 'lib.title'],
  hidden: ['lib.hidden', tab('hidden'), () => hiddenCount() > 0 || hiddenWaiting(), 'lib.title'],
  filters: ['lf.title', (at) => { library(at); import('./libfilter.js').then((m) => m.openLibraryFilters(true)).catch((e) => console.error(e)); }, null, 'lib.title'],
  add: ['cg.add', () => { set({ overlay: null }); import('./custom.js').then((m) => m.addGameFlow()).catch((e) => console.error(e)); }, adult, 'lib.title'],
  folder: ['fs.menu', ({ q = '', id = null } = {}) => { import('./views/folderscan.js').then((m) => m.openFolderScan(null, { overlay: 'search', at: { q, id } })).catch((e) => console.error(e)); }, adult, 'lib.title'],
  wishlist: ['store.wishlist', store('wishlist'), adult, 'tab.store'],
  free: ['store.free', store('free'), adult, 'tab.store'],
  deals: ['store.deals', store('deals'), adult, 'tab.store'],
  catalog: ['store.catalog', store('catalog'), adult, 'tab.store'],
  redeem: ['rk.place', (at) => at.pasteKey(), adult, 'rk.placeHint'],
  sleep: ['couch.sleep', () => openCouch('sleep'), null, 'couch.title'],
  shutdown: ['couch.shutdown', () => openCouch('shutdown'), null, 'couch.title'],
  restart: ['couch.restart', () => openCouch('restart'), null, 'couch.title'],
  quit: ['set.cat.quit', () => openCouch(), null, 'couch.title'],
  volume: ['couch.volume', () => openCouch(), null, 'couch.title'],
  output: ['couch.output', () => openCouch(), null, 'couch.title'],
  // a build that updates itself has a row for it
  playnite: ['wz.p.title', () => set({ overlay: 'wizard', wizardMore: 'search' }), () => adult() && playniteFound(), 'set.title'],
  update: ['upd.place', { page: 'system', key: 'about' }, () => adult() && state.updCheck.phase === 'none', 'set.cat.system'],
};

const managed = (key) => (g) => openManage(g.id, key);
const page = (g, at) => pageFromOverlay(g.id, at);
const here = (g) => adult() && isReady(g) && !g.addon;
const files = (g) => here(g) && !g.system && g.source !== 'thirdparty';
/** id -> [name, run(game, where the search returns to), condition(game)]. They open the row of "Manage game" that does it, or its screen. */
export const ACTIONS = {
  install: ['play.install', page, (g) => adult() && !g.installed && !g.system && !g.addon],
  // Hex cannot reach every launcher's own dialog: the rest is on the list of the drives
  uninstall: ['menu.uninstall', (g) => (canUninstall(g) ? openManage(g.id, 'uninstall') : openStorage(null, g.id)), files],
  move: ['dl.move', managed('move'), (g) => files(g) && canMove(g)],
  saves: ['sv.title', (g) => openManage(g.id, 'saves', true), files],
  look: ['ed.title', (g) => openManage(g.id, 'look', true), (g) => adult() && !g.addon],
  mods: ['mods.title', managed('mods'), files],
  opts: ['mg.opts', managed('opts'), (g) => files(g) && g.source !== 'xbox'],
  screen: ['gs.title', managed('disp'), here],
  trouble: ['trb.row', (g) => troubleMenu(g.id), here],
  verify: ['menu.verify', managed('verify'), canManage],
  open: ['menu.folder', managed('folder'), (g) => here(g) && !!g.installDir && !g.away],
  rating: ['my.rating', managed('rating'), (g) => adult() && !g.addon],
  note: ['my.note', managed('note'), (g) => adult() && !g.addon],
  hide: ['menu.hide', managed('hide'), (g) => adult() && !g.addon && !g.hidden],
  status: ['menu.statusColl', (g, at) => openMenu(null, gameMenuItems(g, { page: () => page(g, at) }), { title: g.title }), (g) => !g.addon],
  trophies: ['det.tro', (g) => openGameTrophies(g.id), (g) => here(g) && !NOT_A_STORE.includes(g.source)],
  help: ['help.title', (g) => openGameHelp(g.id), (g) => adult() && !g.addon],
  account: ['sw.row', managed('acc'), (g) => here(g) && g.source === 'steam' && canSwitchSteam()],
  copies: ['cp.join', managed('copies'), (g) => adult() && !g.addon],
  kid: ['fam.allowGame', managed('kid'), canAllowKid],
};
