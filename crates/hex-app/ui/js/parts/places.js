// The tiles on top of the menu (Settings root): the screens that are not settings. Each opens its screen with 'settings' as the way back,
// and Back lands on the same tile (key nav-<id>). A new screen of the launcher gets a tile here, not a row among the settings.
import { t } from '../i18n.js';
import { state, set, isChild } from '../state.js';
import { patchSettings } from '../actions.js';
import { openFriends } from '../friends.js';
import { openDownloads, topDownloads } from '../downloads.js';
import { openMedia } from '../media.js';
import { openMenu } from './menu.js';
import { openStats, openStorage, openTrophies, openWhatPlay } from '../open.js';

/** `openNotes`: notifications are a page of Settings itself. */
export function placeTiles(openNotes) {
  const tile = (id, icon, label, run, n = 0) => ({ key: 'nav-' + id, kind: 'tile', icon, label, value: n ? String(n) : '', run });
  if (isChild()) return [tile('whatplay', 'play', t('wp.title'), () => openWhatPlay('settings')), tile('stats', 'bars', t('set.cat.stats'), () => openStats('settings')), tile('media', 'picture', t('pl.shots'), () => openMedia()), tile('notifications', 'bell', t('set.cat.notifications'), openNotes, state.notes.unread)];
  return [
    tile('whatplay', 'play', t('wp.title'), () => openWhatPlay('settings')),
    tile('friends-list', 'friends', t('fr.title'), () => openFriends('settings'), state.friends.enabled ? state.friends.inGame : 0),
    tile('stats', 'bars', t('set.cat.stats'), () => openStats('settings')),
    tile('trophies', 'trophy', t('set.cat.trophies'), () => openTrophies('settings')),
    tile('media', 'picture', t('pl.shots'), () => openMedia()),
    tile('downloads', 'download', t('dl.title'), () => openDownloads(), topDownloads().n),
    tile('storage', 'disk', t('dsk.title'), () => openStorage('settings')),
    tile('notifications', 'bell', t('set.cat.notifications'), openNotes, state.notes.unread),
  ];
}

// ---- the steps the first start left out: one quiet row, until all their pages were seen or it is turned down. settings.setupOffer: '' | 'new' | 'seen'
/** The dot on the gear: only from the next start on, and only until the menu was opened once. While it is there the gear leads to this row. */
let dot = false;
export const offerAtStart = () => { dot = state.settings.setupOffer === 'new' && !isChild(); };
export const offerDot = () => dot && state.settings.setupOffer === 'new';

export function offerSeen() { if (state.settings.setupOffer === 'new' && !isChild()) patchSettings({ setupOffer: 'seen' }); }

export function offerRows(anchor) {
  if (!state.settings.setupOffer || isChild()) return [];
  const run = () => set({ wizardMore: true, overlay: 'wizard' });
  const more = () => openMenu(anchor(), [{ label: t('so.title'), run }, { label: t('so.never'), run: () => patchSettings({ setupOffer: '' }) }], { title: t('so.title'), align: 'right' });
  return [{ key: 'offer', kind: 'action', label: t('so.title'), desc: t('so.hint'), run, more }];
}
