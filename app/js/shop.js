// Store state glue: load / refresh StoreHome, open a store page, wishlist toggle, external links, background art.
// Every backend call here is allowed to fail: the UI then keeps what it had (or shows "нет данных"), never an error screen.
import { api, onShopChanged, onShopBadge } from './ipc.js';
import { state, set } from './state.js';
import { toast } from './parts/toast.js';
import { play, install } from './actions.js';
import { t } from './i18n.js';
import { askText } from './parts/ask.js';
import { openMenu } from './parts/menu.js';
import { moneyText, setShownCurrency } from './parts/priceline.js';
import { shownCurrency } from './regions.js';

const EMPTY_HOME = { region: 'RU', ratesDate: null, hero: null, badge: false, wishlist: [], free: [], deals: [], steamSignedIn: false, updatedAt: 0, offline: true };

let loading = null, again = null;
/** Fetch StoreHome (the backend answers from disk at once and refreshes in the background). A call while one is in flight
 *  (a wishlist change right after a window-focus reload) gets one more read after it, never the older answer. */
export function loadStore() {
  if (loading) return again || (again = loading.then(() => { again = null; return loadStore(); }));
  loading = api.shopHome()
    .then((home) => set({ store: home, storeBadge: !!home.badge }))
    .catch((e) => { console.error(e); if (!state.store) set({ store: { ...EMPTY_HOME } }); })
    .finally(() => { loading = null; });
  return loading;
}

export async function loadShopSettings() {
  try { set({ shopSettings: await api.shopGetSettings() }); } catch (e) { console.error(e); }
  await loadRates();
  applyShownCurrency();
}

/** CBR rates (RUB per unit): what "show prices in" converts with and the list of currencies it offers. */
export async function loadRates() {
  if (state.shopRates) return state.shopRates;
  try { set({ shopRates: (await api.shopRates()) || null }); } catch (e) { console.error(e); }
  return state.shopRates;
}
const applyShownCurrency = () => setShownCurrency(shownCurrency(state.shopSettings), state.shopRates);

const CIS = ['RU', 'KZ', 'BY', 'AM', 'AZ', 'KG', 'MD', 'TJ', 'TM', 'UZ'];

/** Price sources in effect: the backend fills `active`; before the settings arrive, the region's defaults (plati.ru only in the CIS). */
export function shopSources(s) {
  if (s && s.active) return s.active;
  const r = (s && s.region) || 'RU';
  return { steam: true, gog: true, epic: r !== 'RU' && r !== 'BY', plati: CIS.includes(r) };
}

export async function saveShopSettings(patch) {
  const next = { ...(state.shopSettings || { region: 'RU', hideRiskySellers: true, notifyToast: false }), ...patch };
  try { set({ shopSettings: await api.shopSetSettings(next) }); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  applyShownCurrency();
  // other prices on screen: the store reads its answer again and redraws (a new region also means other prices from Steam, and
  // other default price sources)
  if (patch.region || 'currency' in patch || 'sources' in patch) loadStore();
}

/** Called when the Store tab opens: the badge is "seen". */
export function markSeen() {
  if (state.storeBadge) set({ storeBadge: false });
  api.shopMarkSeen().catch(() => {});
}

export function bindShopEvents() {
  onShopChanged(() => loadStore());
  onShopBadge((b) => { if (state.screen === 'store') return; set({ storeBadge: !!b }); });
  // coming back to the window: re-read ownership and ask the backend for fresh free games / prices (it rate-limits itself)
  let lastFocus = 0;
  const back = () => {
    const now = Date.now();
    if (document.hidden || now - lastFocus < 20000) return;
    lastFocus = now;
    if (state.screen === 'store' || state.screen === 'storepage') { api.shopRefresh(false).catch(() => {}); loadStore(); }
  };
  window.addEventListener('focus', back);
  document.addEventListener('visibilitychange', back);
}

/** Open the store game page for `key` (steam:<appid>); Esc returns to the screen it was opened from. */
export function openStorePage(key, title = null, item = null) {
  const from = state.screen === 'storepage' ? state.storeFrom : state.screen;
  const cover = item && (item.image || item.cover), hero = item && item.hero;
  const art = cover || hero ? { key, cover: cover || hero, hero: hero || cover } : null;
  set({ overlay: null, storePageKey: key, storePageTitle: title, storePageArt: art, storeFrom: from === 'page' ? 'home' : from, screen: 'storepage' });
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

// ---- wishlist import by profile link
const IMPORT_MSG = { ok: null, notSignedIn: 'store.importNoSteam', privateOrEmpty: 'store.importPrivate', badLink: 'store.importBadLink', failed: 'store.importFail' };
/** Ask for a profile link / id / custom URL name and import that public wishlist (no login). */
export async function importProfileLink() {
  const input = await askText({ title: t('store.importLinkTitle'), hint: t('store.importLinkHint'), placeholder: 'steamcommunity.com/id/...', okLabel: t('store.importDo'), kind: 'url' });
  if (!input) return null;
  let r;
  try { r = await api.shopWishlistImportProfile(input); } catch (e) { console.error(e); toast(t('store.importFail')); return null; }
  toast(r.status === 'ok' ? (r.added > 0 ? t('store.importOk', { n: r.added }) : t('store.importNone')) : t(IMPORT_MSG[r.status] || 'store.importFail'));
  if (r.added > 0) loadStore();
  return r;
}

// ---- target price ("Ждать ≤ N")
const TARGET_CUTS = [10, 25, 40, 50];
/** Menu with ready-made targets: a cut below today's price (no typing, works with a gamepad). `item` needs key, and a price or an old target. */
export function openTargetMenu(item, anchor, opts) {
  const now = (item.priceNow || item.price || {}).money;
  const rows = [];
  if (now && now.minor > 0) {
    const seen = new Set();
    for (const cut of TARGET_CUTS) {
      const minor = Math.max(100, Math.round(now.minor * (100 - cut) / 100 / 100) * 100);
      if (minor >= now.minor || seen.has(minor)) continue;
      seen.add(minor);
      rows.push({ label: t('store.targetCut', { price: moneyText({ minor, currency: now.currency }), n: cut }), run: () => setTarget(item, minor) });
    }
  }
  if ((now && now.minor > 0) || item.target) rows.push({ label: t('store.targetCustom'), run: () => customTarget(item, (now && now.currency) || 'RUB') });
  if (item.target) rows.push({ label: t('store.targetClear'), run: () => setTarget(item, null) });
  if (!rows.length) { toast(t('store.targetNoPrice')); return; }
  openMenu(anchor || null, rows, { ...(opts || {}), title: t('store.targetTitle') });
}

/** Type a price (the on-screen keyboard comes up with a gamepad). */
async function customTarget(item, cur) {
  const raw = await askText({ title: t('store.priceTitle'), hint: t('store.priceHint', { cur: cur === 'RUB' ? '₽' : cur }), placeholder: '500', okLabel: t('store.priceOk'), kind: 'number', maxLength: 9 });
  if (!raw) return;
  if (!/^\d*[.,]?\d*$/.test(raw.trim())) { toast(t('store.priceBad')); return; }
  const v = parseFloat(raw.replace(',', '.'));
  if (!(v > 0) || v > 1e6) { toast(t('store.priceBad')); return; }
  setTarget(item, Math.max(100, Math.round(v * 100)));
}

export async function setTarget(item, minor) {
  try { await api.shopWishlistTarget(item.key, minor); } catch (e) { console.error(e); toast(t('toast.saveFail')); return false; }
  toast(minor == null ? t('store.targetCleared') : t('store.targetSet', { price: moneyText({ minor, currency: ((item.priceNow || item.price || {}).money || {}).currency || 'RUB' }) }));
  loadStore();
  return true;
}

/** A store url for any store key (steam:<id> | gog:<slug> | epic:<slug>), or null. */
export function storeUrl(key) {
  const m = /^(steam|gog|epic):([A-Za-z0-9_-]+)$/.exec(key || '');
  if (!m) return null;
  return m[1] === 'steam' ? `https://store.steampowered.com/app/${m[2]}` : m[1] === 'gog' ? `https://www.gog.com/game/${m[2]}` : `https://store.epicgames.com/p/${m[2]}`;
}
export const isSteamKey = (key) => /^steam:\d+$/.test(key || '');
