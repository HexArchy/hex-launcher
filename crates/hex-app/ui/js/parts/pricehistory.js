// The prices Hex has seen for one game: a step line in white and grey for the second screen of a store page.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { moneyText, dateText, dateYearText } from './priceline.js';

const NS = 'http://www.w3.org/2000/svg';
const svgEl = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };

/** The content of the block for a StorePage, or null when Hex has never seen a price. */
export function priceHistory(page) {
  const pts = (page && page.history) || [], cur = page && page.historyCurrency;
  if (!pts.length || !cur) return null;
  const m = (minor) => moneyText({ minor, currency: cur });
  const first = pts[0], last = pts[pts.length - 1];
  // one price is not a history: say so instead of drawing a flat line
  if (pts.length < 2) return [h('b', { class: 'phx-one' }, m(last.minor)), h('span', { class: 'phx-note' }, t('store.histOne', { date: dateText(first.at) }))];
  const W = 1600, H = 260, P = 14;
  const end = Math.max(last.at, page.historySeenAt || 0);
  const goal = page.target && page.target.currency === cur ? page.target.minor : null;
  const all = pts.map((p) => p.minor);
  const min = Math.min(...all), max = Math.max(...all);
  const lo = goal == null ? min : Math.min(min, goal), hi = goal == null ? max : Math.max(max, goal);
  const X = (at) => P + ((at - first.at) / Math.max(1, end - first.at)) * (W - 2 * P);
  const Y = (v) => H - P - ((v - lo) / Math.max(1, hi - lo)) * (H - 2 * P);
  // a price holds until the next change
  let d = `M${X(first.at).toFixed(1)} ${Y(first.minor).toFixed(1)}`;
  for (const p of pts.slice(1)) d += ` H${X(p.at).toFixed(1)} V${Y(p.minor).toFixed(1)}`;
  d += ` H${X(end).toFixed(1)}`;
  const svg = svgEl('svg', { viewBox: `0 0 ${W} ${H}`, class: 'schart', role: 'img', 'aria-label': `${t('store.history')}: ${t('store.histLow', { price: m(min) })}, ${t('store.histHigh', { price: m(max) })}` });
  if (goal != null) svg.append(svgEl('line', { x1: P, x2: W - P, y1: Y(goal), y2: Y(goal), class: 'tg' }));
  svg.append(svgEl('path', { d, class: 'ln' }), svgEl('circle', { cx: X(end), cy: Y(last.minor), r: 8, class: 'dot' }));
  return [svg, h('span', { class: 'schart-l' },
    h('span', null, t('store.histLow', { price: m(min) })), h('span', null, t('store.histHigh', { price: m(max) })),
    goal != null ? h('span', null, t('store.histGoal', { price: m(goal) })) : null,
    h('span', null, t('store.histSpan', { from: end - first.at > 300 * 86400 ? dateYearText(first.at) : dateText(first.at), to: dateText(end) })))];
}
