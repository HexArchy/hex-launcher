// Full-size viewer of the game and store pages: the built-in trailer player and the screenshot viewer.
// Trailers stay in the app: Steam DASH (own MSE player), plain mp4/webm, or YouTube in a sandboxed privacy-enhanced iframe.
// Only when none of these can play is there an "Open in browser" button; nothing opens the browser by itself.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { playDash } from './dashplay.js';
import { unitPx } from '../scale.js';
import { isChild } from '../state.js';

let muted = false;
let volume = (() => { let v = 0; try { v = Number(localStorage.getItem('hex.trailerVolume')); } catch { /* no storage */ } return v > 0 && v <= 1 ? v : 0.8; })();
const VOL_STEP = 0.1;
const SEEK = 10;     // seconds
const clock = (s) => { s = Math.max(0, Math.floor(s || 0)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const YT_ID = /^[\w-]{11}$/;

/** What the webview can play from a movie entry: `{ type: 'dash' | 'file' | 'yt', ... }` or null. */
export function pickSource(m, probe = document.createElement('video')) {
  if (m.yt && YT_ID.test(m.yt)) return { type: 'yt', id: m.yt };
  if (m.mp4 && probe.canPlayType('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')) return { type: 'file', url: m.mp4 };
  if (m.webm && probe.canPlayType('video/webm')) return { type: 'file', url: m.webm };
  if (m.dash && window.MediaSource && MediaSource.isTypeSupported('video/mp4; codecs="avc1.640029"')) return { type: 'dash', url: m.dash };
  return null;
}

/** A picture in full: its small copy in the same place at once, the full one when it can be drawn, so nothing is empty or half there. `next`: read ahead. */
function picture(it, next) {
  const img = h('img', { class: 'vimg' + (it.thumb && it.full ? ' small' : ''), alt: '', draggable: 'false', src: it.thumb || it.full });
  const read = (src) => { const x = new Image(); x.src = src; return x.decode().then(() => x); };
  if (it.thumb && it.full) {
    read(it.full).then((x) => {
      if (!img.isConnected) return;
      x.className = 'vimg'; x.alt = ''; x.draggable = false;
      img.replaceWith(x);
      if (next && next.full) new Image().src = next.full;
    }, () => {});   // the small one stays
  }
  return img;
}

export function createViewer() {
  const stage = h('div', { class: 'vstage' });
  const bPrev = h('button', { class: 'vbtn ringable', type: 'button', 'aria-label': t('md.prev') }, ico('back'));
  const bNext = h('button', { class: 'vbtn next ringable', type: 'button', 'aria-label': t('md.next') }, ico('back'));
  const bPlay = h('button', { class: 'vbtn ringable', type: 'button' });
  const bMute = h('button', { class: 'vbtn ringable', type: 'button' });
  const bClose = h('button', { class: 'vbtn ringable', type: 'button', 'aria-label': t('det.close') }, ico('close'));
  const bWeb = h('button', { class: 'vweb ringable', type: 'button' }, t('det.openInBrowser'));
  const fillBar = h('i', { class: 'vfill' });
  const clockEl = h('span', { class: 'vtime' });
  const prog = h('div', { class: 'vprog' }, h('div', { class: 'vtrack' }, fillBar), clockEl);
  // focused, Left / Right change the volume instead of seeking
  const volFill = h('i', { class: 'vfill' });
  const bVol = h('button', { class: 'vvol ringable', type: 'button', role: 'slider', 'aria-label': t('det.volume'), 'aria-valuemin': '0', 'aria-valuemax': '100' }, h('span', { class: 'vtrack' }, volFill));
  const bar = h('div', { class: 'vbar' }, bPrev, bPlay, bMute, bVol, bNext, bClose, bWeb);
  const el = h('div', { class: 'pview', role: 'dialog' }, stage, prog, bar);
  el.hidden = true;
  bWeb.hidden = prog.hidden = true;
  let kind = null, list = [], idx = 0, video = null, dash = null, ac = null, gen = 0, _fi = 0, failed = null, frame = false;

  const buttons = () => [bPrev, bPlay, bMute, bVol, bNext, bClose, bWeb].filter((b) => !b.hidden);
  const setFocus = (b) => { const bs = buttons(); _fi = Math.max(0, bs.indexOf(b)); bs.forEach((x) => x.classList.toggle('is-focus', x === b)); };
  const paintMute = () => {
    bMute.replaceChildren(ico(muted ? 'mute' : 'volume'));
    bMute.setAttribute('aria-label', muted ? t('det.mute') : t('det.unmute'));
    const shown = muted ? 0 : volume;
    volFill.style.transform = `scaleX(${shown})`;
    bVol.setAttribute('aria-valuenow', String(Math.round(shown * 100)));
  };
  function setVolume(v) {
    volume = Math.round(Math.max(0, Math.min(1, v)) * 100) / 100;
    muted = volume === 0;
    if (volume > 0) try { localStorage.setItem('hex.trailerVolume', String(volume)); } catch { /* quota */ }
    if (video) { video.volume = Math.max(volume, 0); video.muted = muted; }
    paintMute();
  }
  // from a muted start the first step up begins at zero, not at the old level
  const nudgeVolume = (d) => setVolume((muted ? 0 : volume) + d);
  const paintPlay = () => {
    const paused = !video || video.paused;
    bPlay.replaceChildren(ico(paused ? 'play' : 'pause'));
    bPlay.setAttribute('aria-label', paused ? t('det.play') : t('det.pause'));
  };
  const paintTime = () => {
    if (!video) return;
    const d = video.duration || 0;
    fillBar.style.transform = `scaleX(${d ? Math.min(1, video.currentTime / d) : 0})`;
    clockEl.textContent = `${clock(video.currentTime)} / ${clock(d)}`;
  };

  const layout = () => { bPlay.hidden = !(kind === 'video' && video); bMute.hidden = bVol.hidden = !(kind === 'video' && !frame && !failed); };

  function stopVideo() {
    gen++;
    if (ac) { ac.abort(); ac = null; }   // also one that is still being fetched
    if (dash) { dash.destroy(); dash = null; }
    stage.querySelectorAll('img').forEach((x) => x.removeAttribute('src'));   // a picture of 4K does not wait for the collector
    if (video) { video.pause(); video.removeAttribute('src'); video.load(); video = null; }
    frame = false;
    failed = null;
    prog.hidden = true;
  }

  function fail(m) {
    stopVideo();
    stage.textContent = '';
    failed = m;
    stage.append(h('div', { class: 'vfail' }, t('det.noPlay')));
    bWeb.hidden = isChild() || !(m.dash || m.hls || m.mp4 || m.webm);
    layout();
    setFocus(bWeb.hidden ? bClose : bWeb);
  }

  function show() {
    stopVideo();
    stage.textContent = '';
    bWeb.hidden = true;
    const it = list[idx];
    el.setAttribute('aria-label', it.name || (kind === 'image' ? t('det.shotN', { i: idx + 1, n: list.length }) : t('det.trailers')));
    bPrev.disabled = idx === 0; bNext.disabled = idx === list.length - 1;
    bPrev.hidden = bNext.hidden = list.length < 2;

    if (kind === 'image') {
      stage.append(picture(it, list[idx + 1]));
      layout();
      return;
    }
    const src = pickSource(it);
    if (!src) { fail(it); return; }
    if (src.type === 'yt') {
      frame = true;
      stage.append(h('iframe', {
        class: 'vframe', title: it.name || '', allow: 'autoplay; encrypted-media; fullscreen; picture-in-picture', referrerpolicy: 'strict-origin-when-cross-origin',
        sandbox: 'allow-scripts allow-same-origin allow-presentation', allowfullscreen: '', src: `https://www.youtube-nocookie.com/embed/${src.id}?autoplay=1&rel=0&modestbranding=1&playsinline=1`,
      }));
      layout();
      return;
    }
    const mine = ++gen;
    video = h('video', { class: 'vvideo', autoplay: true, playsinline: true, preload: 'auto', poster: it.thumbnail || null });
    video.muted = muted;
    video.volume = volume || 0.8;
    video.addEventListener('error', () => { if (video && mine === gen) fail(it); });
    video.addEventListener('click', togglePlay);
    video.addEventListener('play', paintPlay);
    video.addEventListener('pause', paintPlay);
    video.addEventListener('timeupdate', paintTime);
    video.addEventListener('loadedmetadata', paintTime);
    prog.hidden = false;
    paintPlay(); paintTime();
    stage.append(video);
    layout();
    if (src.type === 'file') video.src = src.url;
    else {
      // the stage is min(1125u, 78vh) high (gamepage.css); computed, not measured, so opening forces no layout
      const maxHeight = Math.min(1080, Math.max(360, Math.round(Math.min(1125 * unitPx(), innerHeight * 0.78) * (window.devicePixelRatio || 1)) || 720));
      // start after the viewer is painted: the decoder's one-off start (about 80 ms in the GPU process, first trailer of a
      // session) must not land on the frame that opens it; the poster shows and the first pieces come meanwhile
      ac = new AbortController();
      playDash(video, src.url, { maxHeight, signal: ac.signal, after: new Promise((r) => { setTimeout(r, 350); }) }).then((p) => { if (mine === gen) dash = p; else p.destroy(); }, (e) => { if (mine === gen) { console.warn('trailer:', e.message); fail(it); } });
    }
  }

  function togglePlay() { if (video) (video.paused ? video.play().catch(() => {}) : video.pause()); }
  function seek(d) { if (video && video.duration) video.currentTime = Math.max(0, Math.min(video.duration - 0.1, video.currentTime + d)); }

  function open(k, items, i) {
    kind = k; list = items; idx = i;
    paintMute();
    el.hidden = false;
    show();
    if (!el.hidden && !failed) setFocus(kind === 'video' ? (video ? bPlay : bClose) : bClose);
  }
  function close() {
    stopVideo();
    stage.textContent = '';
    bWeb.hidden = true;
    el.hidden = true;
    buttons().forEach((b) => b.classList.remove('is-focus'));
  }
  function step(d) {
    const n = idx + d;
    if (n < 0 || n >= list.length) return;
    idx = n;
    show();
    if (!el.hidden && !failed) setFocus(buttons().includes(document.activeElement) ? document.activeElement : (d < 0 ? bPrev : bNext));
  }
  function toggleMute() { muted = !muted; if (!muted && volume === 0) volume = 0.5; if (video) { video.muted = muted; video.volume = volume; } paintMute(); }
  function browser() {
    const m = failed;
    close();
    const url = m && (m.dash || m.hls || m.mp4 || m.webm);
    if (url) api.openExternal(url).catch((e) => console.error(e));   // only on the user's click
  }

  bPrev.addEventListener('click', () => step(-1));
  bNext.addEventListener('click', () => step(1));
  bPlay.addEventListener('click', togglePlay);
  bMute.addEventListener('click', toggleMute);
  bClose.addEventListener('click', close);
  bWeb.addEventListener('click', browser);
  for (const b of [bPrev, bPlay, bMute, bVol, bNext, bClose, bWeb]) b.addEventListener('pointerenter', () => setFocus(b));
  const volAt = (e) => { const r = bVol.querySelector('.vtrack').getBoundingClientRect(); setVolume((e.clientX - r.left) / Math.max(1, r.width)); };
  bVol.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    bVol.setPointerCapture(e.pointerId);
    volAt(e);
    const mv = (ev) => volAt(ev);
    bVol.addEventListener('pointermove', mv);
    bVol.addEventListener('pointerup', () => bVol.removeEventListener('pointermove', mv), { once: true });
  });
  bVol.addEventListener('wheel', (e) => { e.preventDefault(); e.stopPropagation(); nudgeVolume(e.deltaY < 0 ? VOL_STEP : -VOL_STEP); }, { passive: false });
  bVol.addEventListener('keydown', (e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); e.stopPropagation(); nudgeVolume(e.key === 'ArrowRight' ? VOL_STEP : -VOL_STEP); } });
  prog.addEventListener('click', (e) => { if (video && video.duration) { const r = prog.getBoundingClientRect(); video.currentTime = video.duration * Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)); } });

  function command(cmd) {
    const bs = buttons().filter((b) => !b.disabled || b === bClose);
    const cur = bs.find((b) => b.classList.contains('is-focus')) || bClose;
    const move = (d) => { const i = bs.indexOf(cur) + d; if (bs[i]) setFocus(bs[i]); };
    const playing = kind === 'video' && !!video;
    switch (cmd) {
      case 'left': case 'right':
        if (cur === bVol) { nudgeVolume(cmd === 'right' ? VOL_STEP : -VOL_STEP); return true; }
        if (playing) seek(cmd === 'left' ? -SEEK : SEEK); else move(cmd === 'left' ? -1 : 1);
        return true;
      case 'up': case 'down':
        if (playing) move(cmd === 'up' ? -1 : 1); else close();
        return true;
      case 'accept': cur.click(); return true;
      case 'menu': if (kind === 'video') toggleMute(); return true;
      case 'back': close(); return true;
      default: return true;
    }
  }
  return { el, open, close, command, isOpen: () => !el.hidden };
}
