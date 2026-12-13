// Wide store tile (Steam banner shape): art always fills the tile (cover), title, price line, owned mark.
import { h, ico } from '../dom.js';
import { imgUrl, api } from '../ipc.js';
import { t } from '../i18n.js';
import { priceLine, dateYearText } from './priceline.js';
import { trimTile } from '../views/grid.js';
import { isDead, markDead, clearDead, isReady } from './artcache.js';
import { gameById } from '../state.js';

const STEAM_ASSET = /^(https:\/\/[^/]+\/store_item_assets\/steam\/apps\/(\d+)\/)([^/?]+)/;
const HASHED = /^[0-9a-f]{32,}$/i;
/**
 * What to try for a tile's art, in order: the given pictures first (real addresses from the store), then, for a Steam app, the guessed standard
 * names (capsule_616x353 -> header -> header_capsule -> library_hero, cropped to fill -> page background) and the long-standing /steam/apps/<id>/ paths.
 * Guesses come after everything that was given, so a hashed address that works is never delayed by a plain one that 404s.
 */
export function artChain(...srcs) {
  const out = [];
  const add = (u) => { if (u && !out.includes(u)) out.push(u); };
  const apps = [];
  for (const s of srcs.flat()) {
    const m = typeof s === 'string' && STEAM_ASSET.exec(s);
    const hashed = m && HASHED.test(m[3]);
    // a plain header.jpg gets the logo capsule first (some headers are only murky scenery); the header stays as the next try
    if (m && !hashed && /\/header\.jpg(\?|$)/.test(s)) add(m[1] + 'capsule_616x353.jpg');
    add(s);
    if (m && !apps.some((a) => a[2] === m[2])) apps.push(m);
  }
  for (const m of apps) {
    ['header.jpg', 'header_capsule.jpg', 'capsule_616x353.jpg', 'library_hero.jpg', 'page_bg_generated_v6b.jpg'].forEach((f) => add(m[1] + f));
    // newer apps keep their art in a hashed folder: the plain names above 404 there, the long-standing /steam/apps/<id>/ path still answers for older ones
    ['header.jpg', 'capsule_616x353.jpg', 'library_hero.jpg'].forEach((f) => add(`https://cdn.akamai.steamstatic.com/steam/apps/${m[2]}/${f}`));
  }
  return out;
}

/** The pictures of a store item (StoreItem / free game / wishlist row): its own, then the Steam asset chain of its key. */
export function itemArt(item) {
  const id = item && typeof item.key === 'string' && /^steam:\d+$/.test(item.key) ? item.key.slice(6) : null;
  const base = id ? `https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/${id}/header.jpg` : null;
  // an owned game the store has no picture for (an Epic page in "recently viewed"): the art the library already has on disk
  const g = item && item.ownership && item.ownership.gameId ? gameById(item.ownership.gameId) : null;
  const lib = g ? [g.hero || (g.heroes && g.heroes[0] && g.heroes[0].path), g.cover] : [];
  return artChain(item ? [item.image, item.hero, ...lib] : [], base);
}

/** A tile without a picture (yet, or ever): the title on a calm grey gradient with a faint initial. The angle comes from the title, so neighbours differ a little. */
export function placeholder(title) {
  const s = String(title || '');
  let n = 0;
  for (let i = 0; i < s.length; i++) n = (n * 31 + s.charCodeAt(i)) >>> 0;
  const ph = h('span', { class: 'ph gen', 'aria-hidden': 'true' }, h('span', null, s));
  ph.dataset.i = (s.match(/[\p{L}\p{N}]/u) || [''])[0].toUpperCase();
  ph.style.setProperty('--ph-a', (120 + (n % 5) * 18) + 'deg');
  return ph;
}

/** The addresses a tile will try, in order (dead ones last): what `fillStoreFace` loads, and what the warm-up fetches ahead of time. */
export function storeArtUrls(src) {
  const all = artChain(src).map(imgUrl).filter(Boolean);
  // a failure is often only a throttled burst (a game page loads two dozen tiles at once): a dead address is still tried, last
  return all.filter((u) => !isDead(u)).concat(all.filter(isDead));
}

/**
 * Fill `face` with the art (a url / data uri, or a list of them tried in order). The generated placeholder is there from the first moment and
 * goes away when a picture has really loaded, so a tile is never an empty box - not while the chain is still being tried, not when it fails.
 */
export function fillStoreFace(face, src, title, { fit = false, lookup: canLook = true } = {}) {
  const tok = face._fill = {};
  face.textContent = '';
  face.classList.remove('fit', 'loaded');
  let urls = storeArtUrls(src);
  const ph = placeholder(title);
  face.append(ph);
  let i = 0, retried = false, again = false, looked = false;
  // the last resort: art of the same title from another store (Steam, via the store search), once per tile
  const lookup = () => {
    if (looked || !title || !canLook) return false;
    looked = true;
    lookupArt(title).then((alt) => {
      if (face._fill !== tok || !face.isConnected || !alt) return;
      const more = storeArtUrls(alt).filter((u) => !urls.includes(u));
      if (!more.length) return;
      urls = urls.concat(more); i = urls.length - more.length; retried = false; tryNext();
    });
    return true;
  };
  const tryNext = () => {
    const url = urls[i];
    const warm = isReady(url);   // already decoded by the warm-up: no lazy wait, no fade
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: warm ? 'eager' : 'lazy' });
    img.addEventListener('error', () => {
      if (face._fill !== tok) return;
      face.querySelectorAll('img').forEach((x) => x.remove());
      face.classList.remove('fit');
      // one retry of the same picture (a dropped or throttled request), then the next one in the chain
      if (!retried && i === 0) { retried = true; setTimeout(() => { if (face._fill === tok && face.isConnected) tryNext(); }, 600); return; }
      retried = false;
      markDead(url);
      if (++i < urls.length) { tryNext(); return; }
      if (lookup()) return;
      // everything failed: the placeholder stays; one more go at the whole chain a little later, while the tile is still on screen
      if (!again && navigator.onLine !== false) {
        again = true;
        setTimeout(() => { if (face._fill !== tok || !face.isConnected) return; i = 0; urls.forEach(clearDead); tryNext(); }, 8000);
      }
    }, { once: true });
    img.addEventListener('load', () => {
      if (face._fill !== tok) return;
      clearDead(url);
      const ar = img.naturalWidth / Math.max(1, img.naturalHeight);
      if (img.naturalWidth < 16 || img.naturalHeight < 16) { img.dispatchEvent(new Event('error')); return; }
      if (fit && i === 0 && (ar < 1.7 || ar > 2.8)) {   // not banner-shaped: show it whole over its own blurred copy (fallback art just fills the tile)
        face.classList.add('fit');
        const bg = h('img', { class: 'fit-bg', alt: '', draggable: 'false', 'aria-hidden': 'true' });
        bg.src = url;
        face.insertBefore(bg, img);
      }
      if (!warm) img.classList.add('fade-in');
      face.classList.add('loaded');
      ph.remove();
    }, { once: true });
    img.src = url;
    face.append(img);
  };
  if (urls.length) tryNext(); else lookup();
  return face;
}

/** Banner-shaped art with the focus ring and the owned mark; the wrapper scales on focus, the face clips the art. */
export function storeArt(src, title, { ring = true, owned = false, lookup = true } = {}) {
  const face = fillStoreFace(h('span', { class: 'sface' }), src, title, { lookup });
  return h('span', { class: 'sfwrap' }, face, ring ? h('span', { class: 'sring' }) : null,
    owned ? h('span', { class: 'sown', title: t('store.owned') }, ico('check')) : null);
}

/**
 * One tile. `item` is a StoreItem; `price` overrides item.price (a wishlist item's priceNow), `badge` is an optional short text
 * (verdict, end date) shown under the price. Returns the <button>; `dataset.key` = item.key.
 */
export function createStoreCard(item, { price, badge, soon } = {}) {
  const owned = !!(item.ownership && item.ownership.owned);
  const shownPrice = price !== undefined ? price : item.price;
  // not out yet and no price: say when (or "soon") instead of "no price in your region"
  if (!soon && !shownPrice && !item.free && item.comingSoon) soon = item.releaseAt ? t('cat.soonDate', { date: dateYearText(item.releaseAt) }) : t('sp.soon');
  const meta = h('span', { class: 'smeta' }, owned ? h('span', { class: 'sowned' }, t('store.owned'))
    : soon ? h('span', { class: 'sowned' }, soon) : priceLine(shownPrice, { free: item.free, soon: !!item.comingSoon }));
  const card = h('button', { class: 'scard' + (owned ? ' owned' : ''), type: 'button', tabindex: '-1', dataset: { key: item.key }, 'aria-label': item.title },
    storeArt(itemArt(item), item.title, { owned }), h('span', { class: 'sname' }, item.title), meta, badge ? h('span', { class: 'sbadge' }, badge) : null);
  trimTile(card);
  return card;
}

// ---- same title, other store: when a tile's own pictures are all gone, ask the store search for the game and use its art
const norm = (s) => String(s || '').toLowerCase().normalize('NFKD').replace(/[̀-ͯ]/g, '').replace(/[™®©]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
const LOOKED = new Map();   // normalized title -> Promise<[image, hero] | null>
let lookups = 0, lookChain = Promise.resolve();
function lookupArt(title) {
  const k = norm(title);
  if (!k || k.length < 3) return Promise.resolve(null);
  if (LOOKED.has(k)) return LOOKED.get(k);
  if (lookups >= 60 || navigator.onLine === false) return Promise.resolve(null);   // bounded per session; one request at a time, spaced out
  lookups++;
  const p = lookChain.then(() => api.shopArtSearch(title)).then((list) => {
    const hit = (list || []).find((x) => norm(x.title) === k) || null;
    return hit ? [hit.image, hit.hero] : null;
  }).catch(() => null).then((alt) => alt || api.shopTitleArt(title).then((u) => (u ? [u] : null)).catch(() => null));   // then Xbox / PlayStation Store art (a data: address)
  lookChain = p.then(() => new Promise((r) => setTimeout(r, 500)));
  LOOKED.set(k, p);
  return p;
}
