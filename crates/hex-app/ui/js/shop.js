// Store state glue: StoreHome loading, store page, wishlist, external links, backdrop.
// Backend calls may fail: the UI keeps what it had, never an error screen.
import { api, onBackendEvent, onShopChanged, onShopBadge, onShopTargetHit } from './ipc.js';
import { state, set, isChild } from './state.js';
import { onNetworkBack, answersAgain } from './offline.js';
import { toast } from './parts/toast.js';
import { offerUndo } from './undo.js';
import { t } from './i18n.js';
import { askText } from './parts/ask.js';
import { openMenu } from './parts/menu.js';
import { moneyText, setShownCurrency } from './parts/priceline.js';
import { shownCurrency } from './regions.js';

const EMPTY_HOME = { region: 'RU', ratesDate: null, hero: null, badge: false, wishlist: [], free: [], deals: [], steamSignedIn: false, updatedAt: 0, offline: true, lost: true };   // lost: nothing could be read, so an empty wishlist says nothing

let loading = null, again = null, lastHome = '';
/** Fetch StoreHome (served from disk, refreshed in the background). A call during a fetch gets one more read after it, never the older answer. */
export function loadStore() {
  if (loading) return again || (again = loading.then(() => { again = null; return loadStore(); }));
  loading = api.shopHome()
    .then((home) => {
      // a refresh that brought nothing new does not rebuild the screen
      const sig = JSON.stringify(home);
      if (state.store && sig === lastHome) { set({ storeBadge: !!home.badge }); return; }
      lastHome = sig;
      const back = state.store && state.store.offline && !home.offline;
      set({ store: home, storeBadge: !!home.badge });
      if (back) answersAgain();
    })
    .catch((e) => { console.error(e); if (!state.store) set({ store: { ...EMPTY_HOME } }); })
    .finally(() => { loading = null; });
  return loading;
}

export async function loadShopSettings() {
  try {
    const s = await api.shopGetSettings(), src = (s && s.sources) || {};
    set({ shopSettings: s });
    // an older Hex could switch the Steam price off; there is no switch for it any more, so it must not stay off
    if (src.steam === false && !isChild()) set({ shopSettings: await api.shopSetSettings({ ...s, sources: { ...src, steam: true } }) });
  } catch (e) { console.error(e); }
  await loadRates();
  applyShownCurrency();
}

/** CBR rates (RUB per unit), used to convert prices. */
export async function loadRates() {
  if (state.shopRates) return state.shopRates;
  try { set({ shopRates: (await api.shopRates()) || null }); } catch (e) { console.error(e); }
  return state.shopRates;
}
const applyShownCurrency = () => setShownCurrency(shownCurrency(state.shopSettings), state.shopRates);

const CIS = ['RU', 'KZ', 'BY', 'AM', 'AZ', 'KG', 'MD', 'TJ', 'TM', 'UZ'];

/** Price sources in effect; before the settings arrive, the region's defaults (plati.ru only in the CIS). */
export function shopSources(s) {
  if (s && s.active) return s.active;
  const r = (s && s.region) || 'RU';
  return { steam: true, gog: true, epic: r !== 'RU' && r !== 'BY', plati: CIS.includes(r) };
}

export async function saveShopSettings(patch) {
  const next = { ...(state.shopSettings || { region: 'RU', hideRiskySellers: true, notifyToast: false }), ...patch };
  try { set({ shopSettings: await api.shopSetSettings(next) }); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  applyShownCurrency();
  // a new region, currency or source changes the prices on screen
  if (patch.region || 'currency' in patch || 'sources' in patch) loadStore();
}

/** The Store tab opened: the badge counts as seen. */
export function markSeen() {
  if (state.storeBadge) set({ storeBadge: false });
  api.shopMarkSeen().catch(() => {});
}

// games bought on a store's site
// asked fresh: state.accounts is only filled once Settings were opened
const accountOf = async (source) => (isChild() ? null : ((await api.getAccounts()) || []).find((a) => a.source === source));
const boughtFns = new Set();
/** `fn` runs when an account has new games after a visit to its store. */
export const onBought = (fn) => { boughtFns.add(fn); };
let bought = null;   // nothing of it before the first visit to a store
const watchBought = async () => bought || (bought = (await import('./shopback.js')).watchStores({
  ready: async (s) => { const a = state.offline ? null : await accountOf(s); return !!a && a.state === 'signedIn' && (!a.error || a.error === 'network') ? { had: a.ownedCount } : null; },
  seen: () => !document.hidden,
  sync: async (s, { had }) => { const a = await api.syncAccount(s); return !!a && !a.error && a.ownedCount !== had; },   // the card itself comes as an event
  found: () => { loadStore(); boughtFns.forEach((fn) => fn()); },
}));

const lateFns = new Set();
/** `fn(key)` runs when shops that were too slow for the page of this key have answered: what they said is on disk. */
export const onLateShops = (fn) => { lateFns.add(fn); };

export function bindShopEvents() {
  onShopChanged((c) => {
    if (c && c.what === 'page') lateFns.forEach((fn) => fn(c.key));
    else if (c && c.what === 'rates') api.shopRates().then((r) => { if (r) { set({ shopRates: r }); applyShownCurrency(); } }).catch((e) => console.error(e));
    else loadStore();
  });
  onShopTargetHit((hits) => {
    const d = (hits || [])[0];
    if (d) toast(d.to.minor === 0 ? t('store.wishFree', { title: d.title }) : t('store.targetHit', { title: d.title, price: moneyText(d.to) }));
  });
  onShopBadge((b) => { if (state.screen === 'store') return; set({ storeBadge: !!b }); });
  // on window focus re-read ownership and ask for fresh prices (the backend rate-limits itself)
  let lastFocus = 0;
  const back = () => {
    const now = Date.now();
    if (bought && !document.hidden) bought.back();
    if (document.hidden || now - lastFocus < 20000) return;
    lastFocus = now;
    if (state.screen === 'store' || state.screen === 'storepage') { api.shopRefresh(false).catch(() => {}); loadStore(); }
  };
  window.addEventListener('focus', back);
  document.addEventListener('visibilitychange', back);
  const again = () => { lastFocus = 0; back(); };
  onBackendEvent('system-woke', again);   // the network is there again
  onNetworkBack(again);
}

/** Open the store page for `key`; Esc returns to the screen it was opened from. */
export function openStorePage(key, title = null, item = null, at = null) {
  const from = state.screen === 'storepage' ? state.storeFrom : state.screen;
  const cover = item && (item.image || item.cover), hero = item && item.hero;
  const art = item ? { key, cover: cover || hero, hero: hero || cover, item } : null;
  set({ ...(at ? { pageOver: { overlay: state.overlay, at } } : {}), overlay: null, storePageKey: key, storePageTitle: title, storePageArt: art, storeFrom: from === 'page' ? 'home' : from, screen: 'storepage' });
}

let lastOpened = '', openedAt = 0;
export async function openExternal(url) {
  // a browser takes its time: say so at once, and take a second press for the same one
  if (!url || (url === lastOpened && performance.now() - openedAt < 2000)) return;
  lastOpened = url; openedAt = performance.now();
  try { toast(t('help.opening', { host: new URL(url).hostname.replace(/^www\./, '') })); } catch { /* the backend says what is wrong with it */ }
  try { await api.shopOpenExternal(url); (await watchBought()).opened(url); } catch (e) { console.error(e); lastOpened = ''; toast(t('store.openFail')); }
}

/** Add to or remove from the wishlist. Returns the new on/off state. Removing can be undone: the game comes back with its `target` (Money),
 *  then `onback(target)` tells the screen. */
export async function toggleWish(key, title, on, { target = null, onback = null } = {}) {
  target = target || (((state.store && state.store.wishlist) || []).find((w) => w.key === key) || {}).target || null;   // a tile of the deals or the catalogue does not know it
  try {
    if (on) { await api.shopWishlistRemove(key); offerUndo(t('store.wishRemoved'), { run: () => wishBack(key, title, target, onback) }); }
    else { await api.shopWishlistAdd(key, title); toast(t('store.wishAdded')); }
  } catch (e) { console.error(e); toast(t('toast.saveFail')); return !!on; }
  loadStore();
  return !on;
}

async function wishBack(key, title, target, onback) {
  await api.shopWishlistAdd(key, title);
  if (target) {
    try { await api.shopWishlistTarget(key, target.minor); } catch (e) { console.error(e); toast(t('toast.saveFail')); target = null; }   // the game is back all the same
  }
  loadStore();
  if (onback) onback(target);
}

/** Import the Steam wishlist and toast the result. Returns the backend answer or null. */
export async function importSteamWishlist() {
  let r;
  try { r = await api.shopWishlistImportSteam(); } catch (e) { console.error(e); toast(t('store.importFail')); return null; }
  const msg = r.status === 'ok' ? (r.added > 0 ? t('store.importOk', { n: r.added }) : t('store.importNone'))
    : r.status === 'notSignedIn' ? t('store.importNoSteam') : r.status === 'privateOrEmpty' ? t('store.importPrivate') : t('store.importFail');
  toast(msg);
  if (r.added > 0) loadStore();
  return r;
}

/** Steam store url for a steam:<appid> key, or null. */
export const steamUrl = (key) => (/^steam:(\d+)$/.test(key || '') ? `https://store.steampowered.com/app/${key.slice(6)}` : null);

/** Set the art behind the store from the focused item. */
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

const IMPORT_MSG = { ok: null, notSignedIn: 'store.importNoSteam', privateOrEmpty: 'store.importPrivate', badLink: 'store.importBadLink', failed: 'store.importFail' };
/** Ask for a profile link, id or custom URL name and import that public wishlist. */
export async function importProfileLink() {
  const input = await askText({ title: t('store.importLinkTitle'), hint: t('store.importLinkHint'), placeholder: 'steamcommunity.com/id/...', okLabel: t('store.importDo'), kind: 'url' });
  if (!input) return null;
  let r;
  try { r = await api.shopWishlistImportProfile(input); } catch (e) { console.error(e); toast(t('store.importFail')); return null; }
  toast(r.status === 'ok' ? (r.added > 0 ? t('store.importOk', { n: r.added }) : t('store.importNone')) : t(IMPORT_MSG[r.status] || 'store.importFail'));
  if (r.added > 0) loadStore();
  return r;
}

const TARGET_CUTS = [10, 25, 40, 50];
/** Menu of ready-made targets (a cut below today's price) so a gamepad needs no typing. `onset(target)` gets the new one as Money, or null when it was taken away. */
export function openTargetMenu(item, anchor, onset = () => {}) {
  const now = (item.priceNow || item.price || {}).money;
  const rows = [];
  if (now && now.minor > 0) {
    const seen = new Set();
    for (const cut of TARGET_CUTS) {
      const minor = Math.max(100, Math.round(now.minor * (100 - cut) / 100 / 100) * 100);
      if (minor >= now.minor || seen.has(minor)) continue;
      seen.add(minor);
      rows.push({ label: t('store.targetCut', { price: moneyText({ minor, currency: now.currency }), n: cut }), run: () => setTarget(item, minor, onset) });
    }
  }
  if ((now && now.minor > 0) || item.target) rows.push({ label: t('store.targetCustom'), run: () => customTarget(item, (now && now.currency) || 'RUB', onset) });
  if (item.target) rows.push({ label: t('store.targetClear'), run: () => setTarget(item, null, onset) });
  if (!rows.length) { toast(t('store.targetNoPrice')); return; }
  openMenu(anchor || null, rows, { title: t('store.targetTitle') });
}

async function customTarget(item, cur, onset) {
  const raw = await askText({ title: t('store.targetTitle'), hint: t('store.priceHint', { cur: cur === 'RUB' ? '₽' : cur }), placeholder: '500', okLabel: t('store.priceOk'), kind: 'number', maxLength: 9 });
  if (!raw) return;
  if (!/^\d*[.,]?\d*$/.test(raw.trim())) { toast(t('store.priceBad')); return; }
  const v = parseFloat(raw.replace(',', '.'));
  if (!(v > 0) || v > 1e6) { toast(t('store.priceBad')); return; }
  setTarget(item, Math.max(100, Math.round(v * 100)), onset);
}

async function setTarget(item, minor, onset) {
  let kept;
  try { kept = await api.shopWishlistTarget(item.key, minor); } catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  const target = minor == null ? null : kept || { minor, currency: ((item.priceNow || item.price || {}).money || {}).currency || 'RUB' };
  toast(target ? t('store.targetSet', { price: moneyText(target) }) : t('store.targetCleared'));
  loadStore();
  onset(target);
}

/** Store url for a steam:, gog: or epic: key, or null. */
export function storeUrl(key) {
  const m = /^(steam|gog|epic):([A-Za-z0-9_-]+)$/.exec(key || '');
  if (!m) return null;
  return m[1] === 'steam' ? `https://store.steampowered.com/app/${m[2]}` : m[1] === 'gog' ? `https://www.gog.com/game/${m[2]}` : `https://store.epicgames.com/p/${m[2]}`;
}
export const isSteamKey = (key) => /^steam:\d+$/.test(key || '');
