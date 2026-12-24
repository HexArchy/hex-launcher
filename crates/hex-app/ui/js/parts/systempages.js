// Settings > "System". Until its own pages are here it leads to the old ones. What a module gives and gets: parts/storepages.js.
import { state } from '../state.js';
import { t } from '../i18n.js';
import { updateRows } from './update.js';

export function createSystemPages(s) {
  return {
    pages: {
      system: () => [
        s.nav('language', 'set.cat.language', 'set.cat.languageHint'),
        s.nav('shop', 'set.cat.shop', 'set.cat.shopHint'),
        s.nav('window', 'set.cat.window', 'set.cat.windowHint'),
        s.nav('friends', 'set.cat.friends', 'set.cat.friendsSetHint'),
        s.nav('data', 'set.cat.data', 'set.cat.dataHint'),
        ...updateRows(),
        ...(state.env && state.env.sandboxOff ? [{ key: 'sandbox', kind: 'info', label: t('set.sandboxOff') }] : []),
      ],
    },
  };
}
