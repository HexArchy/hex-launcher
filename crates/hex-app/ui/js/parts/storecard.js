// Wide store tile (Steam banner shape): art always fills the tile (cover), title, price line, owned mark.
import { h, ico } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { t } from '../i18n.js';
import { priceLine, dateYearText } from './priceline.js';
import { trimTile } from '../views/grid.js';

const placeholder = (title) => h('span', { class: 'ph' }, h('span', null, title));

/** Art urls that failed (twice) and when: skipped for a few minutes, so a tile does not wait on a dead address again and again. */
const DEAD = new Map();
const DEAD_MS = 3 * 60 * 1000;
const isDead = (u) => { const at = DEAD.get(u); if (at && Date.now() - at < DEAD_MS) return true; DEAD.delete(u); return false; };
const STEAM_ASSET = /^(https:\/\/[^/]+\/store_item_assets\/steam\/apps\/(\d+)\/)[^/?]+/;
/** What to try for a tile's art, in order: the given pictures, then (for a Steam app) capsule_616x353 -> header -> header_capsule -> library_hero (cropped to fill) -> page background. */
export function artChain(...srcs) {
  const out = [];
  const add = (u) => { if (u && !out.includes(u)) out.push(u); };
  for (const s of srcs.flat()) {
    const m = typeof s === 'string' && STEAM_ASSET.exec(s);
    // a plain header.jpg gets the logo capsule first (some headers are only murky scenery); the header stays as the next try
    if (m && /\/header\.jpg(\?|$)/.test(s)) add(m[1] + 'capsule_616x353.jpg');
    add(s);
    if (m) {
      ['header.jpg', 'header_capsule.jpg', 'capsule_616x353.jpg', 'library_hero.jpg', 'page_bg_generated_v6b.jpg'].forEach((f) => add(m[1] + f));
      // newer apps keep their art in a hashed folder: the plain names above 404 there, the long-standing /steam/apps/<id>/ path still answers
      ['header.jpg', 'capsule_616x353.jpg', 'library_hero.jpg'].forEach((f) => add(`https://cdn.akamai.steamstatic.com/steam/apps/${m[2]}/${f}`));
    }
  }
  return out;
}

/** The pictures of a store item (StoreItem / free game / wishlist row): its own, then the Steam asset chain of its key. */
export function itemArt(item) {
  const id = item && typeof item.key === 'string' && /^steam:\d+$/.test(item.key) ? item.key.slice(6) : null;
  const base = id ? `https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/${id}/header.jpg` : null;
  return artChain(item ? [item.image, item.hero] : [], base);
}

/** Fill `face` with the art (a url / data uri, or a list of them tried in order) or a title placeholder. Never throws, never leaves it empty. */
export function fillStoreFace(face, src, title, { fit = false } = {}) {
  const tok = face._fill = {};
  face.textContent = '';
  face.classList.remove('fit');
  const all = artChain(src).map(imgUrl).filter(Boolean);
  // a tile must not stay empty: urls known to be dead are skipped, but when that leaves nothing the whole chain is tried again
  const live = all.filter((u) => !isDead(u));
  const urls = live.length ? live : all;
  if (!urls.length) { face.append(placeholder(title)); return face; }
  let i = 0, retried = false, again = false;
  const tryNext = () => {
    const url = urls[i];
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy' });
    img.addEventListener('error', () => {
      if (face._fill !== tok) return;
      face.querySelectorAll('img').forEach((x) => x.remove());
      face.classList.remove('fit');
      // one retry of the same picture (a dropped or throttled request), then the next one in the chain
      if (!retried) { retried = true; setTimeout(() => { if (face._fill === tok && face.isConnected) tryNext(); }, 600); return; }
      retried = false;
      DEAD.set(url, Date.now());
      if (++i < urls.length) { tryNext(); return; }
      face.prepend(placeholder(title));
      // everything failed: one more go at the whole chain a little later, while the tile is still on screen
      if (!again && navigator.onLine !== false) {
        again = true;
        setTimeout(() => { if (face._fill !== tok || !face.isConnected) return; face.querySelectorAll('.ph').forEach((x) => x.remove()); i = 0; urls.forEach((u) => DEAD.delete(u)); tryNext(); }, 8000);
      }
    }, { once: true });
    img.addEventListener('load', () => {
      if (face._fill !== tok) return;
      const ar = img.naturalWidth / Math.max(1, img.naturalHeight);
      if (img.naturalWidth < 16 || img.naturalHeight < 16) { img.dispatchEvent(new Event('error')); return; }
      if (fit && i === 0 && (ar < 1.7 || ar > 2.8)) {   // not banner-shaped: show it whole over its own blurred copy (fallback art just fills the tile)
        face.classList.add('fit');
        const bg = h('img', { class: 'fit-bg', alt: '', draggable: 'false', 'aria-hidden': 'true' });
        bg.src = url;
        face.insertBefore(bg, img);
      }
      img.classList.add('fade-in');
    }, { once: true });
    img.src = url;
    face.append(img);
  };
  tryNext();
  return face;
}

/** Banner-shaped art with the focus ring and the owned mark; the wrapper scales on focus, the face clips the art. */
export function storeArt(src, title, { ring = true, owned = false } = {}) {
  const face = fillStoreFace(h('span', { class: 'sface' }), src, title);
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
