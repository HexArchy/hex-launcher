// "Shelves from Steam" on the page of Steam: favourites, hidden games and collections of Steam's own library, added to the one of Hex on a press
// (src/steamshelves.rs). The row is there only while Steam has something Hex does not. Steam's files are read when the page opens, never on their own.
import { api } from '../ipc.js';
import { t, plural, numbered, cap } from '../i18n.js';
import { isChild } from '../state.js';
import { askReview } from './ask.js';
import { offerUndo } from '../undo.js';
import { toast } from './toast.js';

const NAMES = 6;
let found = null, busy = false;

export const hasShelves = () => !!found;
export async function lookForShelves() {
  if (isChild()) { found = null; return; }
  try { found = await api.steamShelvesPreview(); } catch { console.warn('the shelves of Steam were not read'); found = null; }
}

const sums = (v) => [v.favorites && t('sh.fav', { n: v.favorites }), v.hidden && t('sh.hid', { n: v.hidden }), v.collections.length && t('sh.coll', { n: v.collections.length })].filter(Boolean);
/** What would be added, a line each. Hidden games are a number and nothing else. */
export function shelfLines(v) {
  const more = v.collections.length - NAMES;
  return [
    ...(v.favorites ? [cap(t('sh.fav', { n: v.favorites }))] : []),
    ...(v.hidden ? [cap(t('sh.hid', { n: v.hidden }))] : []),
    ...v.collections.slice(0, NAMES).map((c) => c.name + ': ' + numbered('u.game', c.games) + (c.partly ? ', ' + t('sh.partly') : '')),
    ...(more > 0 ? ['+ ' + more + ' ' + plural('u.collection', more)] : []),
    ...(v.leftOut ? [t('sh.left', { n: numbered('u.game', v.leftOut) })] : []),
  ];
}

/** `rerender` draws the page again. */
export function shelvesRow(rerender) {
  const load = async () => { await lookForShelves(); rerender(); };
  async function undo() {
    const n = await api.steamShelvesUndo();
    toast(t('sel.undone', { n: numbered('u.game', n) }));
    await load();
  }
  async function run() {
    if (busy || !found) return;
    if (!await askReview({ title: t('sh.ask'), hint: t('sh.only'), text: shelfLines(found).join('\n'), buttons: [[t('se.add'), true]], ready: true })) return;
    busy = true; rerender();
    try {
      const r = await api.steamShelvesTake();
      if (r.games) offerUndo(t('sh.done', { n: numbered('u.game', r.games) }), { run: undo });
    } catch { console.error('the shelves of Steam were not added'); toast(t('sh.fail')); }
    busy = false;
    await load();
  }
  return {
    load,
    rows: () => (found ? [{ key: 'shelves', kind: 'action', label: t('sh.row'), desc: busy ? t('set.d.working') : cap(sums(found).join(', ')), run }] : []),
  };
}
