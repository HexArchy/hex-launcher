// Second screen of the game page: description, trailers, screenshots, reviews (Steam store data, loaded lazily).
// Everything from the store is plain data from the backend (HTML is already reduced to text there) and goes in via textContent.
// Navigation is row based: up/down between rows, left/right inside a row, accept opens / expands, back closes the viewer.
import { h, ico, enter } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { t, lang, locale } from '../i18n.js';
import { toast } from '../parts/toast.js';
import { storeArt, itemArt } from '../parts/storecard.js';
import { priceLine, dateText } from '../parts/priceline.js';
import { unitPx } from '../scale.js';
import { state, subscribe } from '../state.js';
import { trophiesOf, forgetTrophies, trophyIcon, trophyName, rarityText, cup, platinumBadge, lineText } from '../trophies.js';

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
  const secs = ['about', 'trailers', 'shots', 'reviews', 'pcgw', 'hltb', 'mine', 'tro', 'friends', 'dlc', 'demo', 'similar'].map((key) => ({ key, el: h('section', { class: 'psect ' + key }), btns: [] }));
  const by = Object.fromEntries(secs.map((s) => [s.key, s]));
  const extraNote = h('div', { class: 'pnote small' });
  extraNote.hidden = true;
  const content = h('div', { class: 'pcontent' }, note, ...secs.map((s) => s.el), extraNote);
  const scroller = h('div', { class: 'pscroll' }, content);
  const viewer = createViewer();
  const el = h('div', { class: 'pdet' }, scroller, viewer.el);
  // a manual wheel/scrollbar/touch scroll cancels the pending snap-back timers and the cached row targets
  const manual = () => { clearTimeout(scroller._fix); scroller.querySelectorAll('.prow').forEach((r) => { clearTimeout(r._fix); r._to = null; }); };
  scroller.addEventListener('wheel', manual, { passive: true });
  scroller.addEventListener('pointerdown', manual, { passive: true });

  let cur = null, token = 0, pos = null, active = false;
  // a finished session or a scan step changed the trophies: the open details ask again
  subscribe((keys) => {
    if (!keys.has('trophyVer') || !active || !cur) return;
    const my = token;
    trophiesOf(cur.id).then((r) => { if (my === token && active) { fillTrophies(r); refocus(); } });
  });

  const rows = () => secs.filter((s) => s.btns.length);
  // one ring at a time: a clicked tile also keeps DOM focus (its :focus-visible ring would stay), so that goes too
  const clearFocus = () => {
    el.querySelectorAll('.is-focus').forEach((b) => b.classList.remove('is-focus'));
    const a = document.activeElement;
    if (a && a !== document.body && el.contains(a) && a.blur) a.blur();
  };

  function scrollRow(s, btn, instant) {
    const behavior = reduced() || instant ? 'auto' : 'smooth';
    const first = rows()[0] === s;
    // the focused row is parked fully below the fixed header (its heading just under the fade, the row above out of view);
    // a smooth scroll can be cut short by a newer one or a re-layout, so a timer finishes both moves exactly
    // the last row stays where it is (no padding that would pin it to the top over an empty screen): the scroll stops at the end of the content
    const topOf = () => (first ? 0 : Math.max(0, Math.min(s.el.offsetTop - 56 * U(), scroller.scrollHeight - scroller.clientHeight)));
    scroller.scrollTo({ top: topOf(), behavior });
    clearTimeout(scroller._fix);
    scroller._fix = setTimeout(() => { const t2 = topOf(); if (Math.abs(scroller.scrollTop - t2) > 2) scroller.scrollTop = t2; }, behavior === 'auto' ? 0 : 600);
    const r = s.el.querySelector('.prow');
    if (r) {
      // park the focused tile at the left margin (tile and ring fully inside the screen)
      const leftOf = () => Math.max(0, Math.min(r.scrollWidth - r.clientWidth, btn.offsetLeft - 230 * U()));
      r._to = leftOf();
      r.scrollTo({ left: r._to, behavior });
      clearTimeout(r._fix);
      r._fix = setTimeout(() => { r._to = leftOf(); if (Math.abs(r.scrollLeft - r._to) > 2) r.scrollLeft = r._to; }, behavior === 'auto' ? 0 : 600);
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
    btn.addEventListener('pointerenter', () => { if (active && state.input === 'mouse') focusAt(s.key, s.btns.indexOf(btn), { scroll: false }); });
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
    // Steam has no Russian text for some games and answers l=russian in English: say so once instead of mixing languages silently
    if (short && lang() === 'ru' && !/[Ѐ-ӿ]/.test(short + d.about.join(''))) parts.push(h('p', { class: 'pdim' }, t('det.enOnly')));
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

  // Steam's own label is English; the 1-9 score is worded in the interface language (0 = too few reviews to rate)
  const scoreWord = (r) => (r.score >= 1 && r.score <= 9 ? t('det.score.' + r.score) : lang() === 'en' ? r.scoreDesc : '');

  function fillReviews(r) {
    const s = by.reviews;
    s.el.textContent = '';
    s.btns = [];
    if (!r || !r.hasData) return;
    const nf = new Intl.NumberFormat(locale());
    const sum = h('div', { class: 'rsum' },
      scoreWord(r) ? h('b', null, scoreWord(r)) : null,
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


  // ---- optional blocks: each hides itself when its data is missing (no data, offline, not set up): never an error line
  const fact = (label, value, cls = '') => card('pfact ' + cls, h('span', { class: 'pfl' }, label), h('b', { class: 'pfv' }, value));
  const STATE_KEY = { true: 'pcgw.yes', false: 'pcgw.no', hackable: 'pcgw.hackable', limited: 'pcgw.limited', full: 'pcgw.full', yes: 'pcgw.yes', no: 'pcgw.no' };
  const stateText = (v) => t(STATE_KEY[v] || 'pcgw.no');
  const rowOf = (s, cards, title) => {
    const row = h('div', { class: 'prow' });
    cards.forEach((c) => row.append(register(s, c, () => {})));
    s.el.append(heading(title), row);
  };
  const clearSec = (s) => { s.el.textContent = ''; s.btns = []; };
  // a quiet placeholder row while an optional block loads: not focusable, replaced by the real block or removed when there is nothing
  const skeleton = (s, titleKey) => {
    clearSec(s);
    s.el.append(heading(t(titleKey)), h('div', { class: 'pskel-row', 'aria-hidden': 'true' }, h('i', { class: 'pskel' }), h('i', { class: 'pskel' }), h('i', { class: 'pskel' })));
  };

  function fillPcgw(p) {
    const s = by.pcgw;
    clearSec(s);
    if (!p) return;
    const cards = [];
    if (p.saves && p.saves.length) cards.push(fact(t('pcgw.saves'), p.saves.slice(0, 2).join('\n'), 'wide'));
    if (p.cloud) cards.push(fact(t('pcgw.cloud'), p.cloud.length ? p.cloud.join(', ') : t('pcgw.no')));
    if (p.hdr) cards.push(fact(t('pcgw.hdr'), stateText(p.hdr)));
    if (p.ultrawide) cards.push(fact(t('pcgw.ultrawide'), stateText(p.ultrawide)));
    if (p.controller) cards.push(fact(t('pcgw.controller'), stateText(p.controller)));
    if (cards.length) rowOf(s, cards, t('det.pcgw'));
  }

  function fillHltb(r) {
    const s = by.hltb;
    clearSec(s);
    if (!r) return;
    const hrs = (n) => t('hltb.hours', { h: new Intl.NumberFormat(locale()).format(n) });
    const cards = [['hltb.main', r.main], ['hltb.plus', r.plus], ['hltb.full', r.full]].filter(([, v]) => v).map(([k, v]) => fact(t(k), hrs(v)));
    if (cards.length) rowOf(s, cards, t('det.hltb'));
  }

  function fillMine(list) {
    const s = by.mine;
    clearSec(s);
    if (!list || !list.length) return;
    const items = list.map((x) => ({ thumb: imgUrl(x.path), full: imgUrl(x.path) }));
    const row = h('div', { class: 'prow' });
    items.forEach((sh, i) => row.append(register(s, card('pshot', thumb(sh.thumb)), () => viewer.open('image', items, i))));
    s.el.append(heading(t('det.myShots')), row);
  }

  // Trophies (Steam achievements the PS5 way): a summary card (the cup, or the platinum badge at 100 %), then the earned ones, latest first,
  // then the locked ones; a hidden one that is still locked is blurred and says "Скрытый трофей".
  function fillTrophies(g) {
    const s = by.tro;
    clearSec(s);
    if (!g || !g.total) return;
    const bar = h('span', { class: 'tbar' }, h('i', { style: `width:${Math.max(g.unlocked ? 3 : 0, g.percent)}%` }));
    const sum = card('pfact tsum' + (g.platinum ? ' plat' : ''), g.platinum ? platinumBadge() : h('span', { class: 'tsum-top' }, cup('common', 'big'), h('b', { class: 'pfv' }, lineText(g))),
      h('span', { class: 'pfl' }, t('tro.summary', { u: g.unlocked, n: g.total })), bar);
    const cards = [sum];
    for (const x of g.items.slice(0, 100)) {
      const secret = x.hidden && !x.unlocked;
      const sub = x.unlocked ? (x.at ? t('tro.at', { date: dateText(x.at) }) : '') : t('tro.locked');
      cards.push(card('pfact trophy' + (x.unlocked ? '' : ' locked') + (secret ? ' secret' : ''), trophyIcon(x),
        h('span', { class: 'tbody' }, h('b', { class: 'pfv' }, trophyName(x)), secret ? h('span', { class: 'pfl' }, t('tro.hiddenHint')) : (x.desc ? h('span', { class: 'pfl' }, x.desc) : null),
          h('span', { class: 'pfl trar' }, cup(x.tier), h('em', null, rarityText(x))), sub ? h('span', { class: 'pfl dim' }, sub) : null)));
    }
    rowOf(s, cards, t('det.tro'));
  }


  function fillFriends(f) {
    const s = by.friends;
    clearSec(s);
    if (!f || !f.playing || !f.playing.length) return;
    const cards = [fact(t('det.friends'), t('friends.summary', { n: f.online, t: f.total }), 'sum')];
    for (const x of f.playing) cards.push(card('pfact friend' + (x.sameGame ? ' same' : ''), h('b', { class: 'pfv' }, x.name), h('span', { class: 'pfl' }, x.sameGame ? t('friends.same') : t('friends.in', { g: x.game }))));
    rowOf(s, cards, t('det.friends'));
  }

  // Store games only: add-ons, the demo and similar games (StoreItem lists from shop_related), shown as tiles after the reviews.
  const EXTRA_TITLE = { dlc: 'rel.dlc', demo: 'rel.demo', similar: 'rel.similar' };
  // add-ons repeat the base game's name ("ELDEN RING Shadow of the Erdtree"): in the DLC row only the part after it is shown
  function shortAddon(title, base) {
    const b = (base || '').trim(), tt = title.trim();
    if (!b || tt.length <= b.length || tt.slice(0, b.length).toLowerCase() !== b.toLowerCase()) return title;
    const rest = tt.slice(b.length);
    if (/^[A-Za-z0-9\u0400-\u04FF]/.test(rest)) return title;   // the base name ended mid-word
    const cut = rest.replace(/^[\s:\-\u2013\u2014|]+/, '').trim();
    return cut.length >= 3 ? cut : title;
  }
  function fillExtra(key, items, base) {
    const s = by[key];
    s.el.textContent = '';
    s.btns = [];
    if (!items || !items.length) return;
    const row = h('div', { class: 'prow' });
    for (const it of items) {
      const owned = it.ownership && it.ownership.owned;
      const shown = key === 'dlc' ? shortAddon(it.title, base) : it.title;
      const b = card('pstore', storeArt(itemArt(it), shown, { owned }), h('span', { class: 'pstitle', title: it.title }, shown),
        h('span', { class: 'psprice' }, owned ? t('store.owned') : priceLine(it.price, { free: it.free })));
      row.append(register(s, b, () => onOpenItem && onOpenItem(it)));
    }
    s.el.append(heading(t(EXTRA_TITLE[key])), row);
  }
  /** `rel` = { dlc, demo, similar, offline } or null while loading; `failed` when the call itself failed. */
  function setExtras(rel, failed = false, base = '') {
    // the backend sends the demo as one item, the others as lists
    const lists = rel ? { dlc: rel.dlc || [], demo: rel.demo ? [rel.demo] : [], similar: rel.similar || [] } : { dlc: [], demo: [], similar: [] };
    for (const k of ['dlc', 'demo', 'similar']) fillExtra(k, lists[k], base);
    extraNote.textContent = failed ? t('rel.fail') : !rel ? t('rel.loading') : !['dlc', 'demo', 'similar'].some((k) => lists[k].length) ? t('rel.none') : '';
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
    if (!d || !d.hasData) setNote(t('det.noData'));
    else {
      setNote('');
      fillAbout(d); fillTrailers(d); fillShots(d);
      refocus();
      enter([by.about.el, by.trailers.el, by.shots.el], 0);
      const steam = game.source === 'steam' || /^steam:/.test(game.id);
      if (steam) skeleton(by.reviews, 'det.reviews');
      once('r', game.id, api.getGameReviews).then((r) => {
        if (my !== token) return;
        fillReviews(r);
        refocus();
      }).catch((e) => { console.error(e); if (my === token) clearSec(by.reviews); });
    }
    loadOptional(game, my);
  }

  // PCGamingWiki, time to beat, own screenshots, achievements, friends: asked after the page is up, each on its own; a failure stays silent
  function loadOptional(game, my) {
    const run = (kind, ask, fill, key) => once(kind, game.id, ask).then((r) => { if (my !== token) return; fill(r); refocus(); }).catch(() => { if (my === token && key) { clearSec(by[key]); refocus(); } });
    if (game.source === 'steam' || /^steam:/.test(game.id)) skeleton(by.pcgw, 'det.pcgw');
    run('pcgw', api.getPcgw, fillPcgw, 'pcgw');
    run('hltb', (id) => api.getHltb(id, game.title), fillHltb);
    run('mine', api.getLocalScreenshots, fillMine);
    trophiesOf(game.id).then((r) => { if (my !== token) return; fillTrophies(r); refocus(); }).catch(() => { if (my === token) { clearSec(by.tro); refocus(); } });
    run('friends', api.getFriends, fillFriends);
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
    // final on-screen centres (row scroll targets), so a running smooth scroll cannot change the choice
    const mid = (b) => { const r = b.closest('.prow'); const sl = r ? (r._to != null ? r._to : r.scrollLeft) : 0; return b.offsetLeft + b.offsetWidth / 2 - sl; };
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

/** The optional blocks depend on settings the user can change: forget their (possibly empty) answers. */
export function forgetOptional() {
  forgetTrophies();
  for (const k of [...memo.keys()]) if (/^(friends|hltb)\|/.test(k)) memo.delete(k);
}
