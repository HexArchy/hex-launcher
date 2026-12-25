// Second screen of the game page: description, trailers, screenshots, reviews and optional blocks, loaded lazily.
// Store data is plain text from the backend (HTML is already reduced there) and goes in via textContent.
// Navigation is row based: up/down between rows, left/right inside a row.
import { h, ico, enter } from '../dom.js';
import { api, onDetailsUpdated } from '../ipc.js';
import { t, lang, steamLang, locale } from '../i18n.js';
import { storeArt, itemArt } from '../parts/storecard.js';
import { priceLine, dateYearText } from '../parts/priceline.js';
import { unitPx } from '../scale.js';
import { state, set, subscribe, gameById, isChild, feature } from '../state.js';
import { askFit } from '../downloads.js';
import { createViewer } from '../parts/viewer.js';
import { openMedia, mediaCard, isClip, onMediaGone } from '../media.js';
import { trophiesOf, forgetTrophies, trophyIcon, trophyName, rarityText, dayOf, platinumBadge, lineText } from '../trophies.js';
import { dragScroll } from '../parts/dragscroll.js';
import { openGameTrophies, openManage, openPatchNotes } from '../open.js';
import { sessionWhen, sessionsText } from './history.js';
import { sessionMenu, removedMenu } from '../parts/sessionfix.js';
import { fmtDur, sourceName } from '../util.js';
import { storeTitle } from '../edits.js';
import { fitText, fitDetails, fitTitle } from '../parts/willrun.js';
import { withCloud } from '../stream.js';
import { onNetworkBack } from '../offline.js';
import { isQuiet } from '../parts/quiet.js';
import { isAway } from '../parts/noteline.js';
import { emptyState } from '../parts/empty.js';
import { askNote } from '../usernote.js';
import { leftParts, sessionLine, noteCard } from '../parts/leftoff.js';
import { cardsOf } from '../parts/framesline.js';
import { ownedGameFor, platformName } from '../friends.js';

/** A carousel with native scroll that can also be dragged; a drag cancels the pending focus parking. */
const prow = () => { const r = h('div', { class: 'prow' }); return dragScroll(r, { onStart: () => { clearTimeout(r._fix); r._to = null; } }); };

export const storeLang = steamLang;
/** An English text on a page in another language: Russian and Ukrainian show it by the letters, the others by the small words. */
const isForeign = (s) => (/^(ru|uk)$/.test(lang()) ? !/[Ѐ-ӿ]/.test(s) : lang() !== 'en' && (s.match(/\b(the|and|of|with|your|you|is)\b/gi) || []).length > Math.max(2, s.split(' ').length / 20));

const U = unitPx;
const reduced = () => document.documentElement.classList.contains('reduce-motion');
const memo = new Map();   // `${kind}|${id}|${lang}` -> { p: Promise, at }; the backend has the disk cache, this saves round trips
// what changes while the app runs is asked again after a while
const LIVE_MS = { fit: 60000, mine: 120000, news: 6 * 3600000 };
const MEMO_MAX = 160;   // the oldest go first
function once(kind, id, fn) {
  const k = `${kind}|${id}|${storeLang()}`;
  const e = memo.get(k);
  if (e && !(LIVE_MS[kind] && Date.now() - e.at > LIVE_MS[kind])) return e.p;
  memo.delete(k);
  const p = fn(id, storeLang()).catch((err) => { if (memo.get(k) && memo.get(k).p === p) memo.delete(k); throw err; });
  memo.set(k, { p, at: Date.now() });
  while (memo.size > MEMO_MAX) memo.delete(memo.keys().next().value);
  return p;
}

onNetworkBack(() => memo.clear());   // an empty answer without a network says nothing

/** Asks for what the store says about a game before its page needs it. Null when that is not the moment: no network, or nobody looks. */
export const prefetchDetails = (id) => (state.offline || isQuiet() ? Promise.resolve(null) : once('d', id, api.getGameDetails));

const newer = new Set();   // the open pages: fn({ id, kind })
/** The backend showed a kept answer and has a newer one now (src/details.rs). */
let hears = false;
function hearUpdates() {
  if (hears) return;
  hears = true;
  onDetailsUpdated((e) => {
    const of = `${e.kind === 'reviews' ? 'r' : 'd'}|${e.id}|`;
    for (const k of [...memo.keys()]) if (k.startsWith(of)) memo.delete(k);
    newer.forEach((fn) => fn(e));
  }).catch((e) => console.error(e));
}
/** So long the page waits for what is on this PC before it says which row comes first. */
const SETTLE_MS = 400;
const idle = window.requestIdleCallback ? (fn) => requestIdleCallback(fn, { timeout: 300 }) : (fn) => setTimeout(fn, 30);

const ORDER = ['fix', 'price', 'left', 'about', 'fit', 'trailers', 'shots', 'news', 'sess', 'ran', 'reviews', 'pcgw', 'hltb', 'mine', 'tro', 'friends', 'dlc', 'demo', 'similar', 'dev'];
/** Who has the game installed knows what it is: what is one's own and what is new comes before the words and pictures of the store. */
const OWN = ['sess', 'ran', 'mine', 'tro', 'news'];
export const sectionOrder = (installed) => (installed ? ORDER.flatMap((k) => (k === 'about' ? [...OWN, k] : OWN.includes(k) ? [] : [k])) : ORDER);

export function createDetails({ onUp, onOpenItem = null, onNote = null }) {
  const secs = ORDER.map((key) => ({ key, el: h('section', { class: 'psect ' + key }), btns: [] }));
  const by = Object.fromEntries(secs.map((s) => [s.key, s]));
  const extraNote = h('div', { class: 'pnote small' });
  extraNote.hidden = true;
  const content = h('div', { class: 'pcontent' }, ...secs.map((s) => s.el), extraNote);
  const scroller = h('div', { class: 'pscroll' }, content);
  const viewer = createViewer();
  const el = h('div', { class: 'pdet' }, scroller, viewer.el);
  // a manual scroll cancels the pending snap-back timers and the cached row targets
  const manual = () => { clearTimeout(scroller._fix); scroller.querySelectorAll('.prow').forEach((r) => { clearTimeout(r._fix); r._to = null; }); };
  scroller.addEventListener('wheel', manual, { passive: true });
  scroller.addEventListener('pointerdown', manual, { passive: true });

  let cur = null, token = 0, pos = null, active = false, auto = false, missing = false, old = false, hold = 0, folds = {};   // missing: the page itself did not come; old: it was read before the network came back; hold: until then the focused row stays in view while the page fills; auto: nobody chose this place yet; folds: how each opened text is shown short again
  // the ring takes the first row once it is known which that is, and stays on it: what comes later goes around it.
  // calm: the rows of this PC are there (or took too long); got: the store has answered, one way or the other
  let calm = false, got = false, seen = null, fullOn = false;   // seen: the store's words on the screen; fullOn: the long text is open
  // the trophies changed (a session ended, a scan step): ask again
  subscribe((keys) => {
    if (keys.has('libVer') && active && cur) loadSessions(cur, token);   // a session of this game may have ended
    if (!keys.has('trophyVer') || !active || !cur) return;
    const my = token;
    trophiesOf(cur.id).then((r) => { if (my === token && active) { steady(() => fillTrophies(r)); refocus(); } });
  });
  hearUpdates();
  newer.add(({ id, kind }) => {
    if (!cur || cur.id !== id) return;
    if (!active) { old = true; return; }
    const my = token;
    if (kind === 'reviews') askReviews(cur, my);
    else once('d', id, api.getGameDetails).then((d) => { if (my !== token || !d || !d.hasData) return; steady(() => fillStore(d)); refocus(); }).catch(() => {});
  });

  const rows = () => secs.filter((s) => s.btns.length);
  /** The order of the sections for this game; the keys walk `secs`. A page of the store sells, so it keeps the store's. */
  function arrange(game) {
    const order = sectionOrder(!onOpenItem && !!(gameById(game.id) || {}).installed);
    if (secs.every((s, i) => s.key === order[i])) return;
    secs.sort((a, b) => order.indexOf(a.key) - order.indexOf(b.key));
    content.append(...secs.map((s) => s.el), extraNote);
  }
  /** What fills in above the row one is in does not push it away. A mouse that only rests on a row at the top chose nothing. */
  function steady(fill) {
    const el = pos && (scroller.scrollTop || state.input !== 'mouse') ? by[pos.key].el : null, y = el && el.offsetTop - scroller.scrollTop;
    fill();
    const d = el && el.offsetParent ? el.offsetTop - scroller.scrollTop - y : 0;
    if (d) scroller.scrollTop += d;
  }
  // one ring at a time: a clicked tile keeps DOM focus too, whose :focus-visible ring would stay
  const clearFocus = () => {
    el.querySelectorAll('.is-focus').forEach((b) => b.classList.remove('is-focus'));
    const a = document.activeElement;
    if (a && a !== document.body && el.contains(a) && a.blur) a.blur();
  };

  /** `side`: the tiles move so that this one stands first. Without it they stay where they are when it is in sight. */
  function scrollRow(s, btn, instant, side = true) {
    const behavior = reduced() || instant ? 'auto' : 'smooth';
    // the focused row is parked fully below the fixed header; the last row stops at the end of the content.
    // A smooth scroll can be cut short by a newer one or a re-layout, so a timer finishes both moves.
    const topOf = () => (rows()[0] === s ? 0 : Math.max(0, Math.min(s.el.offsetTop - 56 * U(), scroller.scrollHeight - scroller.clientHeight)));
    scroller.scrollTo({ top: topOf(), behavior });
    clearTimeout(scroller._fix);
    scroller._fix = setTimeout(() => { const t2 = topOf(); if (Math.abs(scroller.scrollTop - t2) > 2) scroller.scrollTop = t2; }, behavior === 'auto' ? 0 : 600);
    const r = s.el.querySelector('.prow');
    if (r) {
      // park the focused tile at the left margin, ring included
      const leftOf = () => {
        const at = r._to != null ? r._to : r.scrollLeft, ring = 24 * U();
        if (!side && btn.offsetLeft - ring >= at && btn.offsetLeft + btn.offsetWidth + ring <= at + r.clientWidth) return at;
        return Math.max(0, Math.min(r.scrollWidth - r.clientWidth, btn.offsetLeft - 230 * U()));
      };
      r._to = leftOf();
      r.scrollTo({ left: r._to, behavior });
      clearTimeout(r._fix);
      r._fix = setTimeout(() => { r._to = leftOf(); if (Math.abs(r.scrollLeft - r._to) > 2) r.scrollLeft = r._to; }, behavior === 'auto' ? 0 : 600);
    }
  }

  function focusAt(key, c, { scroll = true, side = true } = {}) {
    const s = by[key];
    if (!s || !s.btns.length) return false;
    c = Math.max(0, Math.min(s.btns.length - 1, c));
    pos = { key, c };
    auto = false;
    const b = s.btns[c];
    if (!b.classList.contains('is-focus')) { clearFocus(); b.classList.add('is-focus'); }   // there already: an arrow at the end of a row moved nothing (js/nav.js)
    if (scroll) { hold = 0; scrollRow(s, b, false, side); }
    return true;
  }
  const focusFirst = () => { const r = rows()[0]; return r ? (auto = focusAt(r.key, 0, { scroll: scroller.scrollTop > 0 && state.input !== 'mouse' })) : false; };   // the row that had the ring is gone: not out of sight

  const card = (cls, ...kids) => h('button', { class: 'pcard ringable ' + cls, type: 'button' }, ...kids);
  /** Without `fn` the card only tells: it takes the focus to be read, and the hint bar promises nothing for it. */
  const register = (s, btn, fn) => {
    if (!fn) btn.dataset.fact = '';
    btn.addEventListener('pointerenter', () => { if (active && state.input === 'mouse') focusAt(s.key, s.btns.indexOf(btn), { scroll: false }); });
    btn.addEventListener('click', () => { auto = false; if (fn) fn(); });   // pressed: it is chosen, and Back returns to it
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
    // Steam answers l=russian in English for some games: say so instead of mixing languages silently
    if (short && isForeign(short + ' ' + d.about.join(' '))) parts.push(h('p', { class: 'pdim' }, t(d.source === 'wikipedia' ? 'det.enOnlyWiki' : d.source === 'epic' || d.source === 'gog' ? 'det.enOnlyStore' : 'det.enOnly')));
    const rest = d.about.filter((p) => p !== short);
    const hasMore = rest.join('').length > 60;
    if (hasMore) {
      const full = h('div', { class: 'pfull' }, rest.map((p) => h('p', null, p)));
      full.hidden = true;
      const tg = card('ptoggle', t('det.full'));
      const show = (on) => { fullOn = on; full.hidden = !on; tg.textContent = t(on ? 'det.short' : 'det.full'); };
      if (fullOn) show(true);   // newer words for a text that is being read
      folds.about = () => show(false);
      register(s, tg, () => {
        show(full.hidden);
        requestAnimationFrame(() => pos && focusAt(pos.key, pos.c));
      });
      parts.push(full, h('div', { class: 'ptoggle-row' }, tg));
    }
    const meta = [[t('det.developer'), d.developers.join(', ')], [t('det.publisher'), d.publishers.join(', ')],
      [t('det.release'), d.releaseDate], [t('det.genres'), d.genres.join(', ')]].filter(([, v]) => v);
    if (meta.length) parts.push(h('div', { class: 'pmeta' }, meta.map(([k, v]) => h('div', { class: 'k' }, h('span', null, k), h('b', null, v)))));
    // non-Steam facts name their source (Wikipedia's licence asks for the credit)
    const src = { wikipedia: 'det.srcWiki', riot: 'det.srcRiot', epic: 'det.srcEpic', gog: 'det.srcGog' }[d.source];
    if (src) parts.push(h('p', { class: 'pdim psrc' }, t(src)));
    if (cur && cur.family) parts.push(h('p', { class: 'pdim psrc' }, `${sourceName(cur.source)} · ${t('det.family')}`));   // played through the family of the store, not bought
    s.el.append(...parts);
  }

  /** What the store says. Only what reads differently is drawn again. */
  function fillStore(d) {
    const { movies, screenshots, ...words } = d, was = seen || {}, same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    seen = { words, movies, screenshots };
    if (!same(words, was.words)) fillAbout(d);
    if (!same(movies, was.movies)) fillTrailers(d);
    if (!same(screenshots, was.screenshots)) fillShots(d);
  }

  // library games that were neither played nor installed here: will it run, and the requirements behind the answer
  function fillFit(r) {
    const s = by.fit;
    clearSec(s);
    if (!r) return;
    const full = fitDetails(r);
    const chev = h('span', { class: 'schev' }, ico('chevron'));
    const row = card('pfit', h('b', null, withCloud(fitText(r), r, state.pageId)), full ? chev : null);
    const show = (on) => { full.hidden = !on; chev.classList.toggle('open', on); };
    if (full) { show(false); folds.fit = () => show(false); }
    register(s, row, () => { if (full) { show(full.hidden); requestAnimationFrame(() => pos && focusAt(pos.key, pos.c)); } });
    s.el.append(heading(fitTitle()), row, ...(full ? [full] : []));
  }

  const thumb = (src) => (src ? h('img', { alt: '', draggable: 'false', decoding: 'async', src }) : h('i', { class: 'pnoimg' }));

  function fillTrailers(d) {
    const s = by.trailers;
    s.el.textContent = '';
    s.btns = [];
    if (!d.movies.length) return;
    const row = prow();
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
    const row = prow();
    d.screenshots.forEach((sh, i) => {
      const b = card('pshot', thumb(sh.thumb));
      b.setAttribute('aria-label', t('det.shotN', { i: i + 1, n: d.screenshots.length }));   // a picture says nothing to a screen reader
      row.append(register(s, b, () => viewer.open('image', d.screenshots, i)));
    });
    s.el.append(heading(t('det.screens')), row);
  }

  // Steam's own label is English, so the 1-9 score is worded in the interface language (0 = too few reviews)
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
      const row = prow();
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

  // optional blocks hide themselves when their data is missing; never an error line
  const fact = (label, value, cls = '') => card('pfact ' + cls, h('span', { class: 'pfl' }, label), h('b', { class: 'pfv' }, value));
  const STATE_KEY = { true: 'pcgw.yes', false: 'pcgw.no', hackable: 'pcgw.hackable', limited: 'pcgw.limited', full: 'pcgw.full', yes: 'pcgw.yes', no: 'pcgw.no' };
  const stateText = (v) => t(STATE_KEY[v] || 'pcgw.no');
  const rowOf = (s, cards, title) => {
    const row = prow();
    cards.forEach((c) => row.append(register(s, c)));
    s.el.append(heading(title), row);
  };
  const clearSec = (s) => { s.el.textContent = ''; s.btns = []; };
  // a placeholder row while an optional block loads; not focusable
  const skeleton = (s, titleKey) => {
    clearSec(s);
    s.el.append(heading(t(titleKey)), h('div', { class: 'pskel-row', 'aria-hidden': 'true' }, h('i', { class: 'pskel' }), h('i', { class: 'pskel' }), h('i', { class: 'pskel' })));
  };

  function fillPcgw(p) {
    const s = by.pcgw;
    clearSec(s);
    if (!p) return;
    const cards = [];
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

  // what Hex Launcher recorded: the sum of several first, then the latest sessions
  function fillSessions(r) {
    keepOwn('sess', r);
    const s = by.sess;
    clearSec(s);
    if (!r || !(r.count || r.removed.length)) return;
    // choosing one corrects it; the page hears of the change like of any other and asks again
    const done = () => {}, row = prow(), add = (el, run) => row.append(register(s, el, run && (() => run(el))));
    if (r.count > 1) add(fact(t('hist.viaHex') + ' · ' + sessionsText(r.count), fmtDur(r.secs)));
    for (const x of r.sessions) add(fact(sessionWhen(x), fmtDur(x.secs)), (el) => sessionMenu(el, x, { done }));
    if (r.removed.length) add(fact(t('sf.removed'), String(r.removed.length)), (el) => removedMenu(el, r.removed, { done }));
    s.el.append(heading(t('hist.game')), row);
  }
  // how it ran the last time (parts/framesline.js)
  function fillRan(r) {
    const s = by.ran;
    clearSec(s);
    if (!r) return;
    rowOf(s, cardsOf(r).map(([label, value, wide]) => fact(label, value, wide ? 'wide' : '')), t('ran.title'));
    if (r.word) s.el.append(h('p', { class: 'ranhow' }, t('ran.howText')));
  }
  /** Opened from a line on the page ("how it ran", "will it run"): its cards are there at once and keep the focus while the rest comes in above them. */
  function show(key, r) {
    if (!r) return;
    (key === 'ran' ? fillRan : fillFit)(r);
    focusAt(key, 0);
    hold = Date.now() + 8000;
  }
  function loadSessions(game, my, asked = api.gameSessions(game.id)) {
    return asked.then((r) => { if (my !== token) return; steady(() => fillSessions(r)); refocus(); }).catch(() => {});
  }

  // "Where you left off" (parts/leftoff.js): only for a game not played for three weeks. `own` collects its answers; `ready` when it may show
  let own = null, leftOn = false, leftShots = new Set(), mineAll = null;
  function keepOwn(key, r) {
    if (!own || own[key] === r) return;
    own[key] = r;
    if (own.ready) { steady(fillLeft); refocus(); }
  }
  function fillLeft() {
    const s = by.left, id = cur.id, g = gameById(id), was = leftOn;
    clearSec(s);
    const p = own && g && isAway(g) ? leftParts(own, isClip) : null, had = [...leftShots].join();
    leftOn = !!p;
    leftShots = new Set(p ? p.shots.map((x) => x.path) : []);
    if (p) {
      const row = prow();
      if (p.note) row.append(register(s, noteCard(p.note, card), async () => {
        const now = await askNote(g, p.note);
        if (now != null && cur && cur.id === id) { keepOwn('note', now); if (onNote) onNote(g); }
      }));
      for (const x of p.shots) row.append(register(s, mediaCard(x, card), () => openMedia({ game: id, path: x.path })));
      for (const x of p.trophies) row.append(register(s, trophyCard(x), () => openGameTrophies(id, { focus: x.id })));
      s.el.append(heading(t('left.title')), ...(p.session ? [sessionLine(p.session)] : []), row);
    }
    if (mineAll && had !== [...leftShots].join()) fillMine(mineAll);
    if (leftOn && !was) enter([s.el], 0);
  }
  function askOwnNote(g, my) {
    if (!g.addon) api.gameNote(g.id).then((s) => { if (my === token) keepOwn('note', s || ''); }).catch(() => {});
  }
  /** Asks beside the details, not after them, so the section is there while the page still fades in. A slow answer (trophies) joins later. */
  function loadLeft(game, my) {
    own = null;
    leftOn = false;
    leftShots = new Set();
    mineAll = null;
    const g = gameById(game.id);
    if (!g || !isAway(g)) return undefined;
    const mine = own = {}, sess = api.gameSessions(g.id);
    const put = (key, p) => p.then((r) => { if (my === token) keepOwn(key, r); }).catch(() => {});
    const show = () => { if (my === token && own === mine && !mine.ready) { mine.ready = true; steady(fillLeft); refocus(); } };
    const note = g.addon ? Promise.resolve('') : api.gameNote(g.id).then((s) => s || '');
    Promise.all([put('sess', sess), put('note', note), put('shots', once('mine', g.id, api.mediaGame)), put('tro', trophiesOf(g.id))]).then(show);
    setTimeout(show, 400);
    return sess;
  }

  function fillMine(r) {
    mineAll = r;
    keepOwn('shots', r);
    const s = by.mine;
    clearSec(s);
    if (!r || !r.items.length) return;
    const items = r.items.filter((x) => !leftShots.has(x.path));   // the latest ones may stand in "Where you left off"
    if (!items.length) return;
    const row = prow(), game = cur.id;
    for (const x of items) row.append(register(s, mediaCard(x, card), () => openMedia({ game, path: x.path })));
    if (r.total > 3) row.append(register(s, card('pshot pall', t('md.allN', { n: r.total })), () => openMedia({ game })));
    s.el.append(heading(t('det.myShots')), row);
  }

  onMediaGone(() => {
    for (const k of [...memo.keys()]) if (k.startsWith('mine|')) memo.delete(k);
    if (!cur) return;
    const my = token;
    api.mediaGame(cur.id).then((r) => { if (my === token) { steady(() => fillMine(r)); refocus(); } }).catch(() => {});
  });

  // a summary card (the cup, or the platinum badge at 100 %), then the earned trophies latest first, then the locked ones;
  // a hidden one that is still locked is blurred
  function trophyCard(x) {
    const secret = x.hidden && !x.unlocked;
    const sub = x.unlocked ? (x.at ? t('tro.at', { date: dayOf(x.at) }) : '') : t('tro.locked');
    return card('pfact trophy' + (x.unlocked ? '' : ' locked') + (secret ? ' secret' : ''), trophyIcon(x),
      h('span', { class: 'tbody' }, h('b', { class: 'pfv' }, trophyName(x)), secret ? h('span', { class: 'pfl' }, t(x.canShow ? 'tro.showHint' : 'tro.hiddenHint')) : (x.desc ? h('span', { class: 'pfl' }, x.desc) : null),
        h('span', { class: 'pfl trar' }, h('em', null, rarityText(x))), sub ? h('span', { class: 'pfl dim' }, sub) : null));
  }
  function fillTrophies(g) {
    keepOwn('tro', g);
    const s = by.tro;
    clearSec(s);
    if (!g || !g.total) return;
    const bar = h('span', { class: 'tbar' }, h('i', { style: `width:${Math.max(g.unlocked ? 3 : 0, g.percent)}%` }));
    const sum = card('pfact tsum' + (g.platinum ? ' plat' : ''), g.platinum ? platinumBadge() : h('b', { class: 'pfv' }, lineText(g)),
      g.platinum ? h('span', { class: 'pfl' }, t('tro.summary', { u: g.unlocked, n: g.total })) : null, bar);   // the line on top has the numbers already
    const row = prow();
    const gid = cur && cur.id;
    row.append(register(s, sum, () => openGameTrophies(gid)));
    const head = heading(t('det.tro')), rest = g.items.slice(0, 100);
    const more = (n) => rest.splice(0, n).forEach((x) => row.append(register(s, trophyCard(x), () => openGameTrophies(gid, { focus: x.id }))));
    const later = () => idle(() => { if (s.el.firstChild !== head) return; more(12); if (rest.length) later(); });
    more(Math.max(12, pos && pos.key === 'tro' ? pos.c + 6 : 0));   // a screenful, and never less than where the ring is
    s.el.append(head, row);
    if (rest.length) later();
  }

  /** Who plays this game now, from the friends list: nobody while it is switched off or cannot be fresh. */
  function fillFriends(view, game) {
    const s = by.friends;
    clearSec(s);
    const here = (g) => g && ((ownedGameFor(g) || {}).id === game.id || (g.appid && 'steam:' + g.appid === game.id));
    const people = (view && view.enabled && !state.offline ? view.people : []).filter((p) => here(p.game)).slice(0, 8);
    if (!people.length) return;
    const row = prow();
    for (const p of people) {
      const line = p.join ? t('soc.can') + ' · ' + p.game.title : platformName(p.gamePlatform);
      row.append(register(s, card('pfact friend same', h('b', { class: 'pfv' }, p.name), h('span', { class: 'pfl' }, line)),
        () => set({ overlayAt: { friend: p.key, top: true }, friendsFrom: null, overlay: 'friends' })));
    }
    s.el.append(heading(t('det.friends')), row);
  }

  // Store games only: add-ons, the demo and similar games (from shop_related), as tiles after the reviews.
  const EXTRA_TITLE = { dlc: 'rel.dlc', demo: 'rel.demo', similar: 'rel.similar', dev: 'rel.dev' };
  const EXTRA_KEYS = ['dlc', 'demo', 'similar', 'dev'];
  /** Price history of a store page (nodes or null). */
  function setPrices(nodes) {
    const s = by.price;
    clearSec(s);
    if (nodes) s.el.append(heading(t('store.history')), register(s, card('phx', ...nodes)));
  }
  // add-ons repeat the base game's name ("ELDEN RING Shadow of the Erdtree"): the DLC row shows only the rest
  function shortAddon(title, base) {
    const b = (base || '').trim(), tt = title.trim();
    if (!b || tt.length <= b.length || tt.slice(0, b.length).toLowerCase() !== b.toLowerCase()) return title;
    const rest = tt.slice(b.length);
    if (/^[A-Za-z0-9\u0400-\u04FF]/.test(rest)) return title;   // the base name ended mid-word
    const cut = rest.replace(/^[\s:\-\u2013\u2014|]+/, '').trim();
    return cut.length >= 3 ? cut : title;
  }
  function fillExtra(key, items, base, who = '') {
    const s = by[key];
    s.el.textContent = '';
    s.btns = [];
    if (!items || !items.length) return;
    const row = prow();
    for (const it of items) {
      const owned = it.ownership && it.ownership.owned;
      const shown = key === 'dlc' ? shortAddon(it.title, base) : it.title;
      const b = card('pstore', storeArt(itemArt(it), shown, { owned }), h('span', { class: 'pstitle', title: it.title }, shown),
        h('span', { class: 'psprice' }, owned ? t('store.owned') : priceLine(it.price, { free: it.free })));
      row.append(register(s, b, () => onOpenItem && onOpenItem(it)));
    }
    s.el.append(heading(t(EXTRA_TITLE[key], { who })), row);
  }
  /** `rel` = { dlc, demo, similar, offline } or null while loading; `failed` when the call itself failed. */
  function setExtras(rel, failed = false, base = '') {
    // the demo comes as one item, the others as lists
    const lists = rel ? { dlc: rel.dlc || [], demo: rel.demo ? [rel.demo] : [], similar: rel.similar || [], dev: (rel.developer && rel.byDeveloper) || [] } : { dlc: [], demo: [], similar: [], dev: [] };
    for (const k of EXTRA_KEYS) fillExtra(k, lists[k], base, (rel && rel.developer) || '');
    extraNote.textContent = failed ? t('rel.fail') : !rel ? t('rel.loading') : !EXTRA_KEYS.some((k) => lists[k].length) ? t(!rel.offline ? 'rel.none' : state.offline ? 'ap.offline' : 'ed.e.offline') : '';
    extraNote.hidden = !extraNote.textContent;
    refocus();
  }
  /** The line above the sections; `hint` and `act` ({ label, run }) make it a state with one way on, so the focus always has a place. */
  const setNote = (txt, hint = '', act = null) => {
    by.fix.btns = [];
    by.fix.el.replaceChildren();
    if (!txt) return;
    const e = emptyState({ title: txt, hint, acts: act ? [{ label: act.label, run: () => {} }] : [], wait: txt === t('det.loading') });
    by.fix.el.append(e.el);
    if (act) register(by.fix, e.btns[0], act.run);
  };

  // after the rows were (re)built, keep the focus where it was or take the first row
  function refocus() {
    if (!active) return;
    if (pos && by[pos.key].btns.length) { const was = auto; focusAt(pos.key, pos.c, { scroll: false }); auto = was; if (Date.now() < hold) scrollRow(by[pos.key], by[pos.key].btns[pos.c], true, false); }
    else {
      pos = null;
      const first = rows()[0];
      if (first && calm && (got || secs.indexOf(first) < secs.indexOf(by.about))) focusFirst();   // the store's words may still come above it
    }
  }

  /** Without a network "no data" is not known: the same one line for all of it, and it fills itself in later. */
  function lost(game) {
    missing = true;
    const say = () => setNote(t('det.fail'), t(state.offline ? 'ap.offline' : 'store.offlineHint'), { label: t('cat.retry'), run: () => load(game) });
    if (auto) say(); else steady(say);   // whoever has not gone anywhere sees it
    if (auto) pos = null;   // and has the mark on its button
    refocus();
  }
  onNetworkBack(() => { if (!cur) return; if (!active) old = true; else if (missing) load(cur, true); else loadOptional(cur, token); });

  /** `keep`: what is on the screen stays until the answer is there, and so does the focus. */
  function askReviews(game, my) {
    once('r', game.id, api.getGameReviews).then((r) => {
      if (my !== token) return;
      steady(() => fillReviews(r));
      refocus();
    }).catch(() => { if (my === token) steady(() => clearSec(by.reviews)); });
  }
  async function load(game, keep = false) {
    const my = ++token;
    missing = old = false;
    hold = 0;
    if (!keep) {
      secs.forEach((s) => { if (s.key !== 'price' && !EXTRA_KEYS.includes(s.key)) { s.el.textContent = ''; s.btns = []; } });
      pos = null;
      folds = {};
      calm = got = fullOn = false;
      seen = null;
      setNote(t('det.loading'));
    }
    const sess = keep ? undefined : loadLeft(game, my);
    // what does not come from the store's page does not wait for it, nor for its failure
    const near = loadOptional(game, my, sess);
    Promise.race([Promise.allSettled(near), new Promise((r) => { setTimeout(r, SETTLE_MS); })]).then(() => { if (my !== token || calm) return; calm = true; if (!got && rows().length) setNote(''); refocus(); });   // with rows to look at, "loading" only takes the room above them
    let d;
    try { d = await once('d', game.id, api.getGameDetails); } catch (e) { if (my === token) { got = true; console.error(e); lost(game); } return; }
    if (my !== token) return;
    got = true;
    if ((!d || !d.hasData) && state.offline) lost(game);
    else if (!d || !d.hasData) {
      // a store page has nothing to manage: there the line stays alone
      steady(() => { if (gameById(game.id) && !isChild()) setNote(t('det.noData'), t('det.noDataHint'), { label: t('mg.title'), run: () => openManage(game.id) }); else setNote(t('det.noData')); });
      refocus();
    }
    else {
      if (keep && pos && pos.key !== 'fix') hold = state.input === 'mouse' ? 0 : Date.now() + 8000;
      const steam = game.source === 'steam' || /^steam:/.test(game.id);
      steady(() => {
        setNote('');
        fillStore(d);
        if (steam && !isChild() && !by.reviews.el.firstChild) skeleton(by.reviews, 'det.reviews');
      });
      refocus();
      if (!keep) enter([by.about.el, by.trailers.el, by.shots.el], 0);
      if (!isChild()) askReviews(game, my);
    }
  }

  // the latest official update notes, only for games of the library; the card opens them all
  function fillNews(posts, id) {
    const s = by.news;
    clearSec(s);
    const p = posts && posts[0];
    if (!p) return;
    s.el.append(heading(t('news.title')), register(s, card('pnews', h('span', { class: 'pfl' }, dateYearText(p.at)), h('b', { class: 'pfv' }, p.title), p.lead ? h('span', { class: 'pnews-l' }, p.lead) : null),
      () => openPatchNotes(id, posts)));
  }

  // PCGamingWiki, time to beat, own screenshots, trophies, friends: asked beside the page of the store; a failure stays silent.
  // Answers with the promises of what may stand above the store's words
  function loadOptional(game, my, sess) {
    const near = [], run = (kind, ask, fill, key) => once(kind, game.id, ask).then((r) => { if (my !== token) return; steady(() => fill(r)); refocus(); }).catch(() => { if (my === token && key) { steady(() => clearSec(by[key])); refocus(); } });
    const child = isChild();   // only what belongs to the game and this player: no reviews, forums, screenshots of the computer or friends
    if (!child && (game.source === 'steam' || /^steam:/.test(game.id)) && !by.pcgw.el.firstChild) skeleton(by.pcgw, 'det.pcgw');
    near.push(loadSessions(game, my, sess));
    if (!child && feature('frames') && gameById(game.id)) near.push(api.framesLast(game.id).then((r) => { if (my !== token) return; steady(() => fillRan(r)); refocus(); }).catch(() => {}));
    near.push(run('mine', api.mediaGame, fillMine));
    if (!child) {
      if (gameById(game.id) && !gameById(game.id).installed) near.push(run('fit', askFit, fillFit));
      if (gameById(game.id)) near.push(run('news', api.getGameNews, (posts) => fillNews(posts, game.id)));
      run('pcgw', api.getPcgw, fillPcgw, 'pcgw');
      run('hltb', (id) => api.getHltb(id, storeTitle(game)), fillHltb);
    }
    near.push(trophiesOf(game.id).then((r) => { if (my !== token) return; steady(() => fillTrophies(r)); refocus(); }).catch(() => { if (my === token) { steady(() => clearSec(by.tro)); refocus(); } }));
    if (!child) askFriends(game, my);
    return near;
  }
  /** Not kept here: the answer comes from Hex's own memory, and the list can be switched off at any moment. */
  function askFriends(game, my) {
    api.friendsGet(false).then((v) => { if (my !== token) return; steady(() => fillFriends(v, game)); refocus(); }).catch(() => { if (my === token) steady(() => clearSec(by.friends)); });
  }

  function open(game) {
    active = true;
    arrange(game);
    clearTimeout(scroller._fix); scroller.scrollTop = 0; pos = null;   // the top is shown, so the ring is there too
    if (!cur || old || cur.id !== game.id || !rows().length) { cur = game; load(game); return; }
    if ((gameById(game.id) || {}).installed) clearSec(by.fit);   // installed since: "will it run" is answered
    refocus();
    // the same game again: trophies and sessions may have moved while the details were closed
    const my = token;
    loadSessions(game, my);
    if (!isChild()) askFriends(game, my);
    if (own) askOwnNote(game, my);
    trophiesOf(game.id).then((r) => { if (my === token && active) { steady(() => fillTrophies(r)); refocus(); } }).catch(() => {});
  }
  function reset() {
    active = false;
    viewer.close();
    clearFocus();
    // the next visit starts as the first one did
    Object.values(folds).forEach((f) => f());
    by.reviews.el.querySelectorAll('.rcard.open').forEach((b) => b.classList.remove('open'));
  }
  // the tile of row s whose centre is closest to the focused one on screen; rows differ in tile width and scroll position
  function nearest(s) {
    const from = pos && by[pos.key].btns[pos.c];
    if (!from || by[pos.key].btns.length === 1) return 0;   // one card is as wide as its row: its middle points nowhere
    // uses the final scroll targets, so a running smooth scroll cannot change the choice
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
        if (at <= 0) onUp(); else focusAt(rs[at - 1].key, nearest(rs[at - 1]), { side: false });
        return true;
      case 'down':
        if (at < 0) focusFirst(); else if (at < rs.length - 1) focusAt(rs[at + 1].key, nearest(rs[at + 1]), { side: false });
        return true;
      case 'left': if (pos) focusAt(pos.key, pos.c - 1); else focusFirst(); return true;   // no ring yet: the arrow brings it, it does not scroll a row
      case 'right': if (pos) focusAt(pos.key, pos.c + 1); else focusFirst(); return true;
      case 'accept': if (pos) by[pos.key].btns[pos.c].click(); return true;
      case 'back': return false;
      default: return false;
    }
  }
  return { el, open, show, reset, command, setExtras, setPrices, get active() { return active; }, get viewing() { return viewer.isOpen(); } };
}

/** The optional blocks depend on settings the user can change: forgets their (possibly empty) answers. */
export function forgetOptional() {
  forgetTrophies();
  for (const k of [...memo.keys()]) if (/^hltb\|/.test(k)) memo.delete(k);
}
