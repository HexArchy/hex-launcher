// Choosing several games in the library and changing them in one go. state.sel is null (off) or the Set of chosen ids (replaced on
// every change); the last change can be undone (undo.js).
import { api } from './ipc.js';
import { state, set, gameById, STATUSES } from './state.js';
import { t, plural } from './i18n.js';
import { toast } from './parts/toast.js';
import { offerUndo } from './undo.js';
import { openMenu, openSub } from './parts/menu.js';
import { askText } from './parts/ask.js';

export const selecting = () => !!state.sel;
/** Tiles of addons have no user state behind them. */
export const canSelect = (g) => !!g && !g.addon;

export function startSelect(id = null) {
  const ae = document.activeElement;
  if (ae && ae !== document.body) ae.blur();   // the header buttons change: none of the old ones keeps the focus
  set({ sel: new Set(id ? [id] : []) });
}
export function stopSelect() {
  if (!state.sel) return;
  const ae = document.activeElement;
  if (ae && ae !== document.body) ae.blur();
  set({ sel: null });
}

export function toggleSelect(id) {
  if (!canSelect(gameById(id))) { toast(t('sel.addon')); return; }
  const next = new Set(state.sel || []);
  if (!next.delete(id)) next.add(id);
  set({ sel: next });
}
/** Adds a stretch of the list (Shift + click). */
export function addToSelection(games) { set({ sel: new Set([...(state.sel || []), ...games.filter(canSelect).map((g) => g.id)]) }); }
export function setSelection(ids) { set({ sel: new Set(ids) }); }

export const countText = (n) => `${n} ${plural('u.game', n)}`;

let busy = false;
async function run(change, text) {
  if (busy) return;
  busy = true;
  try {
    const r = await api.updateGames([...state.sel], change);
    stopSelect();
    offerUndo(text(countText(r.count)), { token: r.token });
  } catch (e) { console.error(e); toast(t(/name taken/.test(String(e)) ? 'sc.taken' : /too many coll/.test(String(e)) ? 'sc.tooMany' : 'toast.collFail')); }
  finally { busy = false; }
}

/** The actions for the chosen games. `o`: the menu's position options, `anchor`: what it hangs on. */
export function selectMenu(anchor, o = {}) {
  const games = [...(state.sel || [])].map(gameById).filter(Boolean);
  if (!games.length) { toast(t('sel.none')); return; }
  const all = (f) => games.every(f), fav = all((g) => g.favorite), hidden = all((g) => g.hidden);
  openMenu(anchor, [
    { label: t('sel.coll'), run: () => openSub(collections(all), t('sel.collTitle')) },
    { label: t('sel.status'), run: () => openSub([...STATUSES, null].map((s) => ({ label: t('st.' + (s || 'none')), check: all((g) => (g.status || null) === s), run: () => run({ kind: 'status', status: s }, (n) => t(s ? 'sel.didStatus' : 'sel.didNoStatus', { n, s: s && t('st.' + s) })) })), t('menu.status')) },
    { label: t(fav ? 'menu.unfav' : 'menu.fav'), run: () => run({ kind: 'favorite', on: !fav }, (n) => t(fav ? 'sel.didUnfav' : 'sel.didFav', { n })) },
    { label: t(hidden ? 'menu.show' : 'menu.hide'), run: () => run({ kind: 'hidden', on: !hidden }, (n) => t(hidden ? 'sel.didShow' : 'sel.didHide', { n })) },
  ], { title: countText(games.length), ...o });
}

function collections(all) {
  const put = (name, on) => run({ kind: 'collection', name, on }, (n) => t(on ? 'sel.didAdd' : 'sel.didDel', { n, c: name }));
  return [...state.collections.map((c) => { const on = all((g) => (g.collections || []).includes(c)); return { label: c, check: on, run: () => put(c, !on) }; }),
    { label: t('coll.new'), run: async () => {
      const name = await askText({ title: t('coll.newTitle'), hint: t('coll.newHint'), placeholder: t('coll.placeholder'), okLabel: t('coll.create'), maxLength: 40 });
      if (name) put(name, true);
    } }];
}
