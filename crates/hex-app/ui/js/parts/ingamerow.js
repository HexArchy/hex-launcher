// Hex's own overlay over a running game (src/overlay/ingame.rs): the page in Settings (four rows, and between them the switch of "How games run", which the counter needs) and the one row in the menu of a game.
// Neither is there without feature('ingame'), and a grown-up sets both, for a child as well.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { state, subscribe, feature, isChild } from '../state.js';
import { toast } from './toast.js';
import { openMenu, openSub } from './menu.js';
import { middleNames } from './glyphs.js';

/** What holds on this PC, once somebody has asked; the search and the page go by it. */
let view = null;
export const ingameView = () => view;
export const askIngame = async () => { if (feature('ingame') && !isChild()) view = await api.ingameView(); };

const CALLS = ['both', 'middle'], CORNERS = ['topLeft', 'topRight', 'bottomLeft', 'bottomRight'];

/** `el(key)`: the row a menu hangs on; `frames()`: the rows of "How games run"; `rerender` draws the page again. */
export function ingamePage(el, rerender, frames = () => []) {
  let busy = false;
  async function save(change) {
    if (busy) return;
    busy = true;
    try { view = await api.ingameSet(change); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    busy = false; rerender();
  }
  const choice = (key, list, now, name) => ({ key, kind: 'action', chev: true, value: t(name + now, middleNames()),
    run: () => openMenu(el(key), list.map((x) => ({ check: x === now, label: t(name + x, middleNames()), run: () => save({ [key]: x }) })), { title: t('ing.' + key) }) });
  return {
    load: async () => { await askIngame(); rerender(); },
    ready: () => !!view || !feature('ingame'),
    rows() {
      const v = view;
      if (!v) return [];
      const rows = [{ key: 'on', kind: 'toggle', on: v.on, desc: t('ing.onHint'), run: () => save({ on: !v.on }) }];
      if (v.on) rows.push({ ...choice('call', CALLS, v.call, 'ing.call.'), desc: t(v.call === 'middle' ? 'ing.callMiddle' : 'ing.callHint') });
      rows.push(...frames());
      // numbers only while frames are read
      if (v.on && v.counter != null) rows.push({ key: 'counter', kind: 'toggle', on: v.counter, desc: t('ing.counterHint'), run: () => save({ counter: !v.counter }) });
      if (v.on && v.counter) rows.push(choice('corner', CORNERS, v.corner, 'ing.corner.'));
      return rows;
    },
  };
}

let known = { id: null, v: null };
async function learn() {
  const id = state.screen === 'page' ? state.pageId : null;
  if (!id || !feature('ingame') || isChild()) return;
  if (known.id !== id) known = { id, v: null };
  try { const v = await api.ingameGame(id); if (known.id === id) known.v = v; } catch (e) { console.error(e); }
}
subscribe((keys) => { if (keys.has('screen') || keys.has('pageId')) learn(); });

async function choose(id, choice) {
  try {
    const v = await api.ingameGameSet(id, choice);
    if (known.id === id) known.v = v;
  } catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

/** The menu's item for this game, or null. */
export function ingameItem(id) {
  const v = known.id === id && !isChild() ? known.v : null;
  if (!v || !v.offered) return null;
  if (v.guarded) return { label: t('ing.game'), desc: t('ing.guarded'), run: () => toast(t('ing.guardedWhy')) };
  const all = t(v.all ? 'ing.allYes' : 'ing.allNo'), now = v.choice == null ? null : v.choice;
  const name = (c) => (c == null ? all : t(c ? 'ing.yes' : 'ing.no'));
  return { label: t('ing.game'), desc: name(now), run: () => openSub([null, true, false].map((c) => ({ label: name(c), check: now === c, run: () => choose(id, c) })), t('ing.game')) };
}
