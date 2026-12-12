// Second screen of the game page: description, trailers, screenshots, reviews (Steam store data, loaded lazily).
// Everything from the store is plain data from the backend (HTML is already reduced to text there) and goes in via textContent.
// Navigation is row based: up/down between rows, left/right inside a row, accept opens / expands, back closes the viewer.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { t, lang, locale } from '../i18n.js';
import { toast } from '../parts/toast.js';
import { storeArt, itemArt } from '../parts/storecard.js';
import { priceLine } from '../parts/priceline.js';
import { unitPx } from '../scale.js';

export const storeLang = () => (lang() === 'ru' ? 'russian' : 'english');

const U = unitPx;
const reduced = () => document.documentElement.classList.contains('reduce-motion');
const memo = new Map();   // `${kind}|${id}|${lang}` -> Promise (the backend keeps the disk cache; this one saves round trips)
function once(kind, id, fn) {
  const k = `${kind}|${id}|${storeLang()}`;
  if (!memo.has(k)) memo.set(k, fn(id, storeLang()).catch((e) => { memo.delete(k); throw e; }));
  return memo.get(k);
}

let muted = false;   // the trailer player remembers the choice

export function createDetails({ onUp, onOpenItem = null }) {
  const note = h('div', { class: 'pnote' });
  const secs = ['about', 'trailers', 'shots', 'reviews', 'dlc', 'demo', 'similar'].map((key) => ({ key, el: h('section', { class: 'psect ' + key }), btns: [] }));
  const by = Object.fromEntries(secs.map((s) => [s.key, s]));
  const extraNote = h('div', { class: 'pnote small' });
  extraNote.hidden = true;
  const content = h('div', { class: 'pcontent' }, note, ...secs.map((s) => s.el), extraNote);
  const scroller = h('div', { class: 'pscroll' }, content);
  const viewer = createViewer();
  const el = h('div', { class: 'pdet' }, scroller, viewer.el);

  let cur = null, token = 0, pos = null, active = false;

  const rows = () => secs.filter((s) => s.btns.length);
  const clearFocus = () => el.querySelectorAll('.is-focus').forEach((b) => b.classList.remove('is-focus'));

  function scrollRow(s, btn, instant) {
    const behavior = reduced() || instant ? 'auto' : 'smooth';
    const first = rows()[0] === s;
    scroller.scrollTo({ top: first ? 0 : Math.max(0, s.el.offsetTop - 30 * U()), behavior });
    const r = s.el.querySelector('.prow');
    if (r) {
      // park the focused tile at the left margin (tile and ring fully inside the screen); a timer finishes the move if the smooth scroll was cut short
      const left = Math.max(0, btn.offsetLeft - 230 * U());
      r.scrollTo({ left, behavior });
      clearTimeout(r._fix);
      const snap = (prev) => { const cur = r.scrollLeft; if (Math.abs(cur - left) <= 2) return; if (behavior !== 'auto' && (prev == null || Math.abs(cur - prev) > 1)) { r._fix = setTimeout(() => snap(cur), 120); return; } r.scrollLeft = left; };   // snap only once a smooth scroll has stopped moving
      r._fix = setTimeout(() => snap(null), behavior === 'auto' ? 0 : 560);
    }
  }

  function focusAt(key, c, { scroll = true } = {}) {
    const s = by[key];
    if (!s || !s.btns.length) return false;
    c = Math.max(0, Math.min(s.btns.length - 1, c));
    pos = { key, c };
    clearFocus();
    const b = s.btns[c];
    b.classList.add('is-focus');
    if (scroll) scrollRow(s, b);
    return true;
  }
  const focusFirst = () => { const r = rows()[0]; return r ? focusAt(r.key, 0, { scroll: false }) : false; };

  // ---------------------------------------------------------------- building
  const card = (cls, ...kids) => h('button', { class: 'pcard ringable ' + cls, type: 'button' }, ...kids);
  const register = (s, btn, fn, i) => {
    btn.addEventListener('pointerenter', () => { if (active) focusAt(s.key, s.btns.indexOf(btn), { scroll: false }); });
    btn.addEventListener('click', fn);
    s.btns.push(btn);
    return btn;
  };
  const heading = (txt) => h('h3', { class: 'ph3' }, txt);

  function fillAbout(d) {
    const s = by.about;
    s.el.textContent = '';
    s.btns = [];
    const short = d.shortDescription || d.about[0] || '';
    const parts = [heading(t('det.about'))];
    if (short) parts.push(h('p', { class: 'pshort' }, short));
    const rest = d.about.filter((p) => p !== short);
    const hasMore = rest.join('').length > 60;
    if (hasMore) {
      const full = h('div', { class: 'pfull' }, rest.map((p) => h('p', null, p)));
      full.hidden = true;
      const tg = card('ptoggle', t('det.full'));
      register(s, tg, () => {
        full.hidden = !full.hidden;
        tg.textContent = full.hidden ? t('det.full') : t('det.short');
        requestAnimationFrame(() => pos && focusAt(pos.key, pos.c));
      });
      parts.push(full, h('div', { class: 'ptoggle-row' }, tg));
    }
    const meta = [[t('det.developer'), d.developers.join(', ')], [t('det.publisher'), d.publishers.join(', ')],
      [t('det.release'), d.releaseDate], [t('det.genres'), d.genres.join(', ')]].filter(([, v]) => v);
    if (meta.length) parts.push(h('div', { class: 'pmeta' }, meta.map(([k, v]) => h('div', { class: 'k' }, h('span', null, k), h('b', null, v)))));
    s.el.append(...parts);
  }

  const thumb = (src) => (src ? h('img', { alt: '', draggable: 'false', decoding: 'async', src }) : h('i', { class: 'pnoimg' }));

  function fillTrailers(d) {
    const s = by.trailers;
    s.el.textContent = '';
    s.btns = [];
    if (!d.movies.length) return;
    const row = h('div', { class: 'prow' });
    d.movies.forEach((m, i) => {
      const b = card('ptrailer', thumb(m.thumbnail), h('span', { class: 'pplay' }, ico('play')), m.name ? h('span', { class: 'pcap' }, m.name) : null);
      row.append(register(s, b, () => viewer.open('video', d.movies, i)));
    });
    s.el.append(heading(t('det.trailers')), row);
  }

  function fillShots(d) {
    const s = by.shots;
    s.el.textContent = '';
    s.btns = [];
    if (!d.screenshots.length) return;
    const row = h('div', { class: 'prow' });
    d.screenshots.forEach((sh, i) => row.append(register(s, card('pshot', thumb(sh.thumb)), () => viewer.open('image', d.screenshots, i))));
    s.el.append(heading(t('det.screens')), row);
  }

  function fillReviews(r) {
    const s = by.reviews;
    s.el.textContent = '';
    s.btns = [];
    if (!r || !r.hasData) return;
    const nf = new Intl.NumberFormat(locale());
    const sum = h('div', { class: 'rsum' },
      r.scoreDesc ? h('b', null, r.scoreDesc) : null,
      r.positivePct != null ? h('span', null, t('det.positive', { p: r.positivePct })) : null,
      r.total ? h('span', null, t('det.total', { n: nf.format(r.total) })) : null);
    const parts = [heading(t('det.reviews')), sum];
    if (r.items.length) {
      const row = h('div', { class: 'prow' });
      for (const it of r.items) {
        const b = card('rcard' + (it.up ? ' up' : ' down'),
          h('span', { class: 'rhead' }, ico('thumb'), h('em', null, it.up ? t('det.up') : t('det.down')), h('i', null, t('det.hours', { h: nf.format(it.hours) }))),
          h('span', { class: 'rtext' }, it.text));
        row.append(register(s, b, () => { b.classList.toggle('open'); requestAnimationFrame(() => pos && focusAt(pos.key, pos.c)); }));
      }
      parts.push(row);
    }
    s.el.append(...parts);
  }


  // Store games only: add-ons, the demo and similar games (StoreItem lists from shop_related), shown as tiles after the reviews.
  const EXTRA_TITLE = { dlc: 'rel.dlc', demo: 'rel.demo', similar: 'rel.similar' };
  function fillExtra(key, items) {
    const s = by[key];
    s.el.textContent = '';
    s.btns = [];
    if (!items || !items.length) return;
    const row = h('div', { class: 'prow' });
    for (const it of items) {
      const owned = it.ownership && it.ownership.owned;
      const b = card('pstore', storeArt(itemArt(it), it.title, { owned }), h('span', { class: 'pstitle' }, it.title),
        h('span', { class: 'psprice' }, owned ? t('store.owned') : priceLine(it.price, { free: it.free })));
      row.append(register(s, b, () => onOpenItem && onOpenItem(it)));
    }
    s.el.append(heading(t(EXTRA_TITLE[key])), row);
  }
  /** `rel` = { dlc, demo, similar, offline } or null while loading; `failed` when the call itself failed. */
  function setExtras(rel, failed = false) {
    for (const k of ['dlc', 'demo', 'similar']) fillExtra(k, rel ? rel[k] : []);
    extraNote.textContent = failed ? t('rel.fail') : !rel ? t('rel.loading') : !['dlc', 'demo', 'similar'].some((k) => rel[k] && rel[k].length) ? t('rel.none') : '';
    extraNote.hidden = !extraNote.textContent;
    refocus();
  }
  const setNote = (txt) => { note.textContent = txt || ''; note.hidden = !txt; };

  // after rows were (re)built: keep the focus where it was, or take the first row
  function refocus() {
    if (!active) return;
    if (pos && by[pos.key].btns.length) focusAt(pos.key, pos.c, { scroll: false });
    else { pos = null; focusFirst(); }
  }

  async function load(game) {
    const my = ++token;
    secs.forEach((s) => { if (!['dlc', 'demo', 'similar'].includes(s.key)) { s.el.textContent = ''; s.btns = []; } });
    pos = null;
    setNote(t('det.loading'));
    let d;
    try { d = await once('d', game.id, api.getGameDetails); } catch (e) { if (my === token) { console.error(e); setNote(t('det.fail')); } return; }
    if (my !== token) return;
    if (!d || !d.hasData) { setNote(t('det.noData')); return; }
    setNote('');
    fillAbout(d); fillTrailers(d); fillShots(d);
    refocus();
    enter([by.about.el, by.trailers.el, by.shots.el], 0);
    once('r', game.id, api.getGameReviews).then((r) => {
      if (my !== token) return;
      fillReviews(r);
      refocus();
    }).catch((e) => console.error(e));
  }

  // ---------------------------------------------------------------- public
  function open(game) {
    active = true;
    scroller.scrollTop = 0;
    if (!cur || cur.id !== game.id || !rows().length) { cur = game; load(game); } else refocus();
  }
  function reset() {
    active = false;
    viewer.close();
    clearFocus();
  }
  // the tile of row s whose centre is closest (horizontally, on screen) to the focused one; rows differ in tile width and scroll position
  function nearest(s) {
    const from = pos && by[pos.key].btns[pos.c];
    if (!from) return 0;
    const mid = (b) => { const r = b.getBoundingClientRect(); return r.left + r.width / 2; };
    const x = mid(from);
    let best = 0, bd = Infinity;
    s.btns.forEach((b, i) => { const d = Math.abs(mid(b) - x); if (d < bd) { bd = d; best = i; } });
    return best;
  }
  function command(cmd) {
    if (viewer.isOpen()) return viewer.command(cmd);
    const rs = rows();
    const at = pos ? rs.findIndex((r) => r.key === pos.key) : -1;
    switch (cmd) {
      case 'up':
        if (at <= 0) onUp(); else focusAt(rs[at - 1].key, nearest(rs[at - 1]));
        return true;
      case 'down':
        if (at < 0) focusFirst(); else if (at < rs.length - 1) focusAt(rs[at + 1].key, nearest(rs[at + 1]));
        return true;
      case 'left': if (pos) focusAt(pos.key, pos.c - 1); return true;
      case 'right': if (pos) focusAt(pos.key, pos.c + 1); return true;
      case 'accept': if (pos) by[pos.key].btns[pos.c].click(); return true;
      case 'back': return false;
      default: return false;
    }
  }
  return { el, open, reset, command, setExtras, get active() { return active; } };
}

// -------------------------------------------------------------------- full-size viewer (trailer player / screenshot)
function createViewer() {
  const stage = h('div', { class: 'vstage' });
  const bPrev = h('button', { class: 'vbtn ringable', type: 'button', 'aria-label': '<' }, ico('back'));
  const bNext = h('button', { class: 'vbtn next ringable', type: 'button', 'aria-label': '>' }, ico('back'));
  const bMute = h('button', { class: 'vbtn ringable', type: 'button' });
  const bClose = h('button', { class: 'vbtn ringable', type: 'button', 'aria-label': t('det.close') }, ico('close'));
  const bar = h('div', { class: 'vbar' }, bPrev, bMute, bNext, bClose);
  const el = h('div', { class: 'pview' }, stage, bar);
  el.hidden = true;
  let kind = null, list = [], idx = 0, video = null, fi = 0;

  const buttons = () => [bPrev, ...(kind === 'video' ? [bMute] : []), bNext, bClose];
  const setFocus = (b) => { const bs = buttons(); fi = Math.max(0, bs.indexOf(b)); bs.forEach((x) => x.classList.toggle('is-focus', x === b)); };
  const paintMute = () => {
    bMute.replaceChildren(ico(muted ? 'mute' : 'volume'));
    bMute.setAttribute('aria-label', muted ? t('det.mute') : t('det.unmute'));
  };

  function stopVideo() {
    if (video) { video.pause(); video.removeAttribute('src'); video.load(); video = null; }
  }

  function canPlay(m) {
    const v = document.createElement('video');
    if (m.mp4 && v.canPlayType('video/mp4; codecs="avc1.42E01E, mp4a.40.2"')) return m.mp4;
    if (m.webm && v.canPlayType('video/webm')) return m.webm;
    return null;
  }

  function show() {
    stopVideo();
    stage.textContent = '';
    const it = list[idx];
    bPrev.disabled = idx === 0; bNext.disabled = idx === list.length - 1;
    bPrev.hidden = bNext.hidden = list.length < 2;
    bMute.hidden = kind !== 'video';
    if (kind === 'image') {
      stage.append(h('img', { class: 'vimg', alt: '', draggable: 'false', src: it.full || it.thumb }));
    } else {
      const src = canPlay(it);
      if (!src) { external(it); return; }
      video = h('video', { class: 'vvideo', autoplay: true, playsinline: true, poster: it.thumbnail || null });
      video.muted = muted;
      video.addEventListener('error', () => { if (video) external(it); });
      video.addEventListener('click', () => { if (video) (video.paused ? video.play() : video.pause()); });
      video.src = src;
      stage.append(video);
    }
  }

  // the webview cannot play this (HLS only, or a codec it lacks): hand the best URL to the browser
  function external(m) {
    const url = m.hls || m.mp4 || m.webm;
    close();
    if (!url) return;
    toast(t('det.openBrowser'));
    api.openExternal(url).catch((e) => console.error(e));
  }

  function open(k, items, i) {
    kind = k; list = items; idx = i;
    paintMute();
    el.hidden = false;
    show();
    if (!el.hidden) setFocus(kind === 'video' ? bMute : bClose);
  }
  function close() {
    stopVideo();
    stage.textContent = '';
    el.hidden = true;
    buttons().forEach((b) => b.classList.remove('is-focus'));
  }
  function step(d) {
    const n = idx + d;
    if (n < 0 || n >= list.length) return;
    idx = n;
    show();
    if (!el.hidden) setFocus(buttons().includes(document.activeElement) ? document.activeElement : (d < 0 ? bPrev : bNext));
  }
  function toggleMute() { muted = !muted; if (video) video.muted = muted; paintMute(); }

  bPrev.addEventListener('click', () => step(-1));
  bNext.addEventListener('click', () => step(1));
  bMute.addEventListener('click', toggleMute);
  bClose.addEventListener('click', close);
  for (const b of [bPrev, bMute, bNext, bClose]) b.addEventListener('pointerenter', () => setFocus(b));

  function command(cmd) {
    const bs = buttons().filter((b) => !b.disabled || b === bClose);
    const cur = bs.find((b) => b.classList.contains('is-focus')) || bClose;
    switch (cmd) {
      case 'left': case 'right': {
        const i = bs.indexOf(cur) + (cmd === 'left' ? -1 : 1);
        if (bs[i]) setFocus(bs[i]);
        return true;
      }
      case 'accept': cur.click(); return true;
      case 'menu': if (kind === 'video') toggleMute(); return true;
      case 'back': case 'up': case 'down': close(); return true;
      default: return true;
    }
  }
  return { el, open, close, command, isOpen: () => !el.hidden };
}
