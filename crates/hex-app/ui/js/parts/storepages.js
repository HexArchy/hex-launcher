// Settings > "Launchers and accounts". Until the pages of the stores are here it leads to the two old pages.
/**
 * What a module of pages gives to views/settings.js:
 *   pages: { id: (arg) => rows }, load: { id: async (arg) => false when it failed }, blank: { id: () => true while nothing true can be said },
 *   title: (id, arg) => the name of a page that has none in the dictionary ("set.cat.<id>"), gone: (id, arg) => true when what it shows is no more.
 * A page about one thing is "store-steam": id "store", arg "steam". Where it hangs stands in js/ways.js, the names of its rows in js/settingsindex.js.
 * `s`: { rl, nav, show(page), back(), rerender(), current() the open page with its arg, read(page) again, confirm(anchor, title, label, run), data, partRow, part }.
 */
export function createStorePages(s) {
  return {
    pages: { stores: () => [s.nav('launchers', 'set.cat.launchers', 'set.cat.launchersHint'), s.nav('accounts', 'set.cat.accounts', 'set.cat.accountsHint')] },
  };
}
