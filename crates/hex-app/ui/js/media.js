// The user's screenshots and clips: the list from the backend, what can be done with one file, and the stills of clips.
import { api, imgUrl } from './ipc.js';
import { state, set, gameById, isChild, onMac } from './state.js';
import { t, locale } from './i18n.js';
import { clockOpts } from './util.js';
import { h, ico } from './dom.js';
import { toast } from './parts/toast.js';
import { openMenu, openSub } from './parts/menu.js';
import { isQuiet } from './parts/quiet.js';
import { edit } from './edits.js';
import { within } from './patience.js';

let hints = [];
/** What the hint bar shows for the gallery right now (views/media.js sets it). */
export const mediaHints = () => hints;
export const setMediaHints = (list) => { hints = list; };

/** Opens the gallery. `game`: only that game's files; `path`: straight in the viewer, whose Back returns to where it was opened;
 *  `pick`: to choose the background of that game, and nothing else; without a game a function that takes the chosen picture, true when it is
 *  done. `back`: the row of Settings to return to. */
export const openMedia = (opts = {}) => set({ mediaOpen: { from: state.overlay === 'media' ? null : state.overlay, ...opts }, overlay: 'media' });

/** What a file is, by its name. `rec`: a recording of Steam (a list of pieces, played by parts/dashplay.js); `hdr`: JPEG XR or HEIF, shown as an ordinary copy. */
const kindOf = (name) => { const rec = name === 'session.mpd'; return { rec, clip: rec || /\.(mp4|m4v|webm|mov)$/i.test(name), hdr: /\.(jxr|wdp|heic|heif)$/i.test(name) }; };
export const isClip = (path) => kindOf(nameOf(path)).clip;
const nameOf = (path) => path.split(/[\\/#]/).pop();
/** Day and time; the year only when it is not this one. */
export function whenText(at) {
  const d = new Date(at * 1000);
  return d.toLocaleString(locale(), { day: 'numeric', month: 'long', ...(d.getFullYear() === new Date().getFullYear() ? {} : { year: 'numeric' }), ...clockOpts() });
}
/** The name the backend gives a piece that was cut from a clip (CUT in media/scan.rs). */
export const isPiece = (path) => / - clip(?: \d+)?\.\w+$/.test(nameOf(path));
/** When a file was made. A piece has the time of its original: it says that it is one, or the two could not be told apart. */
export const madeText = (it) => whenText(it.at) + (isPiece(it.path) ? ', ' + t('md.piece') : '');
export const gameTitle = (it) => (it.game && gameById(it.game) || {}).title || '';

/** Everything in the gallery, newest first: { items: [{ path, at, size, game, clip, rec, hdr, fav }], scanning, truncated }. `game`: only this one's. */
export async function loadMedia(rescan = false, game = null) {
  const r = await api.mediaList(rescan, game);
  const items = r.items.map(([d, name, at, size, g]) => ({ path: r.dirs[d] + r.sep + name, at, size, game: g < 0 ? null : r.games[g], ...kindOf(name), fav: false }));
  for (const i of r.favourites || []) items[i].fav = true;
  can = { copy: r.canCopy, trash: r.canTrash, hdr: r.hdr || [] };
  return { items, scanning: r.scanning, truncated: r.truncated };
}
// what this system can do with a file; what it cannot (Linux without wl-copy or xclip) is not offered
let can = { copy: false, trash: false, hdr: [] };
export const canShow = (it) => !it.hdr || can.hdr.includes(it.path.split('.').pop().toLowerCase());

/** Can be the background of a game. */
export const usable = (it) => !it.clip && canShow(it);
export const useBackdrop = (it, id = it.game) => edit(() => api.mediaSetBackdrop(id, it.path), 'md.bgSet');

const gone = new Set();
/** `fn(it)`: a file was deleted here. */
export const onMediaGone = (fn) => gone.add(fn);

// ---- one file

const tell = (p, ok, bad) => p.then(() => { if (ok) toast(t(ok)); }, (e) => { console.error(e); toast(t(bad)); });

const copy = (it) => tell(api.mediaCopy(it.path), 'md.copied', 'md.copyFail');

// a long row reads only the pictures near the visible part (`scrollMargin`: also to the side, in the row itself)
const near = typeof IntersectionObserver === 'function' && new IntersectionObserver((list) => {
  for (const x of list) if (x.isIntersecting) { near.unobserve(x.target); const f = due.get(x.target); due.delete(x.target); if (f) f(); }
}, { rootMargin: '50%', scrollMargin: '50%' });
const due = new WeakMap();
const whenNear = (el, fn) => { if (near) { due.set(el, fn); near.observe(el); } else requestAnimationFrame(fn); };
export const reveal = (it) => tell(api.mediaReveal(it.path), null, 'md.revealFail');

/** A card of the game page's row "My screenshots". `card` builds the page's own kind of card. */
export function mediaCard(x, card) {
  const kind = kindOf(nameOf(x.path)), img = h('img', { alt: '', draggable: 'false', decoding: 'async' });
  const el = card('pshot', img, kind.clip ? h('span', { class: 'mclip' }, ico('play')) : null);
  whenNear(el, () => showThumb(img, { path: x.path, ...kind }, 640));   // in the page by then: stills are drawn for visible cards only
  el.setAttribute('aria-label', x.takenAt ? madeText({ at: x.takenAt, path: x.path }) : nameOf(x.path).slice(0, 80));
  return el;
}

/** Favourite or not; true when it is kept. */
export async function setFav(it, on = !it.fav) {
  it.fav = on;
  try { await api.mediaFavourite(it.path, on); return true; } catch (e) { console.error(e); it.fav = !on; toast(t('toast.saveFail')); return false; }
}

const SEND = ['big', 'kind', 'recording', 'away'];
/** To a phone whose page of Hex is open. It gets this one file and never sees the gallery. */
async function sendTo(it, phone) {
  try { await api.mediaSend(it.path, phone.id); toast(t('md.sent', { name: phone.name })); }
  catch (e) { console.error(e); toast(t('md.send.' + (SEND.includes(String(e)) ? e : 'other')), 5000); }
}
const sendMenu = (it, phones) => (phones.length > 1 ? openSub(phones.map((p) => ({ label: p.name, run: () => sendTo(it, p) })), t('md.toPhone')) : sendTo(it, phones[0]));

const bin = () => t(onMac() ? 'md.deleteAskMac' : 'md.deleteAsk');
function askDelete(it) {
  openSub([{ label: t('ask.cancel'), run: () => {} }, { label: t('md.deleteDo'), run: async () => {
    try { await api.mediaDelete(it.path); } catch (e) { console.error(e); toast(t('md.deleteFail'), 5000); return; }
    toast(t('md.deleted'));
    for (const fn of gone) fn(it);
  } }], bin());
}

/** The new clip that was cut from `it`, as the list has it. */
export const pieceOf = (it, made) => ({ ...it, path: it.path.slice(0, -nameOf(it.path).length) + made.name, at: made.at, size: made.size, fav: false });

const ASK_MS = 600;   // for the phone and the clip: the menu opens then without their rows
/** The menu of one file, the same over its tile and in the viewer, only that the heart has its own button there (`viewer`). `trim(info)`: opens
 *  the page that cuts a clip, offered when the backend says that it can. What changes a game or takes the file away stands last. `still()`: this file is still the one that is marked. */
export async function mediaMenu(anchor, it, { at, viewer = false, onfav, trim = null, still = () => true } = {}) {
  const child = isChild();   // looks and marks only: the files, the phone and the look of a game are the parents' matter
  const ask = (p, what, none) => within(p, ASK_MS, what).catch((e) => { console.warn(what, e); return none; });
  const [phones, cut] = child || it.rec ? [[], null] : await Promise.all([ask(api.phoneHere(), 'phones', []), trim && it.clip ? ask(api.mediaTrimInfo(it.path), 'trim', null) : null]);
  if (!anchor.isConnected || !state.overlay || !still()) return;
  const list = [];
  if (phones.length) list.push({ label: t('md.toPhone'), run: () => sendMenu(it, phones) });
  if (!viewer) list.push({ label: t(it.fav ? 'md.unfav' : 'md.fav'), run: async () => { if (await setFav(it) && onfav) onfav(); } });
  if (!child) {
    if (cut) list.push({ label: t('md.trim'), run: () => trim(cut) });
    if (can.copy && !it.rec) list.push({ label: t('md.copy'), run: () => copy(it) });
    list.push({ label: t('md.reveal'), run: () => reveal(it) });
    if (usable(it) && it.game && gameById(it.game)) list.push({ label: t('md.useBg'), run: () => useBackdrop(it) });
    if (can.trash && !it.rec) list.push({ label: t('md.delete'), run: () => askDelete(it) });   // Steam looks after its own recordings
  }
  if (list.length) openMenu(anchor, list, { at, align: 'right' });
}

/** Starts a clip in `video`; resolves with what ends it. */
export async function startClip(video, it) {
  if (!it.rec) { video.src = imgUrl(it.path); return { destroy() { video.removeAttribute('src'); video.load(); } }; }
  const dir = it.path.slice(0, -'session.mpd'.length);
  const { playDash } = await import('./parts/dashplay.js');
  return playDash(video, imgUrl(it.path), { maxHeight: 4320, resolve: (name) => imgUrl(dir + name) });
}

// ---- stills of clips: drawn here once (one clip at a time), then kept by the backend with the thumbnails

const dead = new Set();
const waiting = [];   // [{ it, img }], the newest request first: it is what the user looks at
let busy = false;

/** Shows the small picture of a file in `img`; `w` = device pixels. */
export function showThumb(img, it, w) {
  img.onerror = null;
  if (!canShow(it)) { img.removeAttribute('src'); img.parentElement.classList.add('nohdr'); return; }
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
      if (!img.isConnected) continue;   // scrolled away meanwhile: the backend has the still now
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
  let timer = 0, playing = null;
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
    startClip(v, it).then((p) => { playing = p; if (!timer) p.destroy(); }, rej);
  }).finally(() => { clearTimeout(timer); timer = 0; v.onerror = v.onseeked = v.onloadeddata = null; if (playing) playing.destroy(); });
}
