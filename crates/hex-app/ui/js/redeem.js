// A key of a game, typed or pasted into the search: one line "Redeem this key", then the stores. Hex copies the key and opens the store's own
// place for it; the user pastes and confirms there.
// A key is worth money. It stays in the field and the clipboard: no request, no log, no search history, no report to the phone, no argument of a
// command (redeem_open gets the store only).
import { keyOf } from './keyshape.js';
import { api } from './ipc.js';
import { launcherInfo } from './state.js';
import { t } from './i18n.js';
import { sourceShort } from './util.js';
import { openMenu } from './parts/menu.js';
import { toast } from './parts/toast.js';

// The shape says who is likely, never who it is: the stores do not publish their shapes. So it only sorts.
const STORES = ['steam', 'epic', 'gog', 'ea', 'ubisoft', 'xbox', 'battlenet', 'rockstar', 'riot'];
export function storesFor(key) {
  const g = key.split('-').map((x) => x.length), all = (n) => g.length > 1 && g.every((x) => x === n);
  const first = all(5) ? (g.length === 3 ? ['steam'] : g.length === 5 ? ['xbox', 'steam'] : ['epic', 'steam']) : all(4) ? ['ea', 'ubisoft', 'rockstar'] : g[0] === 3 ? ['ubisoft'] : g.length === 1 ? ['gog'] : [];
  const here = (s) => s !== 'ubisoft' || !!(launcherInfo(s) || {}).installed;   // no page of its own: only its program takes keys
  return [...first, ...STORES.filter((s) => !first.includes(s))].filter(here);
}

async function go(store, key) {
  try { await navigator.clipboard.writeText(key); } catch { toast(t('rk.noCopy')); return; }
  try { await api.redeemOpen(store); toast(t('rk.copied', { s: sourceShort(store) }), 7000); } catch { toast(t('rk.noOpen', { s: sourceShort(store) }), 6000); }
}

/** The line for the list of settings in the search: [] or one. It never carries the key. */
export function redeemRow(text, anchor) {
  const key = keyOf(text);
  if (!key) return [];
  const run = () => openMenu(anchor(), storesFor(key).map((s) => ({ label: sourceShort(s), run: () => go(s, key) })), { title: t('rk.where') });
  return [{ page: 'redeem', key: 'key', label: t('rk.row'), where: t('rk.hint'), run }];
}
