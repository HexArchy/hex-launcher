// Statistics screen (overlay): today / 7 days / 30 days, a bar per day, most played, the latest sessions, and the year in review.
// Reached from Settings (and from the notifications page). Left / right switch the section, up / down walk the list of games,
// Enter opens a game, B / Esc leaves. Mouse: everything is clickable; the wheel scrolls the page.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { t, plural, locale } from '../i18n.js';
import { fmtDur } from '../util.js';
import { openMenu } from '../parts/menu.js';

let from = null;   // where the screen was opened from: 'settings' | 'notifications' | null
export const openStats = (origin = null) => { from = origin; set({ overlay: 'stats' }); };

const NS = 'http://www.w3.org/2000/svg';
const svg = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };
const dayText = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }); };
const when = (ts) => new Date(ts * 1000).toLocaleString(locale(), { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
const monthShort = (i) => new Date(2024, i, 1).toLocaleDateString(locale(), { month: 'long' }).slice(0, 3);   // one form for all: 3 letters (янв, фев, мар ... / Jan, Feb, Mar ...)
const weekdayName = (i) => new Date(2024, 0, 1 + i).toLocaleDateString(locale(), { weekday: 'long' });   // i: 0 = Monday
const sess = (n) => t('stats.sessions', { n, w: plural('u.session', n) });

export function mountStats(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('stats.title'));
  const tabs = h('div', { class: 'stt-tabs', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = h('div', { class: 'stat-scroll' }, body);
  root.append(back, title, tabs, scroller);

  let data = null, loading = false, failed = false, page = 'overview', year = null;
  let fi = 0;         // 0..n-1: segment row buttons, then the game rows
  let segs = [], games = [];   // focusable elements: [{ el, run }]

  const tabBtn = (label, on, run) => h('button', { class: 'stt-tab' + (on ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(on), onclick: run }, label);

  async function load() {
    loading = true; failed = false; render();
    try { data = await api.getStats(year); } catch (e) { console.error(e); failed = true; }
    loading = false;
    if (year == null && data) year = data.year.year;
    render(true);
  }

  function leave() {
    const back = from; from = null;
    if (back === 'settings') set({ overlay: 'settings', settingsPage: null });
    else if (back === 'notifications') set({ overlay: 'settings', settingsPage: 'notifications' });
    else set({ overlay: null });
  }

  function openGame(row) {
    const g = state.games.find((x) => x.id === row.id) || state.games.find((x) => x.title.toLowerCase() === row.title.toLowerCase());
    if (!g) return;
    set({ overlay: null, pageId: g.id, pageFrom: 'home', screen: 'page' });
  }

  function yearMenu(anchor) {
    const ys = (data && data.years) || [];
    openMenu(anchor, ys.map((y) => ({ label: (y === year ? '✓  ' : '   ') + y, run: () => { year = y; load(); } })), { title: t('stats.otherYear') });
  }

  // ---- pieces
  // the one action of an empty / failed screen: a button the keyboard and the pad reach like a game row
  function action(label, run) {
    const el = h('button', { class: 'cbtn ringable stt-retry', type: 'button', onclick: run }, label);
    el.addEventListener('pointerenter', () => { fi = segs.length; paint(); });
    games.push({ el, run });
    return el;
  }
  const tile = (big, small, label) => h('div', { class: 'stt-tile' }, h('span', { class: 'stt-l' }, label), h('b', { class: 'stt-big' }, big), h('span', { class: 'stt-s' }, small || ' '));

  function dayChart(days) {
    const W = 1000, H = 300, P = 8, n = days.length, max = Math.max(1, ...days.map((d) => d.secs));
    const bw = (W - P * 2) / n;
    const s = svg('svg', { viewBox: `0 0 ${W} ${H}`, class: 'stt-svg', role: 'img', 'aria-label': t('stats.perDay') });
    days.forEach((d, i) => {
      const hh = d.secs ? Math.max(8, (d.secs / max) * (H - 16)) : 4;
      const r = svg('rect', { x: P + i * bw + bw * 0.14, y: H - hh, width: bw * 0.72, height: hh, rx: 6, class: d.secs ? (i === n - 1 ? 'on today' : 'on') : 'off' });
      const tt = svg('title', {}); tt.textContent = dayText(d.date) + ': ' + fmtDur(d.secs);
      r.append(tt);
      s.append(r);
    });
    return h('div', { class: 'stt-chart' }, s, h('div', { class: 'stt-axis' }, h('span', null, dayText(days[0].date)), h('span', null, dayText(days[Math.floor(n / 2)].date)), h('span', null, dayText(days[n - 1].date))));
  }

  function gameRow(g, max, i) {
    const el = h('button', { class: 'stt-game ringable', type: 'button', onclick: () => { fi = segs.length + i; paint(); openGame(g); } },
      h('span', { class: 'stt-gn' }, g.title), h('span', { class: 'stt-gv' }, g.label || fmtDur(g.secs)),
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

  function yearView(d) {
    const y = d.year;
    if (!y.sessions) return [h('p', { class: 'stt-none big' }, t('stats.noYear', { y: y.year }))];
    const maxM = Math.max(1, ...y.byMonth);
    const months = h('div', { class: 'stt-months' }, y.byMonth.map((s, i) => h('div', { class: 'stt-m' }, h('span', { class: 'stt-mv' }, s ? t('fmt.h', { h: Math.max(1, Math.round(s / 3600)) }) : ''),
      h('i', { style: `height:${s ? Math.max(4, (s / maxM) * 100) : 1}%`, class: s ? 'on' : 'off' }), h('span', { class: 'stt-ml' }, monthShort(i)))));
    const facts = [];
    if (y.longestSession) facts.push([t('stats.longest'), fmtDur(y.longestSession.secs) + '  ·  ' + y.longestSession.title + '  ·  ' + when(y.longestSession.start)]);
    if (y.busiestWeekday != null) facts.push([t('stats.busiest'), weekdayName(y.busiestWeekday)]);
    const tiles = h('div', { class: 'stt-tiles four' }, tile(fmtDur(y.secs), sess(y.sessions), t('stats.played')), tile(String(y.activeDays), '', t('stats.activeDays')),
      tile(String(y.longestStreak), plural('u.day', y.longestStreak), t('stats.streak')), tile(String(y.games), '', t('stats.games')));
    const left = h('div', { class: 'stt-col' },
      h('section', { class: 'stt-sec' }, h('h2', null, t('stats.byMonth')), months),
      h('div', { class: 'stt-facts' }, facts.map(([k, v]) => h('p', null, h('span', null, k), h('b', null, v)))));
    const right = h('div', { class: 'stt-col' }, gamesBlock(y.top, t('stats.yearTop')));
    return [tiles, h('div', { class: 'stt-cols' }, left, right)];
  }

  // ---- render
  function render(animate = false) {
    title.textContent = page === 'year' && data ? t('stats.yearTitle', { y: data.year.year }) : t('stats.title');
    segs = []; games = [];
    tabs.replaceChildren();
    const mk = (label, on, run) => { const b = tabBtn(label, on, run); b.addEventListener('pointerenter', () => { fi = segs.findIndex((s) => s.el === b); paint(); }); segs.push({ el: b, run }); tabs.append(b); return b; };
    mk(t('stats.tabOverview'), page === 'overview', () => switchTo('overview'));
    mk(t('stats.tabYear'), page === 'year', () => switchTo('year'));
    if (page === 'year' && data && data.years && (data.years.length > 1 || data.years[0] !== data.year.year)) {
      const yb = mk(String(data.year.year), false, () => yearMenu(yb));
      yb.classList.add('stt-year');
      yb.append(ico('chevron', 'down'));
    }
    body.replaceChildren();
    if (loading && !data) body.append(h('p', { class: 'stt-none big' }, t('det.loading')));
    else if (failed || !data) body.append(h('p', { class: 'stt-none big' }, t('stats.loadFail')), action(t('cat.retry'), () => load()));
    else if (!data.totalSessions) body.append(h('p', { class: 'stt-none big' }, t('stats.empty')), action(t('stats.openGames'), () => { from = null; set({ overlay: null, screen: 'library' }); }));
    else {
      const parts = page === 'year' ? yearView(data) : [h('div', { class: 'stt-cols' }, ...overview(data))];
      body.append(...parts);
    }
    fi = Math.max(0, Math.min(fi, segs.length + games.length - 1));
    paint();
    if (animate) enter([...body.querySelectorAll('.stt-col')], 0);
  }

  function paint() {
    const all = [...segs, ...games];
    all.forEach((x, i) => x.el.classList.toggle('on', i === fi));
    const cur = all[fi];
    if (cur && cur.el.scrollIntoView && fi >= segs.length) cur.el.scrollIntoView({ block: 'nearest' });
    if (fi < segs.length) scroller.scrollTop = 0;
  }

  function switchTo(p) {
    if (page === p) return;
    page = p; fi = segs.length ? Math.min(fi, 1) : 0;
    render(true);
  }


  // opened / closed through state.overlay
  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'stats';
    root.hidden = !on;
    if (on) {
      page = 'overview'; year = null; fi = 0; data = null;
      load();
      requestAnimationFrame(() => root.classList.add('shown'));
    } else root.classList.remove('shown');
  });

  return {
    command(cmd) {
      const n = segs.length + games.length;
      switch (cmd) {
        case 'left': if (fi > 0 && fi < segs.length) { fi--; paint(); if (!segs[fi].el.classList.contains('stt-year')) segs[fi].run(); } return true;
        case 'right': if (fi < segs.length - 1) { fi++; paint(); if (!segs[fi].el.classList.contains('stt-year')) segs[fi].run(); } return true;
        case 'up':
          if (fi > segs.length) fi--;
          else if (fi === segs.length) fi = page === 'year' ? 1 : 0;   // from the first game back to the section buttons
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
