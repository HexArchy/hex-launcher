// Play history: what was played, day by day. A page of the statistics screen (stats.js) and the "sessions" row of the
// game's second screen (details.js) share the wording here.
import { h, ico } from '../dom.js';
import { t, plural, locale, cap } from '../i18n.js';
import { clockText, fmtDur } from '../util.js';
import { gameIcon } from '../parts/art.js';
import { emptyState } from '../parts/empty.js';

const time = (ts) => clockText(new Date(ts * 1000));
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** "Сегодня", "Вчера", "Пятница, 11 декабря"; the year only when it is not this one. */
export function dayTitle(date) {
  const now = new Date();
  if (date === iso(now)) return t('stats.today');
  if (date === iso(new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1))) return t('fmt.yesterday');
  const [y, m, d] = date.split('-').map(Number);
  return cap(new Date(y, m - 1, d).toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', ...(y === now.getFullYear() ? {} : { year: 'numeric' }) }));
}

/** "Сегодня, 21:40" for one session. */
export const sessionWhen = (s) => `${dayTitle(iso(new Date(s.start * 1000)))}, ${time(s.start)}`;
export const sessionsText = (n) => t('stats.sessions', { n, w: plural('u.session', n) });

/** The day of a session, "2026-09-19". */
export const dayOf = (s) => iso(new Date(s.start * 1000));

/** What a row of the log is called; a game that left the library without a trace has no name any more. */
export const titleOf = (x) => x.title || t('hist.gone');

const ROWS = 40;   // sessions put on the page at a time: 60 days can be thousands of them

/** The day list, built as far as it is looked at, from day `from` on. `add(el, item, date, n)` makes a row reachable by keyboard and pad;
 *  `tail`: { earlier(el), removed(el) } the same for the ways under the last day (to older days, to the sessions taken out).
 *  `more()` builds the next days, `newer()` the days before the first one built; both say whether there were any. */
export function historyDays(data, gameOf, add, tail, from = 0) {
  let first = from, next = from;
  const el = h('div', { class: 'hist' });
  const day = (d) => h('section', { class: 'hist-day', dataset: { date: d.date }, style: `--rows:${d.items.length}` },
    h('h2', null, dayTitle(d.date), h('span', null, fmtDur(d.secs))),
    d.items.map((x, n) => add(h('button', { class: 'hist-row ringable', type: 'button' },
      gameIcon(gameOf(x), x.id), h('span', { class: 'hist-n' }, titleOf(x)), h('span', { class: 'hist-t' }, x.continued ? t('hist.night') : time(x.start)), h('b', null, fmtDur(x.secs)), h('span', { class: 'hist-more', title: t('sf.more') }, ico('dots'))), x, d.date, n)));
  const way = (label, n) => h('button', { class: 'hist-row out ringable', type: 'button' }, h('span', { class: 'hist-n' }, label), n ? h('b', null, String(n)) : null);
  function end() {
    const ways = [data.more ? tail.earlier(way(t('hist.earlier'))) : null, data.removed.length ? tail.removed(way(t('sf.removed'), data.removed.length)) : null].filter(Boolean);
    if (!data.more && data.days.length) el.append(h('p', { class: 'stt-none' }, t('hist.first')));
    if (ways.length) el.append(h('div', null, ways));
  }
  function more() {
    if (next >= data.days.length) return false;
    for (let n = 0; next < data.days.length && n < ROWS; next++) { n += data.days[next].items.length; el.append(day(data.days[next])); }
    if (next >= data.days.length) end();
    return true;
  }
  function newer() {
    if (!first) return false;
    const to = first;
    for (let n = 0; first > 0 && n < ROWS; first--) n += data.days[first - 1].items.length;
    el.prepend(...data.days.slice(first, to).map(day));
    return true;
  }
  if (data.days.length) more();
  else { el.append(emptyState({ title: t('sf.none') }).el); end(); }
  return { el, more, newer };
}
