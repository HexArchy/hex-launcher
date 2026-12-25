// "Your year in games": full-screen pages with one fact each over the art of the game it is about, and a picture to keep at the end.
// A layer of the statistics screen (stats.js opens it and hands it the commands). Left / right turn the pages, OK acts on the last one only
// (whoever taps it through the pages must not save a picture), Back leaves.
import { h, ico, reducedMotion } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { gameById, isChild } from '../state.js';
import { t, numbered, plural, locale, lang, cap } from '../i18n.js';
import { fmtDur } from '../util.js';
import { heroSrc, loadImg, pickHero, devW } from '../parts/art.js';
import { openMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';
import { drawCard, pngOf, SHAPES } from '../parts/yearcard.js';

const MOST = 9;               // pages with the picture
const TROPHIES_WAIT = 1500;   // ms: the first page does not wait longer for them
const FADE = 900;

const num = (n) => n.toLocaleString(locale());
const many = (key, n) => ({ n: num(n), w: plural(key, n) });
const day = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d); };
/** "96 часов", "3 ч 20 мин": minutes only where they matter. */
export const hoursText = (secs) => { const n = Math.floor(secs / 3600); return n >= 10 ? numbered('u.hour', n, num(n)) : fmtDur(secs); };
/** "10 месяцев", "2 года". */
export function gapText(days) {
  if (days >= 700) { const n = Math.round(days / 365.25); return numbered('u.year', n); }
  const n = Math.max(1, Math.round(days / 30.44));
  return numbered('u.month', n);
}

/** The words of a period: { year, month: null | "Ноябрь", inside: the month as it stands within a sentence, title }. */
export function periodWords(period) {
  const [y, m] = period.split('-').map(Number);
  if (!m) return { year: String(y), month: null, title: t('yr.title', { y }) };
  const first = new Date(y, m - 1, 1), inside = first.toLocaleDateString(locale(), { month: 'long' });
  const both = first.toLocaleDateString(locale(), { month: 'long', year: 'numeric' }).replace(/\s*г\.$/, '');
  return { year: String(y), month: cap(inside), inside, title: t('yr.titleM', { m: cap(both) }) };
}

/** Pages with the trophies in their place; the least telling page gives way when there are too many. */
export function withTrophies(pages, trophies) {
  if (!trophies || !trophies.count) return pages;
  const out = [...pages], last = out.length && out[out.length - 1].kind === 'games' ? out.length - 1 : out.length;
  out.splice(last, 0, { kind: 'trophies', id: trophies.id, title: trophies.game, count: trophies.count, trophy: trophies.name, rarity: trophies.rarity });
  return out.length > MOST - 1 ? out.filter((p) => p.kind !== 'games').slice(0, MOST - 1) : out;
}

/** "На 38 ч больше, чем в 2025": one line against the year before; '' when there is none, or when a year that still runs would only look small. */
export function against(kind, r) {
  const b = r.before;
  if (!b) return '';
  const d = kind === 'games' ? r.games - b.games : Math.trunc((r.secs - b.secs) / 3600);
  if (r.soFar && d <= 0) return '';
  const y = b.year, n = Math.abs(d);
  if (kind === 'games') return d ? t(d > 0 ? 'yr.vsMore' : 'yr.vsFewer', { y, n: numbered('fs.u.games', n, num(n)) }) : '';
  return d ? t(d > 0 ? 'yr.vsMore' : 'yr.vsLess', { y, n: t('fmt.h', { h: num(n) }) }) : t('yr.vsSame', { y });
}

/** What one page says: { over, big, unit, sub, than, note }. `name`: the fact is the name of a game, set smaller. */
export function pageWords(p, r) {
  const { year, month, inside: monthIn } = periodWords(r.period), M = month ? 'M' : '';
  const date = (iso) => { const d = day(iso); return d.toLocaleDateString(locale(), { day: 'numeric', month: 'long', ...(String(d.getFullYear()) === year ? {} : { year: 'numeric' }) }); };
  const hours = (secs) => { const n = Math.floor(secs / 3600); return n >= 1 ? { big: num(n), unit: plural('u.hour', n) } : { big: num(Math.floor(secs / 60)), unit: t('stats.min') }; };
  switch (p.kind) {
    case 'hours': {
      const sinceThen = r.since.startsWith(r.period);
      return { over: t('yr.hours' + M, { y: year, m: monthIn }), ...hours(p.secs), sub: t('yr.hoursSub', many('u.day', p.count)), than: against('hours', r), note: sinceThen ? t('yr.since', { d: date(r.since) }) : t('yr.sinceOnly') };
    }
    case 'top': return { over: t('yr.top' + M), big: p.title, name: true, sub: t('yr.topSub', { h: hoursText(p.secs), ...many('u.day', p.count) }) };
    case 'month': {
      const [y, m] = p.date.split('-').map(Number);
      return { over: t('yr.month'), word: true, big: cap(new Date(y, m - 1, 1).toLocaleDateString(locale(), { month: 'long' })), sub: p.title ? t('yr.monthSub', { h: hoursText(p.secs), g: p.title }) : hoursText(p.secs) };
    }
    case 'evening': {
      const n = Math.floor(p.secs / 3600), m = Math.floor((p.secs % 3600) / 60);
      const d = cap(day(p.date).toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' }));
      return { over: t(p.late ? 'yr.evening' : 'yr.day'), big: m ? t('fmt.hm', { h: n, m }) : num(n), unit: m ? '' : plural('u.hour', n), sub: p.title ? `${d}. ${p.title}` : d };
    }
    case 'find': return { over: t('yr.find'), big: p.title, name: true, sub: t('yr.findSub', { d: date(p.date), h: hoursText(p.secs) }) };
    case 'back': return { over: t('yr.back'), big: p.title, name: true, sub: t('yr.backSub', { gap: gapText(p.count), d: date(p.date) }), note: t('yr.sinceOnly') };
    case 'finished': return { over: t('yr.done'), big: p.title, name: true, sub: t('yr.doneSub', { d: date(p.date), h: hoursText(p.secs) }), note: p.count ? t('yr.doneMore', { n: num(p.count) }) : '' };
    case 'trophies': {
      const pct = p.rarity ? ' ' + t('yr.trophiesPct', { p: p.rarity.toLocaleString(locale(), { maximumFractionDigits: 1 }) }) : '';
      return { over: t('yr.trophies'), big: num(p.count), sub: t('yr.trophiesSub', { t: p.trophy, g: p.title }) + (pct ? '.' + pct : ''), note: t('yr.dated') };
    }
    default: {
      const top = r.top.slice(0, 3).map((g) => g.title);
      const list = top.length > 1 ? t('yr.and', { a: top.slice(0, -1).join(', '), b: top[top.length - 1] }) : top[0];
      return { over: t('yr.games'), big: num(p.count), sub: list ? t('yr.gamesSub', { g: list }) : '', than: against('games', r) };
    }
  }
}

/** Opens the pages inside `root`. `onClose` runs when they are left. Returns { command, close }. */
export function openYear(root, period, onClose) {
  const words = periodWords(period);
  const bg = h('div', { class: 'yr-bg', 'aria-hidden': 'true' });
  const stage = h('div', { class: 'yr-stage', 'aria-live': 'polite' });
  const marks = h('div', { class: 'yr-marks', 'aria-hidden': 'true' });
  const prev = h('button', { class: 'yr-turn prev', type: 'button', tabindex: '-1', 'aria-label': t('yr.prev'), onclick: () => go(at - 1) }, ico('back'));
  const next = h('button', { class: 'yr-turn next', type: 'button', tabindex: '-1', 'aria-label': t('yr.next'), onclick: () => go(at + 1) }, ico('back'));
  const el = h('div', { class: 'yr', role: 'dialog', 'aria-label': words.title }, bg, h('i', { class: 'yr-shade' }), stage, marks, prev, next,
    h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('yr.close'), onclick: () => close() }, ico('back')), h('p', { class: 'yr-name' }, words.title));
  let review = null, trophies = null, pages = [], at = -1, closed = false, layer = null, keep = null, artSeq = 0;
  prev.hidden = next.hidden = true;   // nothing to turn yet
  const slow = setTimeout(() => { if (!pages.length) stage.append(h('div', { class: 'yr-page' }, h('p', { class: 'yr-note' }, t('store.loading')))); }, 700);
  root.append(el);
  requestAnimationFrame(() => el.classList.add('shown'));
  const cover = setTimeout(() => root.classList.add('telling'), reducedMotion() ? 0 : 260);   // what lies under the pages is not drawn meanwhile

  function close() {
    if (closed) return;
    closed = true;
    clearTimeout(cover); clearTimeout(slow);
    root.classList.remove('telling');
    el.classList.remove('shown');
    setTimeout(() => el.remove(), reducedMotion() ? 0 : 260);
    onClose();
  }

  const late = (ms) => new Promise((r) => setTimeout(() => r(null), ms));
  Promise.all([api.yearReview(period), Promise.race([(isChild() ? Promise.resolve(null) : api.yearTrophies(period, lang())).catch(() => null), late(TROPHIES_WAIT)])]).then(([r, tr]) => {
    if (closed) return;
    if (!r) throw new Error('nothing to tell');
    review = r; trophies = tr;
    pages = [...withTrophies(r.pages, tr), ...(isChild() ? [] : [{ kind: 'keep', id: (r.top[0] || {}).id }])];   // a child's profile writes no files
    clearTimeout(slow); stage.replaceChildren(); prev.hidden = next.hidden = false;
    marks.replaceChildren(...pages.map(() => h('i')));
    const m = /[&#]yp=(\d+)/.exec(location.hash);   // design-time only: #stats&year=2026&yp=3
    go(m ? Math.min(+m[1], pages.length - 1) : 0);
  }).catch((e) => { console.warn('year', e); if (!closed) { toast(t('yr.fail')); close(); } });

  // ---- the picture behind
  async function paintArt(p) {
    const my = ++artSeq, g = p.id ? gameById(p.id) : null;
    const src = g ? heroSrc(g) : null, tile = !src && g ? imgUrl(g.cover || g.square, devW(0.4)) : null;
    let img = null;
    if (src || tile) img = await loadImg(src || tile).catch(() => null);
    if (closed || my !== artSeq) return;
    const was = layer;
    layer = h('div', { class: 'yr-art' + (img ? src ? '' : ' poster' : ' none') + (p.kind === 'keep' ? ' far' : '') + (my % 2 ? '' : ' other') }, img);
    bg.append(layer);
    void layer.offsetWidth;
    layer.classList.add('in');
    if (was) setTimeout(() => was.remove(), reducedMotion() ? 140 : FADE + 60);
    const after = pages[at + 1], ng = after && after.id ? gameById(after.id) : null, ns = ng && heroSrc(ng);
    if (ns) loadImg(ns).catch(() => {});   // the next page opens at once
  }

  // ---- the pages
  function factPage(p) {
    const w = pageWords(p, review);
    const len = [...String(w.big)].length;
    const size = w.name ? (len > 34 ? ' s3' : len > 20 ? ' s2' : ' s1') : (len > 7 ? ' s1' : '');
    const g = p.id ? gameById(p.id) : null, cover = !!g && !heroSrc(g) && !!(g.cover || g.square);   // the words stay beside the cover of paintArt()
    return h('section', { class: 'yr-page' + (cover ? ' beside' : '') },
      h('p', { class: 'yr-over' }, w.over),
      h('h2', { class: 'yr-big' + (w.name ? ' name' : w.word ? ' word' : '') + size }, h('span', null, w.big), w.unit ? h('small', null, w.unit) : null),
      w.sub ? h('p', { class: 'yr-sub' }, w.sub) : null,
      w.than ? h('p', { class: 'yr-sub than' }, w.than) : null,
      w.note ? h('p', { class: 'yr-note' }, w.note) : null);
  }

  function go(n) {
    if (!pages.length || n < 0 || n >= pages.length || n === at) return;
    const dir = n > at ? 1 : -1, first = at < 0;
    at = n;
    const p = pages[n];
    for (const o of [...stage.children]) {
      if (reducedMotion()) o.remove();
      else { o.inert = true; o.getAnimations().forEach((a) => a.cancel()); o.animate([{ opacity: 1 }, { opacity: 0, transform: `translate3d(calc(${-40 * dir} * var(--u)), 0, 0)` }], { duration: 220, easing: 'ease-in', fill: 'forwards' }).onfinish = () => o.remove(); }
    }
    keep = null;
    const page = p.kind === 'keep' ? (keep = keepPage()).el : factPage(p);
    page.setAttribute('aria-label', t('yr.page', { n: n + 1, m: pages.length }));
    stage.append(page);
    if (!reducedMotion()) {
      [...page.children].forEach((c, i) => c.animate([{ opacity: 0, transform: `translate3d(calc(${first ? 0 : 60 * dir} * var(--u)), calc(${first ? 30 : 0} * var(--u)), 0)` }, { opacity: 1, transform: 'none' }],
        { duration: 700, delay: (first ? 300 : 140) + i * 90, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'backwards' }));
    }
    [...marks.children].forEach((m, i) => m.classList.toggle('now', i === n));
    el.classList.toggle('keeping', p.kind === 'keep');
    prev.disabled = n === 0; next.disabled = n === pages.length - 1;
    paintArt(p);
  }

  // ---- the last page: a picture to keep
  const opt = { shape: 'tall', names: true, time: true };   // what was chosen stays while one turns the pages
  function keepPage() {
    const view = h('div', { class: 'yr-view', role: 'img', 'aria-label': t('yr.preview') });
    let saved = null, seq = 0, canvas = null, art, fi = 0, busy = false;
    const btn = (label, run) => h('button', { class: 'cbtn ringable yr-act', type: 'button', onclick: run }, label);
    const row = (label, value, run) => h('button', { class: 'yr-row ringable', type: 'button', onclick: run }, h('span', null, label), value);
    const save = btn(t('yr.save'), () => doSave()), copy = btn(t('yr.copy'), () => doCopy());
    const sw = (k) => h('i', { class: 'sw', 'aria-hidden': 'true' }, h('i'));
    const shape = h('b'), names = row(t('yr.names'), sw(), () => flip('names')), time = row(t('yr.time'), sw(), () => flip('time'));
    const reshape = () => { opt.shape = opt.shape === 'tall' ? 'wide' : 'tall'; sync(); };
    const form = row(t('yr.shape'), h('span', { class: 'yr-val' }, shape, ico('chevron')), () => openMenu(form, ['tall', 'wide'].map((k) => ({ label: t('yr.' + k), check: opt.shape === k, run: () => { opt.shape = k; sync(); } })), { align: 'right' }));
    form.setAttribute('aria-haspopup', 'menu');
    names.setAttribute('role', 'switch'); time.setAttribute('role', 'switch');
    copy.hidden = true;
    api.yearCanCopy().then((ok) => { copy.hidden = !ok; }).catch(() => {});
    const items = () => [save, copy, form, names, time].filter((x) => !x.hidden);
    for (const x of [save, copy, form, names, time]) x.addEventListener('pointerenter', () => { fi = items().indexOf(x); mark(); });
    const page = h('section', { class: 'yr-keep' }, h('div', { class: 'yr-frame' }, view),
      h('div', { class: 'yr-side' }, h('h2', null, t('yr.keep')), h('div', { class: 'yr-acts' }, save, copy), h('div', { class: 'yr-rows' }, form, names, time), h('p', { class: 'yr-note' }, t('yr.private'))));

    const mark = () => items().forEach((x, i) => { x.classList.toggle('on', i === fi); x.classList.toggle('focus', i === fi && x.classList.contains('cbtn')); });
    const flip = (k) => { opt[k] = !opt[k]; sync(); };

    function card() {
      const top = review.top[0], n = Math.floor(review.secs / 3600), mins = Math.floor(review.secs / 60);
      const games = numbered('u.game', review.games, num(review.games)), days = t('stats.daysPlayed', many('u.day', review.activeDays));
      const since = day(review.since).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' });
      const cups = trophies && trophies.count ? t('yr.c.trophies', many('u.trophy', trophies.count)) : null;
      return {
        over: t(words.month ? 'yr.c.month' : 'yr.c.year'), title: words.month ? `${words.month} ${words.year}` : words.year,
        big: opt.time ? num(n || mins) : num(review.games), unit: opt.time ? (n ? plural('u.hour', n) : t('stats.min')) : plural('u.game', review.games),
        facts: [days, opt.time ? games : null, cups].filter(Boolean).join('  ·  '),
        label: t(words.month ? 'yr.topM' : 'yr.top'), game: opt.names && top ? top.title : '', foot: `Hex Launcher  ·  ${t('yr.c.since', { d: since })}`,
      };
    }

    async function loadArt() {
      const g = review.top[0] && gameById(review.top[0].id);
      const path = g ? pickHero(g, 1920, 1350) || g.cover || g.square : null, src = path ? imgUrl(path, 1920) : null;
      const img = src ? await loadImg(src).catch(() => null) : null;
      return img && { img, src };
    }

    async function sync() {
      const my = ++seq;
      saved = null; save.textContent = t('yr.save');
      shape.textContent = t('yr.' + opt.shape);
      for (const [b, k] of [[names, 'names'], [time, 'time']]) { b.setAttribute('aria-checked', String(opt[k])); b.lastChild.classList.toggle('on', opt[k]); }
      if (art === undefined) art = await loadArt();
      if (closed || my !== seq) return;
      canvas = drawCard(opt.shape, card(), art);
      const [w, hh] = SHAPES[opt.shape];
      canvas.className = 'yr-canvas ' + opt.shape;
      canvas.style.aspectRatio = `${w} / ${hh}`;
      view.replaceChildren(canvas);
    }

    async function png() {
      try { return await pngOf(canvas); } catch (e) {   // a picture the page may show but not read: the card goes without it
        console.warn('year picture', e);
        return pngOf(drawCard(opt.shape, card(), null));
      }
    }
    async function once(run, fail) {
      if (busy || !canvas) return;
      busy = true;
      try { await run(); } catch (e) { console.warn('year picture', e); toast(t(fail)); }
      busy = false;
    }
    const doSave = () => (saved
      ? once(() => api.yearPictureShow(saved), 'yr.showFail')
      : once(async () => {
        const my = seq, path = await api.yearPictureSave(period, await png());
        toast(t('yr.saved', { f: String(path).split(/[\\/]/).slice(-3).join(' › ') }), 5200);
        if (my === seq) { saved = path; save.textContent = t('yr.show'); }
      }, 'yr.saveFail'));
    const doCopy = () => once(async () => { await api.yearPictureCopy(period, await png()); toast(t('yr.copied')); }, 'yr.copyFail');

    sync(); mark();
    return {
      el: page,
      command(cmd) {
        const list = items(), acts = copy.hidden ? 1 : 2;
        if (cmd === 'accept') { list[fi].click(); return true; }
        if ((cmd === 'left' || cmd === 'right') && fi >= acts) { if (list[fi] === form) reshape(); return true; }   // only the buttons lead on to the page beside
        if (cmd === 'right' && fi === 0 && acts === 2) fi = 1;
        else if (cmd === 'left' && fi === 1 && acts === 2) fi = 0;
        else if (cmd === 'down') fi = fi < acts ? acts : Math.min(fi + 1, list.length - 1);
        else if (cmd === 'up') fi = fi === acts ? 0 : fi > acts ? fi - 1 : fi;
        else return false;
        mark();
        return true;
      },
    };
  }

  return {
    close,
    command(cmd) {
      if (cmd === 'back' || cmd === 'settings') { close(); return true; }
      if (keep && keep.command(cmd)) return true;
      if (cmd === 'left' || cmd === 'pageLeft') go(at - 1);
      else if (cmd === 'right' || cmd === 'pageRight') go(at + 1);
      else if (cmd === 'first') go(0);
      else if (cmd === 'last') go(pages.length - 1);
      return true;
    },
  };
}
