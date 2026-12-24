// Statistics screen (overlay): the last 30 days, the history by day, and one month at a time. The first and the last look the same: one big number,
// a bar per day, the games played most. "Your year in games" (yearreview.js) opens from here and nowhere else.
// Reached from Settings and the notifications page. Left / right (or LB / RB) switch section and month.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, takeOverlayAt } from '../state.js';
import { t, plural, lang, locale, cap } from '../i18n.js';
import { isCjk } from '../langs.js';
import { fmtDur } from '../util.js';
import { gameIcon, heroSrc } from '../parts/art.js';
import { reveal } from '../nav.js';
import { historyDays } from './history.js';
import { sessionMenu, removedMenu } from '../parts/sessionfix.js';
import { undoLast } from '../undo.js';

let from = null;   // where the screen was opened from: 'settings' | 'notifications' | null
export const openStats = (origin = null) => { from = origin; set({ overlay: 'stats' }); };

const NS = 'http://www.w3.org/2000/svg';
const svg = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };
const dayText = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }); };
const monthName = (ym) => { const [y, m] = ym.split('-').map(Number); if (isCjk(lang())) return new Date(y, m - 1, 1).toLocaleDateString(locale(), { year: 'numeric', month: 'long' }); return cap(new Date(y, m - 1, 1).toLocaleDateString(locale(), { month: 'long' })) + ' ' + y; };   // "Декабрь 2026" / "December 2026"
const todayIso = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };


export function mountStats(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('stats.title'));
  const tabs = h('div', { class: 'stt-tabs', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = h('div', { class: 'stat-scroll' }, body);
  const art = h('div', { class: 'stt-art', 'aria-hidden': 'true' });   // the game played most, far in the back
  root.append(art, back, title, tabs, scroller);

  const PAGES = ['overview', 'history', 'months'];
  let hist = null, histFailed = false;
  let data = null, loading = false, failed = false, page = 'overview', month = null;   // month: 'YYYY-MM' of the month view (null = the current one)
  let again = 0;      // fi to go back to once the numbers are there
  const resume = () => { if (again && data && (page !== 'history' || hist)) { fi = again; again = 0; } };
  let fi = 0;         // 0..n-1: segment row buttons, then the game rows
  let segs = [], games = [];   // focusable elements: [{ el, run }]; games: rows and, after them, the ways to the year
  let story = null;   // the open "year in games"
  let lit = null, days = null;   // the element with the focus; the history list, which grows on the way down
  let leads = 0;      // how many of `games` at the end are not games

  const tabBtn = (label, on, run) => h('button', { class: 'stt-tab' + (on ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(on), onclick: run }, label);

  let seq = 0;
  async function load() {
    const my = ++seq;
    loading = true; failed = false; render();
    let d = null, bad = false;
    try { d = await api.getStats(month); } catch (e) { console.error(e); bad = true; }
    if (my !== seq) return;   // a newer month was requested meanwhile
    if (!bad) data = d; failed = bad;
    loading = false;
    if (month == null && data) month = data.monthly.month;
    resume();
    render(true);
  }

  /** A session was corrected: the same place, with the new numbers. */
  const corrected = () => { if (state.overlay === 'stats') { load(); loadHistory(); } };

  async function loadHistory() {
    histFailed = false;
    let d = null;
    try { d = await api.playHistory(); } catch (e) { console.error(e); histFailed = true; }
    if (state.overlay !== 'stats') return;
    hist = d;
    if (page === 'history') { resume(); render(true); }
  }

  // older = -1 (←), newer = +1 (→); only months that have games (and the current one) are visited
  function stepMonth(d) {
    const ms = (data && data.months) || [];
    const i = ms.indexOf(month);
    const j = i - d;   // the list is newest first
    if (i < 0 || j < 0 || j >= ms.length) return false;
    month = ms[j];
    load();
    return true;
  }

  function leave() {
    const back = from; from = null;
    if (back === 'settings') set({ overlay: 'settings', settingsPage: 'stats' });
    else if (back === 'notifications') set({ overlay: 'settings', settingsPage: 'notifications' });
    else set({ overlay: null });
  }

  // by id first; a name is looked up only for a game that got another id since (once per library)
  let named = null, namedOf = null;
  function gameOf(row) {
    const g = gameById(row.id);
    if (g || !row.title) return g;
    if (namedOf !== state.games) { namedOf = state.games; named = new Map(); for (const x of state.games) if (!named.has(x.title.toLowerCase())) named.set(x.title.toLowerCase(), x); }
    return named.get(row.title.toLowerCase());
  }
  function openYearOf(period) {
    if (story) return;
    let left = false;   // the screen was closed while the file was loading
    story = { command: (cmd) => { if (cmd === 'back') { left = true; story = null; } return true; }, close: () => { left = true; story = null; } };
    import('./yearreview.js').then((m) => { if (!left) story = m.openYear(root, period, () => { story = null; }); }).catch((e) => { console.error(e); story = null; });
  }
  function openGame(row) {
    const g = gameOf(row);
    if (!g) return;
    pageFromOverlay(g.id, { page, month, fi });
  }

  // ---- pieces
  // the one action of an empty / failed screen: a button the keyboard and the pad reach like a game row
  function action(label, run) {
    const el = h('button', { class: 'cbtn ringable stt-retry', type: 'button', onclick: run }, label);
    el.addEventListener('pointerenter', () => { fi = segs.length; paint(); });
    games.push({ el, run });
    return el;
  }
  /** "36" large, "ч" small. */
  const bigTime = (secs) => { const n = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
    return h('p', { class: 'stt-huge' }, n ? [h('b', null, n.toLocaleString(locale())), h('small', null, t('fmt.h', { h: '' }).trim())] : null, n < 10 && (m || !n) ? [h('b', null, String(m)), h('small', null, t('stats.min'))] : null); };

  function dayChart(days) {
    const W = 1000, H = 300, P = 8, n = days.length, max = Math.max(3600, ...days.map((d) => d.secs));
    const bw = (W - P * 2) / n;
    const s = svg('svg', { viewBox: `0 0 ${W} ${H}`, class: 'stt-svg', role: 'img', 'aria-label': t('stats.perDay') });
    days.forEach((d, i) => {
      const hh = d.secs ? Math.max(8, (d.secs / max) * (H - 16)) : 4;
      const r = svg('rect', { x: P + i * bw + bw * 0.14, y: H - hh, width: bw * 0.72, height: hh, rx: 6, class: d.secs ? (d.date === todayIso() ? 'on today' : 'on') : 'off' });
      const tt = svg('title', {}); tt.textContent = dayText(d.date) + ': ' + fmtDur(d.secs);
      r.append(tt);
      s.append(r);
    });
    return h('div', { class: 'stt-chart' }, s, h('div', { class: 'stt-axis' }, h('span', null, dayText(days[0].date)), h('span', null, dayText(days[Math.floor(n / 2)].date)), h('span', null, dayText(days[n - 1].date))));
  }

  function gameRow(g, i) {
    const el = h('button', { class: 'stt-game ringable', type: 'button', onclick: () => { fi = segs.length + i; paint(); openGame(g); } },
      gameIcon(gameOf(g)), h('span', { class: 'stt-gn' }, g.title), h('span', { class: 'stt-gv' }, g.label || fmtDur(g.secs)));
    el.addEventListener('pointerenter', () => { fi = segs.length + i; paint(); });
    games.push({ el, run: () => openGame(g) });
    return el;
  }

  /** A quiet way to the year (or month) told page by page. */
  function lead(label, period) {
    const i = games.length;
    const el = h('button', { class: 'stt-lead ringable', type: 'button', onclick: () => { fi = segs.length + i; paint(); openYearOf(period); } }, h('span', null, label), ico('chevron'));
    el.addEventListener('pointerenter', () => { fi = segs.length + i; paint(); });
    games.push({ el, run: () => openYearOf(period) });
    leads++;
    return el;
  }

  // two rows that both round to "10 ч" but stand one above the other: show the minutes too
  function withLabels(list) {
    const same = (s) => list.filter((g) => fmtDur(g.secs) === fmtDur(s)).length > 1;
    return list.map((g) => {
      const hh = Math.floor(g.secs / 3600), m = Math.floor((g.secs % 3600) / 60);
      return { ...g, label: same(g.secs) && hh >= 1 && m ? t('fmt.hm', { h: hh, m }) : null };
    });
  }

  /** One stretch of time: { label, secs, line, days, top, ways: [[label, period]] }. */
  function panel(p) {
    const list = withLabels(p.top.slice(0, 6));
    const right = h('div', { class: 'stt-col' }, h('section', { class: 'stt-sec' }, h('h2', null, t('stats.often')),
      list.length ? h('div', { class: 'stt-games' }, list.map((g, i) => gameRow(g, i))) : h('p', { class: 'stt-none' }, t('stats.none'))));
    const left = h('div', { class: 'stt-col stt-sum' }, h('p', { class: 'stt-l' }, p.label), bigTime(p.secs), h('p', { class: 'stt-line' }, p.line),
      dayChart(p.days), p.ways.length ? h('div', { class: 'stt-ways' }, p.ways.map((w) => lead(...w))) : null);
    const g = list[0] && gameOf(list[0]), src = g ? heroSrc(g) : null;
    if (art.dataset.src !== (src || '')) { art.dataset.src = src || ''; const img = src ? h('img', { alt: '', decoding: 'async', draggable: 'false' }) : null; if (img) { img.onload = () => img.classList.add('in'); img.src = src; } art.replaceChildren(...(img ? [img] : [])); }
    return h('div', { class: 'stt-cols' }, left, right);
  }

  const dot = (...parts) => cap(parts.filter(Boolean).join('  ·  '));
  function overview(d) {
    const now = new Date(), y = now.getFullYear();
    return panel({ label: t('stats.last30'), secs: d.month.secs, line: dot(t('stats.lineToday', { a: fmtDur(d.today.secs) }), t('stats.lineWeek', { b: fmtDur(d.week.secs) })), days: d.days, top: d.top,
      ways: now.getMonth() === 11 && (d.years || []).includes(y) ? [[t('yr.title', { y }), String(y)]] : [] });   // in December one line, the rest of the year nothing
  }

  function reach(el, run, menu) {
    const i = games.length, here = () => { fi = segs.length + i; paint(); };
    el.addEventListener('click', (e) => { here(); if (e.target.closest('.hist-more')) menu(); else run(); });
    el.addEventListener('contextmenu', (e) => { e.preventDefault(); here(); menu(e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : undefined); });
    el.addEventListener('pointerenter', here);
    games.push({ el, run, menu });
    return el;
  }

  function historyView() {
    if (histFailed) return [h('p', { class: 'stt-none big' }, t('stats.loadFail')), action(t('cat.retry'), () => { histFailed = false; render(); loadHistory(); })];
    if (!hist) return [h('p', { class: 'stt-none big' }, t('store.loading'))];
    days = historyDays(hist, gameOf, (el, x) => {
      const s = { copy: x.copy, title: x.title, start: x.session, secs: x.now, full: x.full };
      const page = gameOf(x) ? () => openGame(x) : null, menu = (at) => sessionMenu(el, s, { at, align: 'right', open: page, done: corrected });
      return reach(el, page || (() => menu()), menu);   // a game that left the library has no page
    }, (el) => { const run = () => removedMenu(el, hist.removed, { align: 'right', done: corrected }); return reach(el, run, run); });
    while (fi >= segs.length + games.length && days.more()) { /* back from a game far down */ }
    return [days.el];
  }

  function monthView(d) {
    const m = d.monthly;
    // the picker lives in the top row (see render); here: numbers, days of the month, top games
    if (!m.sessions) return [h('p', { class: 'stt-none big' }, t('stats.noMonth', { m: monthName(m.month) }))];
    const y = +m.month.slice(0, 4);
    return [panel({ label: monthName(m.month), secs: m.secs, line: dot(t('stats.daysPlayed', { n: m.activeDays, w: plural('u.day', m.activeDays) }), t('stats.gamesPlayed', { n: m.games, w: plural('u.game', m.games) })), days: m.days, top: m.top,
      ways: [d.monthTold ? [t('yr.seeMonth'), m.month] : null, (d.years || []).includes(y) ? [t('yr.seeYear', { y }), String(y)] : null].filter(Boolean) })];
  }

  // ---- render
  function render(animate = false) {
    title.textContent = t('stats.title');
    segs = []; games = []; lit = null; days = null; leads = 0;
    tabs.replaceChildren();
    const mk = (label, on, run, cls) => { const b = tabBtn(label, on, run); if (cls) b.classList.add(cls); b.addEventListener('pointerenter', () => { fi = segs.findIndex((s) => s.el === b); paint(); }); segs.push({ el: b, run }); tabs.append(b); return b; };
    mk(t('stats.tabOverview'), page === 'overview', () => switchTo('overview'));
    mk(t('stats.tabHistory'), page === 'history', () => switchTo('history'));
    mk(t('stats.tabMonths'), page === 'months', () => switchTo('months'));
    if (page === 'months' && data && data.monthly) {
      const ms = data.months || [], i = ms.indexOf(data.monthly.month);
      const arrow = (dir, ok) => { const b = mk('', false, () => stepMonth(dir), 'stt-pick'); if (dir < 0) b.classList.add('first'); b.setAttribute('aria-label', t(dir < 0 ? 'stats.prevMonth' : 'stats.nextMonth')); b.append(ico('back')); if (dir > 0) b.classList.add('next'); b.classList.toggle('dim', !ok); return b; };
      arrow(-1, i >= 0 && i < ms.length - 1);
      tabs.append(h('span', { class: 'stt-monthname' }, monthName(data.monthly.month)));
      arrow(1, i > 0);
    }
    body.replaceChildren();
    if (loading && !data) body.append(h('p', { class: 'stt-none big' }, t('store.loading')));
    else if (failed || !data) body.append(h('p', { class: 'stt-none big' }, t('stats.loadFail')), action(t('cat.retry'), () => load()));
    else if (!data.totalSessions && !(page === 'history' && hist && hist.removed.length)) body.append(h('p', { class: 'stt-none big' }, t('stats.empty')), action(t('stats.openGames'), () => { from = null; set({ overlay: null, screen: 'library' }); }));
    else {
      const parts = page === 'months' ? monthView(data) : page === 'history' ? historyView() : [overview(data)];
      body.append(...parts);
    }
    art.classList.toggle('lit', !!body.querySelector('.stt-sum'));
    fi = Math.max(0, Math.min(fi, segs.length + games.length - 1));
    paint();
    if (animate) enter([...body.querySelectorAll('.stt-col, .hist')], 0);
  }

  function paint() {
    const all = [...segs, ...games];
    const cur = all[fi];
    if (lit !== (cur && cur.el)) { if (lit) lit.classList.remove('on'); lit = cur ? cur.el : null; if (lit) lit.classList.add('on'); }
    if (days && fi > all.length - 12) days.more();
    if (cur && cur.el && fi >= segs.length) reveal(cur.el);
    if (fi < segs.length) scroller.scrollTop = 0;
  }

  scroller.addEventListener('scroll', () => { if (days && scroller.scrollTop + scroller.clientHeight * 2 > scroller.scrollHeight) days.more(); }, { passive: true });

  function switchTo(p) {
    if (page === p) return;
    page = p; fi = PAGES.indexOf(p);
    scroller.scrollTop = 0;
    if (p === 'history' && !hist) loadHistory();
    if (p === 'months' && data && month == null) month = data.monthly.month;
    render(true);
  }

  // opened / closed through state.overlay
  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'stats';
    root.hidden = !on;
    if (on) {
      const at = takeOverlayAt();   // back from a game: the same section, month and row
      page = at ? at.page : 'overview'; month = at ? at.month : null; fi = 0; again = at ? at.fi : 0; data = null; hist = null; histFailed = false;
      if (page === 'history') loadHistory();
      const flags = at ? '' : location.hash;   // back from a game the address is an old story
      const m = /[?&]month=(\d{4}-\d{2})/.exec(flags);   // design-time only: #stats&month=2026-11 opens the month view there
      if (m) { page = 'months'; month = m[1]; fi = 2; }
      if (/[#&]histp\b/.test(flags)) { page = 'history'; fi = 1; loadHistory(); }   // design-time only: #stats&histp
      load();
      const yr = /[&#]year=(\d{4}(?:-\d{2})?)/.exec(flags);   // design-time only: #stats&year=2026[&yp=<page>]
      if (yr) openYearOf(yr[1]);
      requestAnimationFrame(() => root.classList.add('shown'));
    } else { root.classList.remove('shown'); if (story) story.close(); }
  });

  const isPick = (i) => segs[i] && segs[i].el.classList.contains('stt-pick');
  return {
    command(cmd) {
      if (story) return story.command(cmd);
      const firstLead = segs.length + games.length - leads;
      const n = segs.length + games.length;
      switch (cmd) {
        case 'left':
          if (page === 'months' && fi >= segs.length) stepMonth(-1);   // month view: ← / → walk the months from anywhere on the page
          else if (page === 'overview' && leads && fi >= segs.length) { fi = firstLead; paint(); }
          else if (fi > 0 && fi < segs.length) { fi--; paint(); if (!isPick(fi)) segs[fi].run(); }
          return true;
        case 'right':
          if (page === 'months' && fi >= segs.length) stepMonth(1);
          else if (page === 'overview' && leads && fi >= firstLead && firstLead > segs.length) { fi = segs.length; paint(); }
          else if (fi < segs.length - 1) { fi++; paint(); if (!isPick(fi)) segs[fi].run(); }
          return true;
        case 'prevTab': if (page === 'months') stepMonth(-1); return true;
        case 'nextTab': if (page === 'months') stepMonth(1); return true;
        case 'up':
          if (fi > segs.length) fi--;
          else if (fi === segs.length) fi = PAGES.indexOf(page);   // from the first game back to the section buttons
          paint(); return true;
        case 'down':
          if (fi < segs.length) { if (games.length) fi = segs.length; }
          else if (fi < n - 1) fi++;
          paint(); return true;
        case 'first': fi = 0; paint(); return true;
        case 'last': fi = n - 1; paint(); return true;
        case 'accept': { const x = [...segs, ...games][fi]; x && x.run(); return true; }
        case 'menu': { const x = [...segs, ...games][fi]; if (x && x.menu) x.menu(); return true; }
        case 'undo': undoLast(); return true;
        case 'back': case 'settings': leave(); return true;
        default: return true;
      }
    },
  };
}
