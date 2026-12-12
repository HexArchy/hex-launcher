// Wide store tile (Steam banner shape): art always fills the tile (cover), title, price line, owned mark.
import { h, ico } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { t } from '../i18n.js';
import { priceLine, dateYearText } from './priceline.js';
import { trimTile } from '../views/grid.js';

const placeholder = (title) => h('span', { class: 'ph' }, h('span', null, title));

/** Art urls that failed this session: not tried again on later renders. */
const DEAD = new Set();
const STEAM_ASSET = /^(https:\/\/[^/]+\/store_item_assets\/steam\/apps\/\d+\/)[^/?]+/;
/** What to try for a tile's art, in order: the given pictures, then (for a Steam app) header -> capsule_616x353 -> library_hero -> page background. */
export function artChain(...srcs) {
  const out = [];
  const add = (u) => { if (u && !out.includes(u)) out.push(u); };
  for (const s of srcs.flat()) {
    add(s);
    const m = typeof s === 'string' && STEAM_ASSET.exec(s);
    if (m) ['header.jpg', 'capsule_616x353.jpg', 'library_hero.jpg', 'page_bg_generated_v6b.jpg'].forEach((f) => add(m[1] + f));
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
  face.textContent = '';
  face.classList.remove('fit');
  const urls = artChain(src).map(imgUrl).filter((u) => u && !DEAD.has(u));
  if (!urls.length) { face.append(placeholder(title)); return face; }
  let i = 0;
  const tryNext = () => {
    const url = urls[i];
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy' });
    img.addEventListener('error', () => {
      DEAD.add(url);
      face.querySelectorAll('img').forEach((x) => x.remove());
      face.classList.remove('fit');
      if (++i < urls.length) tryNext(); else face.prepend(placeholder(title));
    }, { once: true });
    img.addEventListener('load', () => {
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
