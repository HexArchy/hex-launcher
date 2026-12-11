// Wide store tile (Steam banner shape): art (other shapes are shown whole over their own blurred copy), title, price line, owned mark.
import { h, ico } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { t } from '../i18n.js';
import { priceLine } from './priceline.js';

const placeholder = (title) => h('span', { class: 'ph' }, h('span', null, title));

/** Fill `face` with the art at `src` (https CDN url / data uri) or a title placeholder. Never throws, never leaves it empty. */
export function fillStoreFace(face, src, title, { fit = true } = {}) {
  face.textContent = '';
  face.classList.remove('fit');
  const url = imgUrl(src);
  if (!url) { face.append(placeholder(title)); return face; }
  const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy' });
  img.addEventListener('error', () => { face.querySelectorAll('img').forEach((i) => i.remove()); face.classList.remove('fit'); face.prepend(placeholder(title)); }, { once: true });
  img.addEventListener('load', () => {
    const ar = img.naturalWidth / Math.max(1, img.naturalHeight);
    if (fit && (ar < 1.7 || ar > 2.8)) {   // not banner-shaped: show it whole over its own blurred copy
      face.classList.add('fit');
      const bg = h('img', { class: 'fit-bg', alt: '', draggable: 'false', 'aria-hidden': 'true' });
      bg.src = url;
      face.insertBefore(bg, img);
    }
    img.classList.add('fade-in');
  }, { once: true });
  img.src = url;
  face.append(img);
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
  const meta = h('span', { class: 'smeta' }, owned ? h('span', { class: 'sowned' }, t('store.owned'))
    : soon ? h('span', { class: 'sowned' }, soon) : priceLine(price !== undefined ? price : item.price, { free: item.free }));
  return h('button', { class: 'scard' + (owned ? ' owned' : ''), type: 'button', tabindex: '-1', dataset: { key: item.key }, 'aria-label': item.title },
    storeArt(item.image || item.hero, item.title, { owned }), h('span', { class: 'sname' }, item.title), meta, badge ? h('span', { class: 'sbadge' }, badge) : null);
}
