// Full-screen viewer of the gallery: pictures with zoom and pan, clips with play / pause and seeking.
// (parts/viewer.js stays the player of store trailers: DASH, YouTube, volume.)
// Left / Right always turn to the next file, Back always leaves; Down goes to the buttons, and above them the progress line seeks. With keys the
// buttons that only repeat a key are not there (css/media.css). A clip's decoder and buffer are given back as soon as it is left.
import { isFinger } from '../touch.js';
import { h, ico } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { t } from '../i18n.js';
import { unitPx } from '../scale.js';
import { mediaMenu, madeText, gameTitle, setFav, reveal, startClip, canShow } from '../media.js';
import { isChild } from '../state.js';
import { isQuiet } from './quiet.js';
import { isMenuOpen } from './menu.js';
import { emptyState } from './empty.js';
import { lightOf, brightness, CORS } from './art.js';
import { TILE_W } from './mediagrid.js';

const MAX_ZOOM = 6, STEP_ZOOM = 1.5, SEEK = 5, IDLE_MS = 2600;
// where the texts stand, in parts of the window, and how light the picture may be there: the usual shade does the rest. Below, only a clip has a text (its time).
const TEXTS = { left: [0, 0, 0.42, 0.11, 130], right: [0.72, 0, 1, 0.11, 130], bottom: [0.12, 0.8, 0.88, 0.9, 112] };
const clock = (s) => { s = Math.max(0, Math.floor(s || 0)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
let muted = false;

/** `onClose(it)`: closed at this file (null: none is left); `onEdit()`: a favourite was changed; `onAdd(new, of)`: a piece of `of` was saved;
 *  `onHints()`: the keys do something else now. */
export function createMediaViewer({ onClose, onEdit, onAdd, onHints }) {
  const stage = h('div', { class: 'mv-stage' });
  const title = h('b'), sub = h('span'), count = h('span', { class: 'mv-n' });
  const btn = (icon, key, run, cls = '') => h('button', { class: 'vbtn ringable ' + cls, type: 'button', tabindex: '-1', 'aria-label': t(key), onclick: run }, ico(icon));
  const bPrev = btn('back', 'md.prev', () => step(-1), 'mouse'), bNext = btn('back', 'md.next', () => step(1), 'next mouse');
  const bPlay = btn('pause', 'det.pause', () => toggle()), bMute = btn('volume', 'det.unmute', () => { muted = !muted; if (video) video.muted = muted; paint(); });
  const bFav = btn('heart', 'md.fav', () => favour());
  const bMore = btn('dots', 'hint.actions', () => more()), bClose = btn('close', 'det.close', () => close(), 'mouse');
  const fill = h('i', { class: 'vfill' }), time = h('span', { class: 'vtime' });
  const bSeek = h('button', { class: 'mv-seek ringable', type: 'button', tabindex: '-1', role: 'slider', 'aria-label': t('md.seek'), 'aria-valuemin': '0', 'aria-valuemax': '100' }, h('span', { class: 'vtrack' }, fill));
  const all = [bSeek, bPrev, bPlay, bMute, bNext, bFav, bMore, bClose];
  const prog = h('div', { class: 'mv-prog' }, bSeek, time);
  const chrome = h('div', { class: 'mv-chrome' }, h('div', { class: 'mv-top' }, h('div', { class: 'mv-tx' }, title, sub), count), h('div', { class: 'mv-bottom' }, prog, h('div', { class: 'vbar' }, all.slice(1))));
  const el = h('div', { class: 'mv', hidden: true, role: 'dialog', tabindex: '-1', 'aria-label': t('md.title') }, stage, chrome);

  let list = [], idx = 0, dir = 1, video = null, playing = null, img = null, cur = null, idle = 0, ahead = null, bShow = null;   // cur: the focused control, null = the picture; bShow: the one button of a file that cannot be shown
  let z = 1, x = 0, y = 0;
  let light = null, size = null;   // how light the picture is (parts/art.js lightOf) and its [width, height]
  let trim = null, trimming = 0, only = false;   // the page that cuts a clip (parts/cliptrim.js); trimming: counts its openings; only: opened for it, from the menu of a tile

  const buttons = () => all.filter((b) => !b.disabled && !b.hidden && !(b.classList.contains('mouse') && document.documentElement.classList.contains('kbd')) && (video || ![bSeek, bPlay, bMute].includes(b)));
  const first = () => (video ? bPlay : bFav);
  function focus(b) {
    cur = b && buttons().includes(b) ? b : null;
    for (const n of all) n.classList.toggle('is-focus', n === cur);
    if (bShow) bShow.classList.toggle('is-focus', !cur);
    if (!cur && all.includes(document.activeElement)) el.focus({ preventScroll: true });   // the browser's focus would go on painting the ring there
    onHints();
  }

  /** The controls fade away while nothing happens; not while one of them is focused, a menu is open, a clip is paused or a file cannot be shown. */
  function wake() {
    if (el.classList.contains('idle')) { el.classList.remove('idle'); frame(); }
    clearTimeout(idle);
    if (trim) return;
    idle = setTimeout(() => { if (isMenuOpen()) wake(); else if (!cur && !bShow && !(video && video.paused)) el.classList.add('idle'); }, IDLE_MS);
  }

  /** The edge under the texts is darkened only where the picture, as it lies in the window now, is bright. */
  function edge() {
    let e = { left: 0, right: 0, bottom: 0 };
    if (light && size[0] && size[1]) {
      const k = Math.min(innerWidth / size[0], innerHeight / size[1]) * z, w = size[0] * k, hh = size[1] * k, l = (innerWidth - w) / 2 + x, u = (innerHeight - hh) / 2 + y;
      e = brightness(light, [-l / w, -u / hh, (innerWidth - l) / w, (innerHeight - u) / hh], 1, TEXTS);
    }
    chrome.style.setProperty('--edge-top', Math.max(e.left, e.right));
    chrome.style.setProperty('--edge-bottom', video ? e.bottom : 0);
  }
  /** A clip changes: its frame is looked at while the texts show. */
  function frame() {
    if (!video || video.readyState < 2 || el.classList.contains('idle')) return;
    light = lightOf(video); size = [video.videoWidth, video.videoHeight];
    edge();
  }

  function paint() {
    bMute.replaceChildren(ico(muted ? 'mute' : 'volume'));
    bMute.setAttribute('aria-label', t(muted ? 'det.mute' : 'det.unmute'));
    const paused = !video || video.paused;
    bPlay.replaceChildren(ico(paused ? 'play' : 'pause'));
    bPlay.setAttribute('aria-label', t(paused ? 'det.play' : 'det.pause'));
    paintTime();
  }
  function paintFav() {
    const on = !!(list[idx] && list[idx].fav);
    bFav.replaceChildren(ico(on ? 'hearton' : 'heart'));
    bFav.setAttribute('aria-label', t(on ? 'md.unfav' : 'md.fav'));
    bFav.setAttribute('aria-pressed', String(on));
  }
  async function favour() {
    const it = list[idx];
    const done = setFav(it);
    paintFav();
    if (await done) onEdit(); else paintFav();
  }
  function paintTime() {
    if (!video) return;
    const d = video.duration || 0, part = d ? Math.min(1, video.currentTime / d) : 0;
    fill.style.transform = `scaleX(${part})`;
    bSeek.setAttribute('aria-valuenow', String(Math.round(part * 100)));
    time.textContent = `${clock(video.currentTime)} / ${clock(d)}`;
  }

  function free() {
    if (video) { const v = video; video = null; v.pause(); if (playing) playing.destroy(); playing = null; }
    img = null; ahead = null; light = null; bShow = null;
    stage.textContent = '';
  }

  function broken(key, hint = '') {
    free();
    edge();
    prog.hidden = bPlay.hidden = bMute.hidden = true;
    const it = list[idx];
    const say = emptyState({ title: t(key), hint: hint && !isChild() ? t(hint) : '', acts: isChild() ? [] : [{ label: t('md.reveal'), run: () => reveal(it) }] });
    bShow = say.btns[0] || null;
    if (bShow) bShow.addEventListener('pointerdown', (e) => e.stopPropagation());   // the stage would take the press for itself
    stage.append(h('div', { class: 'mv-fail' }, say.el));
    focus(cur && first());
    wake();
  }

  function show() {
    const was = cur;
    free();
    z = 1; x = y = 0;
    el.classList.remove('zoomed');
    const it = list[idx];
    title.textContent = gameTitle(it) || t('md.other');
    sub.textContent = madeText(it);
    count.textContent = `${idx + 1} / ${list.length}`;
    bPrev.disabled = idx === 0; bNext.disabled = idx === list.length - 1;
    prog.hidden = bPlay.hidden = bMute.hidden = !it.clip;
    if (it.clip) {
      const v = video = h('video', { class: 'mv-media', playsinline: true, preload: 'auto' });
      if (CORS) v.crossOrigin = 'anonymous';   // its frames are measured
      v.muted = muted;
      const mine = (fn) => () => { if (video === v) fn(); };
      v.addEventListener('error', mine(() => broken('md.brokenVideo', 'md.fromFolder')));
      for (const ev of ['play', 'pause', 'ended']) v.addEventListener(ev, mine(() => { paint(); wake(); onHints(); }));
      for (const ev of ['timeupdate', 'loadedmetadata']) v.addEventListener(ev, mine(paintTime));
      for (const ev of ['loadeddata', 'timeupdate', 'seeked']) v.addEventListener(ev, mine(frame));
      stage.append(v);
      startClip(v, it).then((p) => { if (video !== v) { p.destroy(); return; } playing = p; if (!isQuiet() && !only) v.play().catch(() => {}); }, mine(() => broken('md.brokenVideo', 'md.fromFolder')));
    } else if (!canShow(it)) broken('md.brokenHdr', 'md.fromFolder');
    else {
      // the small copy of the grid is there at once, the full picture takes its place when it is decoded
      const low = h('img', { class: 'mv-media', alt: '', draggable: 'false' });
      if (CORS) low.crossOrigin = 'anonymous';
      low.onload = () => { if (img !== full) return; light = lightOf(low); size = [low.naturalWidth, low.naturalHeight]; edge(); };
      low.src = imgUrl(it.path, Math.round(TILE_W * unitPx() * (devicePixelRatio || 1)));
      const full = img = h('img', { class: 'mv-media', alt: '', draggable: 'false' });
      full.onerror = () => { if (img === full) broken('md.broken'); };
      full.src = imgUrl(it.path);
      full.decode().then(() => {
        if (img !== full) return;
        low.remove();
        const n = list[idx + dir];
        if (n && !n.clip && canShow(n)) { ahead = new Image(); ahead.src = imgUrl(n.path); }
      }, () => {});
      stage.append(low, full);
    }
    bMore.hidden = isChild();   // nothing in it is a child's
    paint();
    paintFav();
    if (was) focus(buttons().includes(was) ? was : first());
    wake();
  }

  // ---- zoom and pan: transform only
  const zoomed = () => z > 1.001;
  function apply(smooth = true) {
    if (!img) return;
    // never further than the picture's own edge
    const k = Math.min(innerWidth / (img.naturalWidth || 1), innerHeight / (img.naturalHeight || 1));
    const mx = Math.max(0, (img.naturalWidth * k * z - innerWidth) / 2), my = Math.max(0, (img.naturalHeight * k * z - innerHeight) / 2);
    x = Math.max(-mx, Math.min(mx, x)); y = Math.max(-my, Math.min(my, y));
    for (const m of stage.children) { m.classList.toggle('drag', !smooth); m.style.transform = zoomed() ? `translate(${x}px, ${y}px) scale(${z})` : ''; }
    if (el.classList.contains('zoomed') !== zoomed()) { el.classList.toggle('zoomed', zoomed()); onHints(); }
    edge();
  }
  function zoomTo(n, cx = innerWidth / 2, cy = innerHeight / 2, smooth = true) {
    if (!img) return;
    n = Math.max(1, Math.min(MAX_ZOOM, n));
    const px = cx - innerWidth / 2, py = cy - innerHeight / 2;
    x = px - (px - x) * n / z; y = py - (py - y) * n / z;
    z = n;
    apply(smooth);
    wake();
  }

  function toggle() { if (video) (video.paused ? video.play().catch(() => {}) : video.pause()); }
  function seekTo(s) { if (video && video.duration) { video.currentTime = Math.max(0, Math.min(video.duration - 0.05, s)); paintTime(); wake(); } }
  const seek = (d) => { if (video) seekTo(video.currentTime + d); };
  function go(n, d) { if (n === idx || n < 0 || n >= list.length) return; only = false; idx = n; dir = d; show(); }
  const step = (d) => go(idx + d, d);
  function more() { if (bMore.hidden) return; if (video) video.pause(); const it = list[idx]; mediaMenu(bMore, it, { viewer: true, trim: video ? cut : null, still: () => !el.hidden && !trim && list[idx] === it }); }

  // ---- "Trim": a page of its own over the picture
  async function cut(info) {
    const it = list[idx], my = ++trimming;
    let m;
    try { m = await import('./cliptrim.js'); } catch (e) { console.error(e); only = false; return; }
    if (my !== trimming || el.hidden || list[idx] !== it) return;
    free();   // one decoder for the clip, not two
    stage.inert = chrome.inert = true;
    trim = m.openTrim(el, it, info, { muted, onHints, onClose: (made) => {
      uncut();
      if (only && !made) { close(); return; }   // back to the tile
      only = false;
      if (made) {
        const at = list.indexOf(it), n = onAdd(made, it);
        if (list[at] === it) list = [...list.slice(0, at), n, ...list.slice(at)];   // shown at once, before the one it came from
      }
      show();
      onHints();
    } });
    wake();
    onHints();
  }
  function uncut() { trimming++; if (trim) trim.dispose(); trim = null; stage.inert = chrome.inert = false; }
  function close(empty = false) {
    if (el.hidden) return;
    const it = empty ? null : list[idx];
    uncut();
    free();
    edge();
    clearTimeout(idle);
    el.hidden = true;
    list = [];
    onClose(it);
  }

  // ---- mouse
  let down = null;
  stage.addEventListener('pointerdown', (e) => { if (e.button === 0 && e.isPrimary) { down = { px: e.clientX, py: e.clientY, x, y, moved: false }; stage.setPointerCapture(e.pointerId); } });
  stage.addEventListener('pointermove', (e) => {
    if (!down || !e.isPrimary) return;
    if (!down.moved && Math.hypot(e.clientX - down.px, e.clientY - down.py) < 6) return;
    down.moved = true;
    if (zoomed()) { x = down.x + e.clientX - down.px; y = down.y + e.clientY - down.py; apply(false); }
  });
  stage.addEventListener('pointerup', (e) => {
    if (!e.isPrimary) return;
    const d = down; down = null;
    if (!d) return;
    if (d.moved) {
      // a finger pushes the picture aside for the next one, and down to put it away
      const dx = e.clientX - d.px, dy = e.clientY - d.py, far = innerWidth * .06;
      if (!isFinger(e) || zoomed()) return;
      if (Math.abs(dx) > far && Math.abs(dx) > Math.abs(dy)) step(dx < 0 ? 1 : -1);
      else if (dy > far * 1.5 && dy > Math.abs(dx)) close();
      return;
    }
    if (video) toggle(); else zoomTo(zoomed() ? 1 : 2.5, e.clientX, e.clientY);
  });
  stage.addEventListener('pointercancel', () => { down = null; });
  stage.addEventListener('wheel', (e) => { e.preventDefault(); if (img) zoomTo(z * (e.deltaY < 0 ? 1.2 : 1 / 1.2), e.clientX, e.clientY, false); }, { passive: false });
  stage.addEventListener('contextmenu', (e) => { e.preventDefault(); more(); });
  el.addEventListener('pointermove', wake);
  for (const b of all) { b.addEventListener('pointerenter', () => focus(b)); b.addEventListener('pointerleave', () => { focus(null); wake(); }); }
  const seekAt = (e) => { const r = fill.parentElement.getBoundingClientRect(); if (video) seekTo(video.duration * Math.max(0, Math.min(1, (e.clientX - r.left) / r.width))); };
  bSeek.addEventListener('pointerdown', (e) => { bSeek.setPointerCapture(e.pointerId); seekAt(e); });
  bSeek.addEventListener('pointermove', (e) => { if (e.buttons & 1) seekAt(e); });

  function command(cmd) {
    if (trim) { trim.command(cmd); return true; }
    wake();
    if (cur && !buttons().includes(cur)) focus(null);   // a button of the mouse, gone with the first key
    const d = cmd === 'left' || cmd === 'up' ? -1 : 1;
    switch (cmd) {
      case 'left': case 'right': {
        if (zoomed()) { x -= d * innerWidth * 0.18; apply(); return true; }
        if (!cur) { step(d); return true; }
        if (cur === bSeek) { seek(d * SEEK); return true; }
        const bs = buttons().filter((b) => b !== bSeek), n = bs[bs.indexOf(cur) + d];
        if (n) focus(n);
        return true;
      }
      case 'up': case 'down':
        // from the picture straight to the buttons; the progress line of a clip is above them
        if (zoomed()) { y -= d * innerHeight * 0.18; apply(); return true; }
        if (d > 0) { if (!cur || cur === bSeek) focus(first()); } else focus(cur && cur !== bSeek && video ? bSeek : null);
        return true;
      case 'pageLeft': if (video) seek(-SEEK * 2); else zoomTo(z / STEP_ZOOM); return true;
      case 'pageRight': if (video) seek(SEEK * 2); else zoomTo(z * STEP_ZOOM); return true;
      case 'first': go(0, 1); return true;
      case 'last': go(list.length - 1, -1); return true;
      case 'accept': if (cur && cur !== bSeek) cur.click(); else if (video) toggle(); else if (bShow) bShow.click(); else zoomTo(zoomed() ? 1 : 2.5); return true;
      case 'menu': more(); return true;
      case 'back': if (zoomed()) zoomTo(1); else close(); return true;
      default: return true;
    }
  }

  /** A file is gone: the next one takes its place, or the viewer closes behind the last. */
  function removed(it) {
    const i = list.indexOf(it);
    if (el.hidden || i < 0) return;
    if (list.length < 2) { close(true); return; }
    list = list.filter((x) => x !== it);
    if (i < idx || idx >= list.length) idx--;
    show();
  }

  return {
    el, command, close: () => close(), removed,
    isOpen: () => !el.hidden,
    /** What the keys do with what is marked now. */
    hints() {
      if (trim) return trim.hints();
      const back = ['back', 'hint.back'], play = ['accept', video && video.paused ? 'tr.h.play' : 'hint.playPause'];
      if (cur === bSeek) return [['sides', 'md.seek'], play, back];
      if (cur) return [['accept', 'hint.select'], back];
      if (zoomed()) return [['move', 'tr.h.move'], ['accept', 'hint.zoom'], back];
      const accept = video ? play : img ? ['accept', 'hint.zoom'] : bShow ? ['accept', 'hint.select'] : null;
      return [...(list.length > 1 ? [['sides', 'hint.flip']] : []), ...(accept ? [accept] : []), ...(bMore.hidden ? [] : [['menu', 'hint.actions']]), back];
    },
    open(items, i, info = null) { only = !!info; list = items; idx = Math.max(0, Math.min(items.length - 1, i)); dir = 1; el.hidden = false; focus(null); show(); if (info) cut(info); },
  };
}
