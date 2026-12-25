// The way to a page of "Guides and maps": the browser of this PC, or the phone while one is connected. The backend (src/gamehelp.rs) knows
// the addresses; from here only the name of a place goes there.
import { api } from './ipc.js';
import { state, gameById } from './state.js';
import { t } from './i18n.js';
import { tlang } from './trophies.js';
import { openMenu } from './parts/menu.js';
import { toast } from './parts/toast.js';

export const SEARCH_HOST = 'duckduckgo.com';

async function go(id, kind, achievement, to, host) {
  if (to === 'browser') toast(t('help.opening', { host }));   // a browser takes its time
  try {
    await api.helpOpen(id, kind, achievement, to, tlang());
    if (to === 'phone') toast(t('help.sent'), 5000);
  } catch (e) { console.error(e); toast(t(to === 'phone' ? 'help.phoneFail' : 'store.openFail')); }
}

/** A phone has the page open, and may know of this game. */
export const phoneFor = (id) => { const g = gameById(id); return state.phoneHere && !!g && !g.hidden; };

/** The choices for one page. `kind` null: the search. */
function ways(id, kind, achievement, host, label, onPhone) {
  return [
    ...(phoneFor(id) ? [{ label: onPhone, run: () => go(id, kind, achievement, 'phone', host) }] : []),
    { label, run: () => go(id, kind, achievement, 'browser', host) },
  ];
}

/** Opens a place at once, or asks where when there is a phone. */
export function openPlace(id, place, anchor) {
  const list = ways(id, place.kind, null, place.host, t('help.here'), t('help.toPhone'));
  if (list.length === 1) list[0].run();
  else openMenu(anchor, list, { title: place.label, align: 'right' });
}

/** Help with one trophy that is not earned yet: what it asks for, `acts` (the pin, or what a hidden one is), and the search (`web`: not for a child). */
export function openTrophyHelp(id, x, anchor, { acts, web }) {
  openMenu(anchor, [...acts, ...(web ? ways(id, null, x.name, SEARCH_HOST, t('help.trophy'), t('help.trophyPhone')) : [])], { title: x.desc ? x.name + '. ' + x.desc : x.name || t('tro.hidden'), full: true });
}
