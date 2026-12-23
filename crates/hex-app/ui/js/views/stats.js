// Statistics screen (overlay): today / 7 days / 30 days, a bar per day, most played, latest sessions, the history by day, and a month view.
// Reached from Settings and the notifications page. Left / right (or LB / RB) switch section and month.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, pageFromOverlay, takeOverlayAt } from '../state.js';
import { t, plural, locale } from '../i18n.js';
import { fmtDur } from '../util.js';
import { gameIcon } from '../parts/art.js';
import { reveal } from '../nav.js';
import { historyDays } from './history.js';

let from = null;   // where the screen was opened from: 'settings' | 'notifications' | null
export const openStats = (origin = null) => { from = origin; set({ overlay: 'stats' }); };

const NS = 'http://www.w3.org/2000/svg';
const svg = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };
const dayText = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }); };
const when = (ts) => new Date(ts * 1000).toLocaleString(locale(), { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);
const monthName = (ym) => { const [y, m] = ym.split('-').map(Number); return cap(new Date(y, m - 1, 1).toLocaleDateString(locale(), { month: 'long' })) + ' ' + y; };   // "Декабрь 2026" / "December 2026"
const todayIso = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
const sess = (n) => t('stats.sessions', { n, w: plural('u.session', n) });

export function mountStats(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('stats.title'));
  const tabs = h('div', { class: 'stt-tabs', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = h('div', { class: 'stat-scroll' }, body);
  root.append(back, title, tabs, scroller);

  const PAGES = ['overview', 'history', 'months'];
  let hist = null, histFailed = false;
  let data = null, loading = false, failed = false, page = 'overview', month = null;   // month: 'YYYY-MM' of the month view (null = the current one)
  let again = 0;      // fi to go back to once the numbers are there
  const resume = () => { if (again && data && (page !== 'history' || hist)) { fi = again; again = 0; } };
  let fi = 0;         // 0..n-1: segment row buttons, then the game rows
  let segs = [], games = [];   // focusable elements: [{ el, run }]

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

  const gameOf = (row) => state.games.find((x) => x.id === row.id) || state.games.find((x) => x.title.toLowerCase() === row.title.toLowerCase());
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
  const tile = (big, small, label) => h('div', { class: 'stt-tile' }, h('span', { class: 'stt-l' }, label), h('b', { class: 'stt-big' }, big), small ? h('span', { class: 'stt-s' }, small) : null);

  function dayChart(days) {
    const W = 1000, H = 300, P = 8, n = days.length, max = Math.max(1, ...days.map((d) => d.secs));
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

  function gameRow(g, max, i) {
    const el = h('button', { class: 'stt-game ringable', type: 'button', onclick: () => { fi = segs.length + i; paint(); openGame(g); } },
      h('span', { class: 'stt-gn' }, gameIcon(gameOf(g)), g.title), h('span', { class: 'stt-gv' }, g.label || fmtDur(g.secs)),
      h('span', { class: 'stt-bar' }, h('i', { style: `width:${Math.max(3, (g.secs / max) * 100)}%` })));
    el.addEventListener('pointerenter', () => { fi = segs.length + i; paint(); });
    games.push({ el, run: () => openGame(g) });
    return el;
  }

  // two rows that both round to "10 ч" but have different bars: show the minutes too
  function withLabels(list) {
    const same = (s) => list.filter((g) => fmtDur(g.secs) === fmtDur(s)).length > 1;
    return list.map((g) => {
      const hh = Math.floor(g.secs / 3600), m = Math.floor((g.secs % 3600) / 60);
      return { ...g, label: same(g.secs) && hh >= 1 && m ? t('fmt.hm', { h: hh, m }) : null };
    });
  }

  function gamesBlock(raw, heading) {
    const list = withLabels(raw);
    const max = Math.max(1, ...list.map((g) => g.secs));
    return h('section', { class: 'stt-sec' }, h('h2', null, heading), list.length ? h('div', { class: 'stt-games' }, list.map((g, i) => gameRow(g, max, games.length + i))) : h('p', { class: 'stt-none' }, t('stats.none')));
  }

  function overview(d) {
    const left = h('div', { class: 'stt-col' },
      h('div', { class: 'stt-tiles' }, tile(fmtDur(d.today.secs), sess(d.today.sessions), t('stats.today')), tile(fmtDur(d.week.secs), sess(d.week.sessions), t('stats.week')), tile(fmtDur(d.month.secs), sess(d.month.sessions), t('stats.month'))),
      h('section', { class: 'stt-sec' }, h('h2', null, t('stats.perDay')), dayChart(d.days)));
    const recent = h('section', { class: 'stt-sec' }, h('h2', null, t('stats.recent')),
      h('div', { class: 'stt-recent' }, d.recent.slice(0, 4).map((r) => h('div', { class: 'stt-r' }, h('span', { class: 'stt-rn' }, r.title), h('span', { class: 'stt-rt' }, when(r.start)), h('b', null, fmtDur(r.secs))))));
    const right = h('div', { class: 'stt-col' }, gamesBlock(d.top.slice(0, 6), t('stats.top')), recent);
    return [left, right];
  }

  function historyView() {
    if (histFailed) return [h('p', { class: 'stt-none big' }, t('stats.loadFail')), action(t('cat.retry'), () => { histFailed = false; render(); loadHistory(); })];
    if (!hist) return [h('p', { class: 'stt-none big' }, t('store.loading'))];
    return [historyDays(hist, (el, x) => {
      const i = games.length, run = () => openGame(x);
      el.addEventListener('click', () => { fi = segs.length + i; paint(); run(); });
      el.addEventListener('pointerenter', () => { fi = segs.length + i; paint(); });
      games.push({ el, run });
      return el;
    })];
  }

  function monthView(d) {
    const m = d.monthly;
    // the picker lives in the top row (see render); here: numbers, days of the month, top games
    if (!m.sessions) return [h('p', { class: 'stt-none big' }, t('stats.noMonth', { m: monthName(m.month) }))];
    const tiles = h('div', { class: 'stt-tiles four' }, tile(fmtDur(m.secs), '', t('stats.played')), tile(String(m.sessions), '', t('stats.sessionsL')),
      tile(String(m.activeDays), '', t('stats.activeDays')), tile(String(m.games), '', t('stats.games')));
    const left = h('div', { class: 'stt-col' }, h('section', { class: 'stt-sec' }, h('h2', null, t('stats.perDayMonth')), dayChart(m.days)));
    const right = h('div', { class: 'stt-col' }, gamesBlock(m.top.slice(0, 6), t('stats.monthTop')));
    return [tiles, h('div', { class: 'stt-cols' }, left, right)];
  }

  // ---- render
  function render(animate = false) {
    title.textContent = t('stats.title');
    segs = []; games = [];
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
    else if (!data.totalSessions) body.append(h('p', { class: 'stt-none big' }, t('stats.empty')), action(t('stats.openGames'), () => { from = null; set({ overlay: null, screen: 'library' }); }));
    else {
      const parts = page === 'months' ? monthView(data) : page === 'history' ? historyView() : [h('div', { class: 'stt-cols' }, ...overview(data))];
      body.append(...parts);
    }
    fi = Math.max(0, Math.min(fi, segs.length + games.length - 1));
    paint();
    if (animate) enter([...body.querySelectorAll('.stt-col, .hist')], 0);
  }

  function paint() {
    const all = [...segs, ...games];
    all.forEach((x, i) => x.el.classList.toggle('on', i === fi));
    const cur = all[fi];
    if (cur && cur.el && fi >= segs.length) reveal(cur.el);
    if (fi < segs.length) scroller.scrollTop = 0;
  }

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
      const m = /[?&]month=(\d{4}-\d{2})/.exec(location.hash);   // design-time only: #stats&month=2026-11 opens the month view there
      if (m) { page = 'months'; month = m[1]; }
      if (/[#&]histp\b/.test(location.hash)) { page = 'history'; fi = 1; loadHistory(); }   // design-time only: #stats&histp
      load();
      requestAnimationFrame(() => root.classList.add('shown'));
    } else root.classList.remove('shown');
  });

  const isPick = (i) => segs[i] && segs[i].el.classList.contains('stt-pick');
  return {
    command(cmd) {
      const n = segs.length + games.length;
      switch (cmd) {
        case 'left':
          if (page === 'months' && fi >= segs.length) stepMonth(-1);   // month view: ← / → walk the months from anywhere on the page
          else if (fi > 0 && fi < segs.length) { fi--; paint(); if (!isPick(fi)) segs[fi].run(); }
          return true;
        case 'right':
          if (page === 'months' && fi >= segs.length) stepMonth(1);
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
        case 'back': case 'settings': leave(); return true;
        default: return true;
      }
    },
  };
}
