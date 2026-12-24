// The ways through the settings: which page hangs below which, and where a page or a row of an older Hex stands now. The one place to change
// when something moves; the pages themselves are in views/settings.js, their rows by name in settingsindex.js. No text spells a way by hand:
// it names the page, or takes the way from wayTo(). Check: tests/js/settingsways.test.mjs.
import { t } from './i18n.js';

/** Page -> the page above it. A page that is not here hangs in the menu. */
export const PARENT = { restore: 'data', restoreone: 'restore', sync: 'devices', signins: 'devices', profile: 'profiles', streamgames: 'stream', mcplog: 'mcp', mcp: 'addons', phone: 'devices', stream: 'devices' };

/** What moved: 'page' or 'page/row' -> [page, row]. The page `root` is the menu. */
export const MOVED = {
  library: ['launchers', 'lib-now'], setup: ['data', 'nav-setup'], extras: ['accounts', 'ach'],
  links: ['devices', null], 'launchers/hidden': ['launchers', null], 'links/nav-addons': ['root', 'nav-addons'], 'links/nav-mcp': ['addons', 'nav-mcp'], 'links/steamentry': ['addons', 'steamentry'],
  'root/nav-links': ['root', 'nav-devices'], 'data/bk-sync': ['devices', 'nav-sync'], 'accounts/signins': ['devices', 'nav-signins'], 'extras/signins': ['devices', 'nav-signins'],
  'window/scale': ['screen', 'scale'], 'window/text': ['screen', 'text'], 'window/contrast': ['screen', 'contrast'], 'window/motion': ['screen', 'motion'], 'window/read': ['screen', 'read'], 'window/edges': ['screen', 'edges'],
};

/** Where a link leads today, also one that was made for an older order: { page, key }. */
export function arrive(page, key = null) {
  const to = MOVED[page + '/' + key];
  if (to) return arrive(...to);
  const all = MOVED[page];
  return all ? arrive(all[0], key || all[1]) : { page: page === 'root' ? null : page, key };
}

/** The names from the menu down to the page: "Data and backup, Sync between PCs". */
export const wayTo = (page) => (PARENT[page] ? wayTo(PARENT[page]) + ', ' : '') + t('set.cat.' + page);
