// The ways through the settings: which page hangs below which, and where a page or a row of an older Hex stands now. The one place to change
// when something moves; the pages themselves are in views/settings.js and its modules, their rows by name in settingsindex.js. No text spells a
// way by hand: it names the page, or takes the way from wayTo(). Check: tests/js/settingsways.test.mjs.
import { t } from './i18n.js';
import { sourceName } from './util.js';

/** The two sections of the first screen: the places to go, and the settings. Every other page hangs below one of them. */
export const TOPS = ['menu', 'root'];
/** Page -> the page above it. A page that is not here is an entry of the settings (root). */
export const PARENT = {
  notifications: 'menu',
  store: 'stores', account: 'store',
  language: 'system', shop: 'system', window: 'system', friends: 'system', data: 'system', region: 'system', start: 'system', backups: 'system', net: 'system',
  restore: 'data', restoreone: 'restore', sync: 'devices', signins: 'devices', profile: 'profiles', streamgames: 'stream', mcplog: 'mcp', mcp: 'addons', phone: 'devices', stream: 'devices',
};
/** Pages about one thing: "store-steam". A page above that is one too is about the same thing. */
const ONE = new Set(['store', 'account']);
/** "store-steam" -> ["store", "steam"]. */
export const split = (page) => { const i = page.indexOf('-'); return i > 0 && ONE.has(page.slice(0, i)) ? [page.slice(0, i), page.slice(i + 1)] : [page, null]; };
export function parentOf(page) {
  if (TOPS.includes(page)) return null;
  const [id, one] = split(page), up = PARENT[id] || 'root';
  return one && ONE.has(up) ? up + '-' + one : up;
}

/** What moved: 'page' or 'page/row' -> [page, row]. */
export const MOVED = {
  library: ['stores', 'lib-now'], launchers: ['stores', null], accounts: ['stores', null], setup: ['root', null], extras: ['store-steam', 'ach'], home: ['pictures', 'nav-home'],
  links: ['devices', null], 'launchers/hidden': ['stores', null], 'launchers/lib-start': ['stores', 'lib-now'], 'launchers/tp': ['stores', 'nav-store-minecraft'], 'links/nav-addons': ['root', 'nav-addons'], 'links/nav-mcp': ['addons', 'nav-mcp'], 'links/steamentry': ['addons', 'steamentry'],
  'root/nav-links': ['root', 'nav-devices'], 'data/bk-sync': ['devices', 'nav-sync'], 'accounts/signins': ['devices', 'nav-signins'], 'extras/signins': ['devices', 'nav-signins'],
  'window/scale': ['screen', 'size'], 'window/text': ['screen', 'size'], 'window/fs': ['screen', 'fs'], 'window/screen': ['screen', 'fs'], 'screen/scale': ['screen', 'size'], 'screen/text': ['screen', 'size'], 'screen/screen': ['screen', 'fs'],
  'gamepad/sounds': ['pictures', 'sounds'], 'gamepad/dead': ['gamepad', 'try'], 'pictures/comp': ['pictures', 'ai'], 'window/contrast': ['screen', 'contrast'], 'window/motion': ['screen', 'motion'], 'window/read': ['screen', 'read'], 'window/edges': ['screen', 'edges'],
  'root/nav-launchers': ['root', 'nav-stores'], 'root/nav-accounts': ['root', 'nav-stores'],
  'accounts/ach': ['store-steam', 'ach'], 'accounts/profile': ['store-steam', 'steam-key'], 'accounts/steam-key': ['store-steam', 'steam-key'], 'extras/profile': ['store-steam', 'steam-key'],
  'root/nav-home': ['pictures', 'nav-home'], 'root/quit': ['menu', null],
  'root/nav-shop': ['system', 'nav-shop'], 'root/nav-friends': ['system', 'nav-friends'], 'root/nav-language': ['system', 'nav-language'], 'root/nav-window': ['system', 'nav-window'], 'root/nav-data': ['system', 'nav-data'],
  'root/update': ['system', 'update'], 'root/about': ['system', 'about'], offer: ['menu', 'offer'],
};

/** The row of one store on the pages there were before each store had its own. */
const STORE_ROW = /^(?:launchers\/l|accounts\/plat|extras\/plat|friends\/p)-(\w+)$/;

/** Where a link leads today, also one that was made for an older order: { page, key }. Without a page it is the menu. */
export function arrive(page, key = null) {
  const to = MOVED[page + '/' + key];
  if (to) return arrive(...to);
  const store = STORE_ROW.exec(page + '/' + key);
  if (store) return { page: 'store-' + store[1], key: null };
  const all = MOVED[page];
  return all ? arrive(all[0], key || all[1]) : { page: page || 'menu', key };
}

const nameOf = (page) => { const [id, one] = split(page); return id === 'store' && one ? sourceName(one) : t('set.cat.' + id); };
/** The names from the settings down to the page: "System, Data and backup". */
export function wayTo(page) { const up = parentOf(page); return (up && !TOPS.includes(up) ? wayTo(up) + ', ' : '') + nameOf(page); }
