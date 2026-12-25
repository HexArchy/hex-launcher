// Wide store tile: art, title, price line and owned mark. Also the art-loading chain shared by the store screens.
import { h, ico } from '../dom.js';
import { imgUrl, api } from '../ipc.js';
import { t } from '../i18n.js';
import { priceLine } from './priceline.js';
import { soonText } from './release.js';
import { trimTile } from '../views/grid.js';
import { isDead, markDead, clearDead, isReady } from './artcache.js';
import { artByTitle, gameById } from '../state.js';
import { sourceName } from '../util.js';
import { onNetworkBack } from '../offline.js';

const STEAM_ASSET = /^(https:\/\/[^/]+\/store_item_assets\/steam\/apps\/(\d+)\/)([^/?]+)/;
const HASHED = /^[0-9a-f]{32,}$/i;
/**
 * The addresses to try for a tile's art, in order: the given ones first, then for a Steam app the guessed standard names
 * and the old /steam/apps/<id>/ paths. Guesses come last so a working hashed address is never delayed by a plain one that 404s.
 */
export function artChain(...srcs) {
  const out = [];
  const add = (u) => { if (u && !out.includes(u)) out.push(u); };
  const apps = [];
  for (const s of srcs.flat()) {
    const m = typeof s === 'string' && STEAM_ASSET.exec(s);
    const hashed = m && HASHED.test(m[3]);
    // some headers are only murky scenery, so a plain header.jpg gets the logo capsule first
    if (m && !hashed && /\/header\.jpg(\?|$)/.test(s)) add(m[1] + 'capsule_616x353.jpg');
    add(s);
    if (m && !apps.some((a) => a[2] === m[2])) apps.push(m);
  }
  for (const m of apps) {
    ['header.jpg', 'header_capsule.jpg', 'capsule_616x353.jpg', 'library_hero.jpg', 'page_bg_generated_v6b.jpg'].forEach((f) => add(m[1] + f));
    // newer apps keep art in a hashed folder where the plain names 404; the old path still answers for older apps
    ['header.jpg', 'capsule_616x353.jpg', 'library_hero.jpg'].forEach((f) => add(`https://cdn.akamai.steamstatic.com/steam/apps/${m[2]}/${f}`));
  }
  return out;
}

/** The pictures of a store item: its own, then the Steam asset chain of its key. */
export function itemArt(item) {
  const id = item && typeof item.key === 'string' && /^steam:\d+$/.test(item.key) ? item.key.slice(6) : null;
  const base = id ? `https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/${id}/header.jpg` : null;
  // an owned game the store has no picture for (an Epic page): use the art the library already has
  const g = item && item.ownership && item.ownership.gameId ? gameById(item.ownership.gameId) : null;
  const lib = g ? [g.hero || (g.heroes && g.heroes[0] && g.heroes[0].path), g.cover] : [];
  return artChain(item ? [item.image, item.hero, ...lib] : [], base);
}

/** A tile without a picture: the title on a grey gradient with a faint initial. The angle comes from the title, so neighbours differ a little. */
export function placeholder(title) {
  const s = String(title || '');
  let n = 0;
  for (let i = 0; i < s.length; i++) n = (n * 31 + s.charCodeAt(i)) >>> 0;
  const ph = h('span', { class: 'ph gen', 'aria-hidden': 'true' }, h('span', null, s));
  ph.dataset.i = (s.match(/[\p{L}\p{N}]/u) || [''])[0].toUpperCase();
  ph.style.setProperty('--ph-a', (120 + (n % 5) * 18) + 'deg');
  return ph;
}

/** The addresses a tile will try, dead ones last. Used by fillStoreFace and the warm-up. */
export function storeArtUrls(src) {
  const all = artChain(src).map((u) => imgUrl(u)).filter(Boolean);
  // a failure is often a throttled burst, so a dead address is still tried, last
  return all.filter((u) => !isDead(u)).concat(all.filter(isDead));
}

// tiles on the screen that got no picture: each tries once more when the network is back
const bare = new Map();   // face -> fill it again
onNetworkBack(() => {
  LOOKED.clear(); lookups = 0;   // "nothing found" without a network says nothing
  const again = [...bare];
  bare.clear();
  for (const [face, fill] of again) if (face.isConnected) fill();
});
function stayedBare(face, fill) {
  for (const f of bare.keys()) if (!f.isConnected) bare.delete(f);
  bare.set(face, fill);
}

/** Fill `face` with the art (a url or a list tried in order). The placeholder stays until a picture has loaded, so a tile is never an empty box. */
export function fillStoreFace(face, src, title, { fit = false, lookup: canLook = true } = {}) {
  const tok = face._fill = {};
  face.textContent = '';
  face.classList.remove('fit', 'loaded');
  let urls = storeArtUrls(src);
  const ph = placeholder(title);
  face.append(ph);
  let i = 0, retried = false, again = false, looked = false;
  // last resort: art of the same title from another store, once per tile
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
  const refill = () => { if (face._fill !== tok) return; urls.forEach(clearDead); fillStoreFace(face, src, title, { fit, lookup: canLook }); };
  const tryNext = () => {
    const url = urls[i];
    const warm = isReady(url);   // already decoded by the warm-up
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: warm ? 'eager' : 'lazy' });
    img.addEventListener('error', () => {
      if (face._fill !== tok) return;
      face.querySelectorAll('img').forEach((x) => x.remove());
      face.classList.remove('fit');
      // retry the first picture once (a dropped or throttled request), then move on
      if (!retried && i === 0) { retried = true; setTimeout(() => { if (face._fill === tok && face.isConnected) tryNext(); }, 600); return; }
      retried = false;
      markDead(url);
      if (++i < urls.length) { tryNext(); return; }
      stayedBare(face, refill);
      if (lookup()) return;
      // everything failed: keep the placeholder and retry the whole chain once later
      if (!again && navigator.onLine !== false) {
        again = true;
        setTimeout(() => { if (face._fill !== tok || !face.isConnected) return; i = 0; urls.forEach(clearDead); tryNext(); }, 8000);
      }
    }, { once: true });
    img.addEventListener('load', () => {
      if (face._fill !== tok) return;
      clearDead(url);
      bare.delete(face);
      const ar = img.naturalWidth / Math.max(1, img.naturalHeight);
      if (img.naturalWidth < 16 || img.naturalHeight < 16) { img.dispatchEvent(new Event('error')); return; }
      if (fit && i === 0 && (ar < 1.7 || ar > 2.8)) {   // not banner-shaped: show it whole over a blurred copy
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
  if (urls.length) tryNext(); else { stayedBare(face, refill); lookup(); }
  return face;
}

/** Banner art with the focus ring and owned mark. The wrapper scales on focus, the face clips the art. */
export function storeArt(src, title, { ring = true, owned = false, lookup = true } = {}) {
  const face = fillStoreFace(h('span', { class: 'sface' }), src, title, { lookup });
  face._of = title + '|' + [src].flat().join();
  return h('span', { class: 'sfwrap' }, face, ring ? h('span', { class: 'sring' }) : null,
    owned ? h('span', { class: 'sown', title: t('store.owned') }, ico('check')) : null);
}

/** A list drawn anew: the pictures of `old` go to the same games in `list`, so they do not load and fade in a second time. */
export function keepFaces(old, list) {
  const by = new Map();
  for (const f of old) if (f._of && f.classList.contains('loaded')) by.set(f._of, [...(by.get(f._of) || []), f]);
  for (const f of list.querySelectorAll('.sface')) {
    const was = (by.get(f._of) || []).shift();
    if (!was || was === f) continue;
    f._fill = null;   // what it has asked for is not needed
    was.querySelectorAll('.fade-in').forEach((i) => i.classList.remove('fade-in'));
    f.replaceWith(was);
  }
}

/** "In library", or "Already on Epic Games" when the copy is from another store than this item. */
export function ownedText(item) {
  const id = (item.ownership && item.ownership.gameId) || '', src = id.split(':')[0];
  return src && id.includes(':') && src !== String(item.key).split(':')[0] ? t('store.ownedIn', { store: sourceName(src) }) : t('store.owned');
}

/** What a reader says after the title of a tile: the price or the state, then the note below it. */
export const spokenPrice = (...parts) => parts.filter(Boolean).map((e) => (typeof e === 'string' ? e : [...e.querySelectorAll('*')].filter((x) => !x.childElementCount).map((x) => x.textContent.trim()).filter(Boolean).join(' ') || e.textContent)).filter(Boolean).join(', ') || null;

/** One tile for a StoreItem. `price` overrides item.price, `badge` is a short text shown under the price. */
export function createStoreCard(item, { price, badge, soon } = {}) {
  const owned = !!(item.ownership && item.ownership.owned);
  const shownPrice = price !== undefined ? price : item.price;
  // not out yet and no price: say when, not "no price in your region"
  if (!soon && !shownPrice && !item.free && item.comingSoon) soon = soonText(item);
  const meta = h('span', { class: 'smeta' }, owned ? h('span', { class: 'sowned' }, ownedText(item))
    : soon ? h('span', { class: 'sowned' }, soon) : priceLine(shownPrice, { free: item.free, soon: !!item.comingSoon }));
  const card = h('button', { class: 'scard' + (owned ? ' owned' : ''), type: 'button', tabindex: '-1', dataset: { key: item.key }, 'aria-label': item.title, 'aria-description': spokenPrice(meta, badge) },
    storeArt(itemArt(item), item.title, { owned }), h('span', { class: 'sname' }, item.title), meta, badge ? h('span', { class: 'sbadge' }, badge) : null);
  trimTile(card);
  return card;
}

// When a tile's own pictures are all gone, ask the store search for the same title and use that art.
const norm = (s) => String(s || '').toLowerCase().normalize('NFKD').replace(/[̀-ͯ]/g, '').replace(/[™®©]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
const LOOKED = new Map();   // normalized title -> Promise<[image, hero] | null>
let lookups = 0, lookChain = Promise.resolve();
function lookupArt(title) {
  const k = norm(title);
  if (!k || k.length < 3 || !artByTitle()) return Promise.resolve(null);
  if (LOOKED.has(k)) return LOOKED.get(k);
  if (lookups >= 60 || navigator.onLine === false) return Promise.resolve(null);   // capped per session, one request at a time
  lookups++;
  const p = lookChain.then(() => api.shopArtSearch(title)).then((list) => {
    const hit = (list || []).find((x) => norm(x.title) === k) || null;
    return hit ? [hit.image, hit.hero] : null;
  }).catch(() => null).then((alt) => alt || api.shopTitleArt(title).then((u) => (u ? [u] : null)).catch(() => null));   // then Xbox / PlayStation Store art (a data: address)
  lookChain = p.then(() => new Promise((r) => setTimeout(r, 500)));
  LOOKED.set(k, p);
  return p;
}
