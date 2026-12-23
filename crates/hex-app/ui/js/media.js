// The user's screenshots and clips: the list from the backend, what can be done with one file, and the stills of clips.
import { api, imgUrl } from './ipc.js';
import { state, set, gameById, composeGames } from './state.js';
import { t, locale } from './i18n.js';
import { h, ico } from './dom.js';
import { toast } from './parts/toast.js';
import { openMenu } from './parts/menu.js';
import { isQuiet } from './parts/quiet.js';

let hints = [];
/** What the hint bar shows for the gallery right now (views/media.js sets it). */
export const mediaHints = () => hints;
export const setMediaHints = (list) => { hints = list; };

/** Opens the gallery. `game`: only that game's files; `path`: straight in the viewer, whose Back returns to where it was opened. */
export const openMedia = (opts = {}) => set({ mediaOpen: { from: state.overlay === 'media' ? null : state.overlay, ...opts }, overlay: 'media' });

export const isClip = (name) => /\.(mp4|m4v|webm|mov)$/i.test(name);
export const whenText = (at) => new Date(at * 1000).toLocaleString(locale(), { day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' });
export const gameTitle = (it) => (it.game && gameById(it.game) || {}).title || '';

/** Everything in the gallery, newest first: { items: [{ path, at, size, game, clip }], scanning, truncated }. */
export async function loadMedia(rescan = false) {
  const r = await api.mediaList(rescan);
  const items = r.items.map(([d, name, at, size, g]) => ({ path: r.dirs[d] + r.sep + name, at, size, game: g < 0 ? null : r.games[g], clip: isClip(name) }));
  canCopy = r.canCopy;
  return { items, scanning: r.scanning, truncated: r.truncated };
}
let canCopy = false;   // the system command; without it the page copies pictures itself

// ---- one file

const tell = (p, ok, bad) => p.then(() => { if (ok) toast(t(ok)); }, (e) => { console.error(e); toast(t(bad)); });

/** Without a system clipboard command (macOS, Linux) the page copies the picture itself. */
async function copyInPage(it) {
  const img = await createImageBitmap(await new Promise((res, rej) => { const i = new Image(); i.crossOrigin = 'anonymous'; i.onload = () => res(i); i.onerror = rej; i.src = imgUrl(it.path); }));
  const c = new OffscreenCanvas(img.width, img.height);
  c.getContext('2d').drawImage(img, 0, 0);
  await navigator.clipboard.write([new ClipboardItem({ 'image/png': await c.convertToBlob({ type: 'image/png' }) })]);
}
const copy = (it) => tell(canCopy ? api.mediaCopy(it.path) : copyInPage(it), 'md.copied', 'md.copyFail');

export async function setBackdrop(id, path) {
  try {
    const backdrops = await api.mediaSetBackdrop(id, path);
    set({ backdrops });
    set({ games: composeGames(), libVer: state.libVer + 1 });
    toast(t(path ? 'md.bgSet' : 'md.bgReset'));
  } catch (e) { console.error(e); toast(t('md.bgFail')); }
}

/** The chosen backgrounds, once at start. */
export async function loadBackdrops() {
  const backdrops = await api.mediaBackdrops();
  if (!Object.keys(backdrops).length) return;
  set({ backdrops });
  set({ games: composeGames(), libVer: state.libVer + 1 });
}

/** A card of the game page's row "My screenshots". `card` builds the page's own kind of card. */
export function mediaCard(x, card) {
  const clip = isClip(x.path), img = h('img', { alt: '', draggable: 'false', decoding: 'async' });
  const el = card('pshot', img, clip ? h('span', { class: 'mclip' }, ico('play')) : null);
  requestAnimationFrame(() => showThumb(img, { path: x.path, clip }, 640));   // in the page by then: stills are drawn for visible cards only
  return el;
}

/** The menu of one file. */
export function mediaMenu(anchor, it, { at, open } = {}) {
  const list = [];
  if (open) list.push({ label: t('md.open'), run: open });
  if (it.game && gameById(it.game)) {
    if (!it.clip) list.push({ label: t('md.useBg'), run: () => setBackdrop(it.game, it.path) });
    if (state.backdrops[it.game]) list.push({ label: t('md.resetBg'), run: () => setBackdrop(it.game, null) });
  }
  if (canCopy || !it.clip) list.push({ label: t('md.copy'), run: () => copy(it) });
  list.push({ label: t('md.reveal'), run: () => tell(api.mediaReveal(it.path), null, 'md.revealFail') });
  openMenu(anchor, list, { at, align: 'right' });
}

// ---- stills of clips: drawn here once (one clip at a time), then kept by the backend with the thumbnails

const dead = new Set();
const waiting = [];   // [{ it, img }], the newest request first: it is what the user looks at
let busy = false;

/** Shows the small picture of a file in `img`; `w` = device pixels. */
export function showThumb(img, it, w) {
  img.onerror = null;
  if (it.clip) {
    img.onerror = () => { img.onerror = null; img.removeAttribute('src'); if (!dead.has(it.path)) { waiting.unshift({ it, img }); next(); } };
  }
  img.src = imgUrl(it.path, w);
}

async function next() {
  if (busy) return;
  busy = true;
  while (waiting.length && !isQuiet()) {
    const { it, img } = waiting.shift();
    if (!img.isConnected || dead.has(it.path)) continue;
    try {
      const blob = await still(it);
      api.mediaPoster(it.path, [...new Uint8Array(await blob.arrayBuffer())]).catch((e) => console.warn('poster', e));
      const url = URL.createObjectURL(blob);
      img.onload = img.onerror = () => { URL.revokeObjectURL(url); img.onload = img.onerror = null; };
      img.src = url;
    } catch { dead.add(it.path); }
  }
  if (isQuiet()) waiting.length = 0;   // a game runs or the window is hidden: asked again when the tiles are drawn next
  busy = false;
}

function still(it) {
  const v = document.createElement('video');
  v.muted = true; v.preload = 'auto'; v.crossOrigin = 'anonymous';
  let timer = 0;
  return new Promise((res, rej) => {
    timer = setTimeout(() => rej(new Error('timeout')), 8000);
    v.onerror = () => rej(new Error('video'));
    v.onloadeddata = () => { v.onloadeddata = null; v.currentTime = Math.min(1, (v.duration || 0) / 3); };   // the first frame is often black
    const draw = () => {
      const w = 512, c = document.createElement('canvas');
      c.width = w; c.height = Math.max(1, Math.round(w * v.videoHeight / Math.max(1, v.videoWidth)));
      c.getContext('2d').drawImage(v, 0, 0, c.width, c.height);
      c.toBlob((b) => (b ? res(b) : rej(new Error('canvas'))), 'image/jpeg', 0.8);
    };
    // "seeked" can come before the new frame is there: drawn then, the still is black
    v.onseeked = () => { const late = setTimeout(draw, 400); if (v.requestVideoFrameCallback) v.requestVideoFrameCallback(() => { clearTimeout(late); draw(); }); };
    v.src = imgUrl(it.path);
  }).finally(() => { clearTimeout(timer); v.onerror = v.onseeked = v.onloadeddata = null; v.removeAttribute('src'); v.load(); });
}
