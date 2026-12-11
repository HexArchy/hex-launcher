// Store state glue: load / refresh StoreHome, open a store page, wishlist toggle, external links, background art.
// Every backend call here is allowed to fail: the UI then keeps what it had (or shows "нет данных"), never an error screen.
import { api, onShopChanged, onShopBadge } from './ipc.js';
import { state, set } from './state.js';
import { toast } from './parts/toast.js';
import { play, install } from './actions.js';
import { t } from './i18n.js';

const EMPTY_HOME = { region: 'RU', ratesDate: null, hero: null, badge: false, wishlist: [], free: [], deals: [], steamSignedIn: false, updatedAt: 0, offline: true };

let loading = null;
/** Fetch StoreHome (the backend answers from disk at once and refreshes in the background). */
export function loadStore() {
  if (loading) return loading;
  loading = api.shopHome()
    .then((home) => set({ store: home, storeBadge: !!home.badge }))
    .catch((e) => { console.error(e); if (!state.store) set({ store: { ...EMPTY_HOME } }); })
    .finally(() => { loading = null; });
  return loading;
}

export async function loadShopSettings() {
  try { set({ shopSettings: await api.shopGetSettings() }); } catch (e) { console.error(e); }
}

export async function saveShopSettings(patch) {
  const next = { ...(state.shopSettings || { region: 'RU', hideRiskySellers: true, notifyToast: false }), ...patch };
  try { set({ shopSettings: await api.shopSetSettings(next) }); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  if (patch.region) loadStore();
}

/** Called when the Store tab opens: the badge is "seen". */
export function markSeen() {
  if (state.storeBadge) set({ storeBadge: false });
  api.shopMarkSeen().catch(() => {});
}

export function bindShopEvents() {
  onShopChanged(() => loadStore());
  onShopBadge((b) => { if (state.screen === 'store') return; set({ storeBadge: !!b }); });
}

/** Open the store game page for `key` (steam:<appid>); Esc returns to the screen it was opened from. */
export function openStorePage(key, title = null) {
  const from = state.screen === 'storepage' ? state.storeFrom : state.screen;
  set({ overlay: null, storePageKey: key, storePageTitle: title, storeFrom: from === 'page' ? 'home' : from, screen: 'storepage' });
}

export async function openExternal(url) {
  if (!url) return;
  try { await api.shopOpenExternal(url); } catch (e) { console.error(e); toast(t('store.openFail')); }
}

/** Add to / remove from the wishlist; keeps state.store in step so tiles and the page agree without a reload. */
export async function toggleWish(key, title, on) {
  try {
    if (on) { await api.shopWishlistRemove(key); toast(t('store.wishRemoved')); }
    else { await api.shopWishlistAdd(key, title); toast(t('store.wishAdded')); }
  } catch (e) { console.error(e); toast(t('toast.saveFail')); return !!on; }
  loadStore();
  return !on;
}

/** Run Steam wishlist import and say what happened. Returns the backend answer or null. */
export async function importSteamWishlist() {
  let r;
  try { r = await api.shopWishlistImportSteam(); } catch (e) { console.error(e); toast(t('store.importFail')); return null; }
  const msg = r.status === 'ok' ? (r.added > 0 ? t('store.importOk', { n: r.added }) : t('store.importNone'))
    : r.status === 'notSignedIn' ? t('store.importNoSteam') : r.status === 'privateOrEmpty' ? t('store.importPrivate') : t('store.importFail');
  toast(msg);
  if (r.added > 0) loadStore();
  return r;
}

/** Play / install the library game that matches a store item. */
export function openOwned(ownership) {
  if (ownership && ownership.gameId) play(ownership.gameId);
}
export function installOwned(ownership) {
  if (ownership && ownership.gameId) install(ownership.gameId);
}

/** Steam store url for a steam:<appid> key (or null). */
export const steamUrl = (key) => (/^steam:(\d+)$/.test(key || '') ? `https://store.steampowered.com/app/${key.slice(6)}` : null);

// ---- background art of the store screens

/** Set the art behind the store (hero / cover urls of the focused item). */
export function setBackdrop(item) {
  const next = item && (item.hero || item.image) ? { id: item.key || item.id, hero: item.hero || item.image, cover: item.image || item.hero } : null;
  const cur = state.backdrop;
  if ((cur && cur.id) === (next && next.id) && (cur && cur.hero) === (next && next.hero)) return;
  set({ backdrop: next });
}

/** Pseudo game for background.js: it only reads id / hero / cover. */
export function storeBackdrop() {
  const b = state.backdrop;
  return b ? { id: 'store:' + b.id, hero: b.hero, cover: b.cover, heroes: null, logo: null } : null;
}
