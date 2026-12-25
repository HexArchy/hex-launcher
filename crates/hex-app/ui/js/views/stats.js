// Statistics screen (overlay): the last 30 days, the history by day, and one month at a time. The first and the last look the same: one big number,
// a bar per day, the games played most. "Your year in games" (yearreview.js) opens from here and nowhere else.
// Reached from Settings and the notifications page. LB / RB switch the section, LT / RT the month. The bars are one stop for keys and the pad:
// left / right walk the days, the line above says the day, accept opens the history there and Back returns to the bar.
import { h, ico, enter, softTop } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, screenFromOverlay, takeOverlayAt } from '../state.js';
import { t, plural, lang, locale, cap } from '../i18n.js';
import { isCjk } from '../langs.js';
import { fmtDur } from '../util.js';
import { gameIcon, heroSrc, heroEntry, frameHero, CORS } from '../parts/art.js';
import { reveal } from '../nav.js';
import { beside } from '../sections.js';
import { historyDays, dayOf, dayTitle, titleOf } from './history.js';
import { toast } from '../parts/toast.js';
import { emptyState } from '../parts/empty.js';
import { keeper, same } from '../parts/kept.js';
import { sessionMenu, removedMenu } from '../parts/sessionfix.js';
import { undoLast } from '../undo.js';

let from = null;   // where the screen was opened from: 'settings' | 'notifications' | null
export const openStats = (origin = null) => { from = origin; set({ overlay: 'stats' }); };

const NS = 'http://www.w3.org/2000/svg';
const svg = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };
const dayText = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }); };
const monthName = (ym) => { const [y, m] = ym.split('-').map(Number); if (isCjk(lang())) return new Date(y, m - 1, 1).toLocaleDateString(locale(), { year: 'numeric', month: 'long' }); return cap(new Date(y, m - 1, 1).toLocaleDateString(locale(), { month: 'long' })) + ' ' + y; };   // "Декабрь 2026" / "December 2026"
const longDay = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(locale(), { day: 'numeric', month: 'long', ...(y === new Date().getFullYear() ? {} : { year: 'numeric' }) }); };
const todayIso = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };


export function mountStats(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('stats.title'));
  const tabs = h('div', { class: 'stt-tabs', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = softTop(h('div', { class: 'stat-scroll' }, body));
  const art = h('div', { class: 'stt-art', 'aria-hidden': 'true' });   // the game played most, far in the back
  root.append(art, back, title, tabs, scroller);

  const PAGES = ['overview', 'history', 'months'];
  let hist = null, histFailed = false;
  // the last answers, for the first frame of the next visit; the history only as deep as it opens
  const kept = keeper(), keptMonth = keeper(), keptHist = keeper();
  const thisMonth = () => todayIso().slice(0, 7), keptOf = (m) => (m === thisMonth() ? kept : keptMonth);
  let histOld = false, far = false;   // the history shown is that of the last visit; days further back were asked for
  let data = null, loading = false, failed = false, page = 'overview', month = null;   // month: 'YYYY-MM' of the month view (null = the current one)
  let again = 0;      // fi to go back to once the numbers are there, or the button that asks for them again
  const resume = () => { if (again && data && page !== 'history') { fi = again; again = 0; } };
  let fi = 0;         // 0..n-1: segment row buttons, then the game rows
  let segs = [], games = [];   // focusable elements: [{ el, run }]; games: the days, the ways to the year, the rows
  let story = null;   // the open "year in games"
  let lit = null, days = null;   // the element with the focus; the history list, which grows on the way down
  let chart = null;   // the days on the page: { days, cells, bars, box, line, idle, run }; its entry in `games` is marked `chart`
  let day = null;     // the date the chart stands on; 'first' / 'last' while the next month is on its way
  let jump = null;    // the bar the history was opened from: { page, month, day }
  let at = null;      // the row of the history to stand on once it is there: { date, n }
  let start = null;   // date of the first day built; null = the latest
  let stepped = false;   // a month was chosen by hand
  let moved = false;     // the keys have been used: an empty page no longer takes the focus to its button

  const tabBtn = (label, on, run) => h('button', { class: 'stt-tab' + (on ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(on), onclick: run }, label);

  let seq = 0;
  async function load() {
    const my = ++seq, asked = kept.mark(), had = data;
    loading = true; failed = false; resume(); render();
    let d = null, bad = false;
    try { d = await api.getStats(month); } catch (e) { console.error(e); bad = true; }
    if (my !== seq) return;   // a newer month was requested meanwhile
    if (!bad) { data = d; if (d) keptOf(d.monthly.month).put(asked, d); } failed = bad;
    loading = false;
    if (month == null && data) month = data.monthly.month;
    resume();
    // what stood already stays; another month comes in with its entrance
    const stood = had && data && had.monthly.month === data.monthly.month;
    if (bad || !stood || !same(had, data)) render(!stood, stood);
  }

  /** A session was corrected: the same place, with the new numbers. */
  const corrected = () => { if (state.overlay === 'stats') { load(); loadHistory(); } };

  let hseq = 0;
  /** `to`: a day that has to be there; without it as deep as it was. */
  async function loadHistory(to = null) {
    const my = ++hseq, asked = keptHist.mark(), had = histOld && hist, deep = to || (!histOld && hist && hist.days.length ? hist.days[hist.days.length - 1].date : null);
    if (to) far = true;
    histFailed = false;
    let d = null, bad = false;
    try { d = await api.playHistory(deep); } catch (e) { console.error(e); bad = true; }
    if (my !== hseq || state.overlay !== 'stats') return;
    histFailed = bad;
    hist = d; histOld = false;
    if (d && !far) keptHist.put(asked, d); else keptHist.clear();
    if (page === 'history' && !(had && d && same(had, d))) render(!had, !!had);
  }
  /** The history at a day. Back returns to where it was asked for. */
  function openDay(date) {
    jump = { page, month, day: date };
    page = 'history'; fi = PAGES.indexOf(page); at = { date, n: 0 };
    scroller.scrollTop = 0;
    if (hist && (!hist.more || hist.days[hist.days.length - 1].date <= date)) render(true);
    else { hist = null; render(); loadHistory(date); }
  }
  function backToDay() {
    ({ page, month, day } = jump);
    jump = null; at = start = null; again = 0;
    render(true);
    if (chart) { fi = segs.length; paint(); } else { fi = PAGES.indexOf(page); paint(); }
  }
  /** Days older than the ones the history has; the focus goes to the first of them. */
  async function earlier() {
    const old = hist, n = old.days.length, my = ++hseq;
    far = true;
    let d = null;
    try { d = await api.playHistory(old.days[n - 1].date); } catch (e) { console.error(e); }
    if (my !== hseq || state.overlay !== 'stats' || page !== 'history') return;
    if (!d) { toast(t('stats.loadFail')); return; }
    hist = d; histOld = false;
    if (d.days[n]) at = { date: d.days[n].date, n: 0 };
    render();
  }

  // older = -1 (←), newer = +1 (→); only months that have games (and the current one) are visited
  function stepMonth(d) {
    const ms = (!loading && data && data.months) || [];
    const i = ms.indexOf(month);
    const j = i - d;   // the list is newest first
    if (i < 0 || j < 0 || j >= ms.length) return false;
    month = ms[j]; stepped = true;
    load();
    return true;
  }

  function leave() {
    if (page === 'history' && jump) { backToDay(); return; }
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
    if (!g) { toast(t('hist.gone')); return; }
    pageFromOverlay(g.id, here());
  }
  const here = () => { const cur = games[fi - segs.length]; return { page, month, fi, day, jump, row: cur && cur.row }; };

  // ---- pieces
  const stand = (el) => { fi = segs.length + games.findIndex((x) => x.el === el); paint(); };
  // the one action of an empty / failed screen: a button the keyboard and the pad reach like a game row
  const waiting = () => emptyState({ title: t('store.loading'), wait: true }).el;
  /** Instead of numbers: what to do, and the button for it, which has the focus. */
  function nothing(title, hint = '', label = '', run = null) {
    const e = emptyState({ title, hint, acts: label ? [{ label, run }] : [] });
    for (const el of e.btns) { el.addEventListener('pointerenter', () => stand(el)); games.push({ el, run, only: true }); }
    return e.el;
  }
  /** "36" large, "ч" small. */
  const bigTime = (secs) => { const n = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
    return h('p', { class: 'stt-huge' }, n ? [h('b', null, n.toLocaleString(locale())), h('small', null, t('fmt.h', { h: '' }).trim())] : null, n < 10 && (m || !n) ? [h('b', null, String(m)), h('small', null, t('stats.min'))] : null); };

  const dayLine = (d) => t(d.secs ? 'stats.dayPlayed' : 'stats.dayNone', { d: dayTitle(d.date), t: fmtDur(d.secs) });
  function dayChart(days, label, line) {
    const W = 1000, H = 300, P = 8, n = days.length, max = Math.max(3600, ...days.map((d) => d.secs)), today = todayIso();
    const bw = (W - P * 2) / n, mid = Math.floor(n / 2);
    const s = svg('svg', { viewBox: `0 0 ${W} ${H}`, preserveAspectRatio: 'none', class: 'stt-svg', 'aria-hidden': 'true' });
    const bars = days.map((d, i) => {
      const hh = d.secs ? Math.max(8, (d.secs / max) * (H - 16)) : 4;
      const r = svg('rect', { x: P + i * bw + bw * 0.14, y: H - hh, width: bw * 0.72, height: hh, rx: 6, class: d.secs ? (d.date === today ? 'on today' : 'on') : 'off' });
      const tt = svg('title', {}); tt.textContent = dayText(d.date) + ': ' + fmtDur(d.secs);
      r.append(tt);
      s.append(r);
      return r;
    });
    const past = days.filter((d) => d.date <= today);   // the rest of this month has not happened yet
    const run = () => { const d = past.find((x) => x.date === day); if (d && d.secs) openDay(d.date); };
    const cells = days.map((d) => h('div', { class: 'stt-day' + (d.secs ? '' : ' none'), role: 'button', tabindex: '-1', 'aria-label': dayLine(d), 'aria-disabled': d.secs ? null : 'true', 'aria-hidden': d.date > today ? 'true' : null, onclick: () => { day = d.date; fi = segs.length; paint(); run(); } }));   // only a screen reader can press it: the mouse goes through
    const box = h('div', { class: 'stt-chart' }, s, h('div', { class: 'stt-days', role: 'group', 'aria-label': label }, cells),
      h('div', { class: 'stt-axis' }, h('span', null, dayText(days[0].date)), h('span', { style: `left:${((P + (mid + 0.5) * bw) / W * 100).toFixed(2)}%` }, dayText(days[mid].date)), h('span', null, dayText(days[n - 1].date))));
    chart = { days: past, cells, bars, box, line, idle: line.textContent, run };
    if (day === 'first') day = past[0].date;
    if (day === 'last') day = past[past.length - 1].date;
    if (!past.some((d) => d.date === day)) day = ([...past].reverse().find((d) => d.secs) || past[past.length - 1]).date;
    games.push({ key: 'days', el: cells[0], run, chart });
    return box;
  }
  let stepAt = 0;
  /** One day further on the chart; over the edge of a month to the next one. False: there is none. */
  function stepDay(d) {
    const i = chart.days.findIndex((x) => x.date === day) + d;
    stepAt = performance.now();
    if (chart.days[i]) { day = chart.days[i].date; paint(); return true; }
    if (page === 'months' && loading) return true;   // the next month is on its way
    if (page !== 'months' || !stepMonth(d)) return false;
    day = d > 0 ? 'first' : 'last';
    return true;
  }

  function gameRow(g) {
    const el = h('button', { class: 'stt-game ringable', type: 'button', onclick: () => { stand(el); openGame(g); } },
      gameIcon(gameOf(g), g.id), h('span', { class: 'stt-gn' }, titleOf(g)), h('span', { class: 'stt-gv' }, g.label || fmtDur(g.secs)));
    el.addEventListener('pointerenter', () => stand(el));
    games.push({ key: 'g ' + (g.id || g.title), el, run: () => openGame(g), top: true });
    return el;
  }

  /** A quiet way to the year (or month) told page by page. */
  function lead(label, period) {
    const el = h('button', { class: 'stt-lead ringable', type: 'button', onclick: () => { stand(el); openYearOf(period); } }, h('span', null, label), ico('chevron'));
    el.addEventListener('pointerenter', () => stand(el));
    games.push({ key: 'y ' + period, el, run: () => openYearOf(period), way: true });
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

  /** One stretch of time: { label | name (it already stands above), secs, line, days, top, ways: [[label, period]] }. */
  function panel(p) {
    const list = withLabels(p.top.slice(0, 6)), line = h('p', { class: 'stt-line' }, p.line);
    const left = h('div', { class: 'stt-col stt-sum' }, p.label ? h('p', { class: 'stt-l' }, p.label) : null, bigTime(p.secs), line,
      dayChart(p.days, p.label || p.name, line), p.ways.length ? h('div', { class: 'stt-ways' }, p.ways.map((w) => lead(...w))) : null);
    const right = h('div', { class: 'stt-col' }, h('section', { class: 'stt-sec' }, h('h2', null, t('stats.often')),
      list.length ? h('div', { class: 'stt-games' }, list.map(gameRow)) : h('p', { class: 'stt-none' }, t('stats.none'))));
    const g = list[0] && gameOf(list[0]), src = g ? heroSrc(g) : null;
    if (art.dataset.src !== (src || '')) { art.dataset.src = src || ''; const img = src ? h('img', { alt: '', decoding: 'async', draggable: 'false' }) : null; if (img) { if (CORS) img.crossOrigin = 'anonymous'; img.onload = () => { frameHero(img, src, heroEntry(g, src)); img.classList.add('in'); }; img.src = src; } art.replaceChildren(...(img ? [img] : [])); }
    return h('div', { class: 'stt-cols' }, left, right);
  }

  const dot = (...parts) => cap(parts.filter(Boolean).join('  ·  '));
  const yearWay = (y) => [t('yr.title', { y }), String(y)];
  /** The year the overview tells: this one, in December. The rest of the year nothing. */
  const toldYear = (d) => { const now = new Date(), y = now.getFullYear(); return now.getMonth() === 11 && (d.years || []).includes(y) ? y : null; };
  function overview(d) {
    const y = toldYear(d), ways = y ? [yearWay(y)] : [];
    if (!d.month.secs) return idle(d.recent[0], ways);
    return panel({ label: t('stats.last30'), secs: d.month.secs, line: dot(t('stats.lineToday', { a: fmtDur(d.today.secs) }), t('stats.lineWeek', { b: fmtDur(d.week.secs) })), days: d.days, top: d.top, ways });
  }

  /** Back after a long break: when it was, instead of a chart of zeros. */
  function idle(last, ways) {
    return h('div', { class: 'stt-idle' }, nothing(t('stats.idle'), last && last.title ? t('stats.idleLast', { g: last.title, d: longDay(dayOf(last)) }) : '', t('stats.toHistory'), () => switchTo('history')), ways.length ? h('div', { class: 'stt-ways' }, ways.map((w) => lead(...w))) : null);
  }

  let sink = null;   // rows that come in above the others
  function reach(el, run, menu, row, key) {
    const here = () => stand(el);
    el.addEventListener('click', (e) => { here(); if (e.target.closest('.hist-more')) menu(); else run(); });
    el.addEventListener('contextmenu', (e) => { e.preventDefault(); here(); menu(e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : undefined); });
    el.addEventListener('pointerenter', here);
    (sink || games).push({ key, el, run, menu, row });
    return el;
  }

  function historyView() {
    if (histFailed) return [nothing(t('stats.loadFail'), '', t('cat.retry'), () => { histFailed = false; render(); loadHistory(at && at.date); })];
    if (!hist) return [waiting()];
    if (at) start = at.date;
    const from = start ? hist.days.findIndex((d) => d.date <= start) : 0;
    days = historyDays(hist, gameOf, (el, x, date, n) => {
      const s = { copy: x.copy, title: x.title, start: x.session, secs: x.now, full: x.full };
      const page = gameOf(x) ? () => openGame(x) : null, menu = (pos) => sessionMenu(el, s, { at: pos, align: 'right', open: page, done: corrected });
      return reach(el, page || (() => menu()), menu, { date, n }, `s ${x.session} ${x.copy} ${date}`);   // a game that left the library has no page
    }, { earlier: (el) => reach(el, earlier, earlier), removed: (el) => { const run = () => removedMenu(el, hist.removed, { align: 'right', done: corrected }); return reach(el, run, run); } }, from < 0 ? hist.days.length - 1 : from);
    if (at) fi = segs.length + Math.max(0, Math.min(at.n, games.filter((x) => x.row && x.row.date === games[0].row.date).length - 1));
    while (fi >= segs.length + games.length && days.more()) { /* a correction far down */ }
    return [days.el];
  }
  /** The days above the first one built; what is on the screen stays where it is. */
  function newer() {
    const mark = days && days.el.firstElementChild, y = mark && mark.getBoundingClientRect().top;
    sink = [];
    const any = !!days && days.newer(), got = sink;
    sink = null;
    if (!any) return false;
    if (fi >= segs.length) fi += got.length;
    games.unshift(...got);
    start = got[0].row.date;
    scroller.scrollTop += mark.getBoundingClientRect().top - y;
    return true;
  }

  function monthView(d) {
    const m = d.monthly;
    // the picker lives in the top row (see render); here: numbers, days of the month, top games
    if (!m.sessions) return [nothing(t('stats.noMonth', { m: monthName(m.month) }))];
    const y = +m.month.slice(0, 4), name = monthName(m.month);
    return [panel({ name, secs: m.secs, line: dot(t('stats.daysPlayed', { n: m.activeDays, w: plural('u.day', m.activeDays) }), t('stats.gamesPlayed', { n: m.games, w: plural('u.game', m.games) })), days: m.days, top: m.top,
      ways: [d.monthTold ? [t('yr.titleM', { m: name }), m.month] : null, (d.years || []).includes(y) && y !== toldYear(d) ? yearWay(y) : null].filter(Boolean) })];
  }

  // ---- render
  /** `hold`: the numbers changed under the reader, who stays on the same row. */
  function render(animate = false, hold = false) {
    const on = hold && games[fi - segs.length];
    title.textContent = t('stats.title');
    segs = []; games = []; lit = null; days = null; chart = null;
    tabs.replaceChildren();
    const mk = (label, on, run, cls) => { const b = tabBtn(label, on, run); if (cls) b.classList.add(cls); b.addEventListener('pointerenter', () => { fi = segs.findIndex((s) => s.el === b); paint(); }); segs.push({ el: b, run }); tabs.append(b); return b; };
    mk(t('stats.tabOverview'), page === 'overview', () => switchTo('overview'));
    mk(t('stats.tabHistory'), page === 'history', () => switchTo('history'));
    mk(t('stats.tabMonths'), page === 'months', () => switchTo('months'));
    if (page === 'months' && data && data.monthly) {
      const ms = data.months || [], i = ms.indexOf(data.monthly.month);
      const arrow = (dir, ok) => { const b = mk('', false, () => stepMonth(dir), 'stt-pick'); if (dir < 0) b.classList.add('first'); b.setAttribute('aria-label', t(dir < 0 ? 'stats.prevMonth' : 'stats.nextMonth')); b.append(ico('back')); if (dir > 0) b.classList.add('next'); b.classList.toggle('dim', !ok); if (!ok) b.setAttribute('aria-disabled', 'true'); return b; };
      arrow(-1, i >= 0 && i < ms.length - 1);
      tabs.append(h('span', { class: 'stt-monthname' }, monthName(data.monthly.month)));
      arrow(1, i > 0);
    }
    body.replaceChildren();
    if (loading && !data) body.append(waiting());
    else if (failed || !data) body.append(nothing(t('stats.loadFail'), '', t('cat.retry'), () => load()));
    else if (!data.totalSessions && !(page === 'history' && hist && hist.removed.length)) body.append(nothing(t('stats.empty'), t('stats.emptyHint'), t('fs.library'), () => screenFromOverlay({ screen: 'library' }, null)));
    else {
      const parts = page === 'months' ? monthView(data) : page === 'history' ? historyView() : [overview(data)];
      body.append(...parts);
    }
    art.classList.toggle('lit', !!body.querySelector('.stt-sum'));
    const row = on && on.key ? games.findIndex((x) => x.key === on.key) : -1;
    if (row >= 0) fi = segs.length + row;
    if (into && games.length) { fi = segs.length; into = false; }
    if (games[0] && games[0].only && (!moved || again >= segs.length)) fi = segs.length;
    else if (!games.length && fi >= segs.length) fi = PAGES.indexOf(page);
    fi = Math.max(0, Math.min(fi, segs.length + games.length - 1));
    const landed = days && at;   // not before the days are really there
    if (landed) at = null;
    paint();
    if (landed && games.length) { const top = days.el.firstElementChild; toTop(top); newer(); paint(); settle(() => toTop(top)); }
    else if (days && fi >= segs.length) settle(() => reveal(lit));
    if (animate) enter([...body.querySelectorAll('.stt-col, .hist')], 0);
  }

  const toTop = (el) => { scroller.scrollTop += el.getBoundingClientRect().top - scroller.getBoundingClientRect().top - parseFloat(getComputedStyle(scroller).scrollPaddingTop); };   // clear of the soft edge
  /** Days get their real height only when they come into view: after a long jump the place is taken once more. */
  function settle(place) {
    const stood = lit;
    let n = 3;
    const again = () => { if (lit !== stood) return; place(); if (--n) requestAnimationFrame(again); };
    requestAnimationFrame(again);
  }

  function paint() {
    const all = [...segs, ...games];
    const cur = all[fi];
    if (chart) {
      const i = cur && cur.chart ? chart.days.findIndex((d) => d.date === day) : -1;
      if (i >= 0) cur.el = chart.cells[i];
      chart.box.classList.toggle('picking', i >= 0);
      chart.bars.forEach((b, k) => b.classList.toggle('here', k === i));
      const text = i >= 0 ? dayLine(chart.days[i]) : chart.idle;
      if (chart.line.textContent !== text) chart.line.textContent = text;
    }
    if (lit !== (cur && cur.el)) { if (lit) lit.classList.remove('on'); lit = cur ? cur.el : null; if (lit) lit.classList.add('on'); }
    if (days && fi > all.length - 12) days.more();
    if (cur && cur.el && fi >= segs.length) reveal(cur.chart ? chart.box : cur.el);
    if (fi < segs.length) scroller.scrollTop = 0;
  }

  scroller.addEventListener('scroll', () => { if (days && scroller.scrollTop + scroller.clientHeight * 2 > scroller.scrollHeight) days.more(); if (days && scroller.scrollTop < scroller.clientHeight) newer(); }, { passive: true });

  let into = false;   // LB / RB: the focus goes to the first row, which may still be loading
  function switchTo(p) {
    if (page === p) return;
    page = p; fi = PAGES.indexOf(p); again = 0; jump = at = start = null;
    scroller.scrollTop = 0;
    if (p === 'history' && (!hist || histOld)) loadHistory();
    if (p === 'months' && data && month == null) month = data.monthly.month;
    // a month that has only begun, or a long break: the last month with games, not an empty page
    if (p === 'months' && !stepped && data && !data.monthly.sessions && data.months[1]) { month = data.months[1]; stepped = true; load(); return; }
    render(true);
  }

  // opened / closed through state.overlay
  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'stats';
    root.hidden = !on;
    if (on) {
      const was = takeOverlayAt();   // back from a game: the same section, month and row
      page = was ? was.page : 'overview'; month = was ? was.month : null; fi = 0; again = was ? was.fi : 0; data = keptOf(month || thisMonth()).take(); hist = keptHist.take(); histOld = !!hist; far = false; histFailed = false; moved = !!was;
      day = was ? was.day : null; jump = was ? was.jump : null; at = was && page === 'history' ? was.row || null : null; start = null; stepped = !!was;
      if (page === 'history') {
        fi = 1;
        const there = !at || !!hist && hist.days.some((d) => d.date === at.date);   // the row is on a day that is kept
        if (!there) { hist = null; histOld = false; }
        loadHistory(there ? null : at.date);
      }
      if (data && data.monthly.month !== (month || thisMonth())) data = null;   // another month was looked at last
      const flags = was ? '' : location.hash;   // back from a game the address is an old story
      const m = /[?&]month=(\d{4}-\d{2})/.exec(flags);   // design-time only: #stats&month=2026-11 opens the month view there
      if (m) { page = 'months'; month = m[1]; fi = 2; }
      if (/[#&]histp\b/.test(flags)) { page = 'history'; fi = 1; loadHistory(); }   // design-time only: #stats&histp
      load();
      const yr = /[&#]year=(\d{4}(?:-\d{2})?)/.exec(flags);   // design-time only: #stats&year=2026[&yp=<page>]
      if (yr) openYearOf(yr[1]);
      requestAnimationFrame(() => root.classList.add('shown'));
    } else { root.classList.remove('shown'); if (story) story.close(); }
  });

  /** One row down (1) or up (-1). */
  function down(d) {
    if (d > 0) { if (fi < segs.length) { if (games.length) fi = segs.length; } else if (fi < segs.length + games.length - 1) fi++; }
    else if (games[fi - segs.length] && games[fi - segs.length].top && !(games[fi - segs.length - 1] || {}).top) fi = PAGES.indexOf(page);   // the first game stands under them too
    else if (fi > segs.length || fi === segs.length && newer()) fi--;
    else if (fi === segs.length) fi = PAGES.indexOf(page);   // from the first row back to the section buttons
    paint();
  }

  const isPick = (i) => segs[i] && segs[i].el.classList.contains('stt-pick');
  return {
    here: () => !story && here(),
    command(cmd) {
      if (story) return story.command(cmd);
      into = false;
      if (['up', 'down', 'left', 'right'].includes(cmd)) { moved = true; again = 0; }
      const here = games[fi - segs.length];
      const dim = (i) => segs[i] && segs[i].el.classList.contains('dim');
      switch (cmd) {
        case 'left':
          if (here && here.chart) stepDay(-1);
          else if (here && here.way) { if (games[fi - segs.length - 1].way) { fi--; paint(); } }
          else if (here && here.top) { fi = segs.length; paint(); }   // from the games to what stands left of them
          else if (fi > 0 && fi < segs.length) { do fi--; while (dim(fi)); paint(); if (!isPick(fi)) segs[fi].run(); }
          return true;
        case 'right': {
          const held = performance.now() - stepAt < 300;   // a held arrow stops at the last day
          const first = games.findIndex((x) => x.top);
          if (here && here.way && (games[fi - segs.length + 1] || {}).way) { fi++; paint(); }   // the link beside it
          else if (here && here.chart ? !stepDay(1) && !held : here && !here.top) { if (first >= 0) { fi = segs.length + first; paint(); } }
          else if (fi < segs.length - 1) { let i = fi + 1; while (dim(i)) i++; if (segs[i]) { fi = i; paint(); if (!isPick(fi)) segs[fi].run(); } }
          return true;
        }
        case 'prevTab': case 'nextTab': { const p = beside(PAGES, page, cmd === 'nextTab' ? 1 : -1); if (p) { into = true; switchTo(p); } return true; }
        case 'pageLeft': case 'pageRight': {
          const d = cmd === 'pageRight' ? 1 : -1;
          if (page === 'months') stepMonth(d);
          else if (here && !here.chart) { for (let i = 0; i < 5; i++) down(d); }
          return true;
        }
        case 'up': down(-1); return true;
        case 'down': down(1); return true;
        case 'first': fi = 0; if (start) { start = null; render(); } else paint(); return true;
        case 'last': while (days && days.more()); fi = segs.length + games.length - 1; paint(); if (days) settle(() => { scroller.scrollTop = scroller.scrollHeight; }); return true;
        case 'accept': { const x = [...segs, ...games][fi]; if (segs[fi] && segs[fi].el.classList.contains('active')) down(1); else if (x) x.run(); return true; }   // the open section: into it
        case 'menu': { const x = [...segs, ...games][fi]; if (x && x.menu) x.menu(); return true; }
        case 'undo': undoLast(); return true;
        case 'back': leave(); return true;
        default: return true;
      }
    },
  };
}
