// Play history: what was played, day by day. A page of the statistics screen (stats.js) and the "sessions" row of the
// game's second screen (details.js) share the wording here.
import { h, ico } from '../dom.js';
import { t, plural, locale } from '../i18n.js';
import { fmtDur } from '../util.js';
import { gameIcon } from '../parts/art.js';

const time = (ts) => new Date(ts * 1000).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);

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

/** What a row of the log is called; a game that left the library without a trace has no name any more. */
export const titleOf = (x) => x.title || t('hist.gone');

const ROWS = 40;   // sessions put on the page at a time: 60 days can be thousands of them

/** The day list, built as far as it is looked at. `add(el, item)` makes a row reachable by keyboard and pad, `addRemoved(el)` the one under the last day that leads to the sessions taken out; `more()` builds the next days and says whether there were any. */
export function historyDays(data, gameOf, add, addRemoved) {
  let next = 0;
  const el = h('div', { class: 'hist' });
  const day = (d) => h('section', { class: 'hist-day' },
    h('h2', null, dayTitle(d.date), h('span', null, fmtDur(d.secs))),
    d.items.map((x) => add(h('button', { class: 'hist-row ringable', type: 'button' },
      gameIcon(gameOf(x)), h('span', { class: 'hist-n' }, titleOf(x)), h('span', { class: 'hist-t' }, x.continued ? t('hist.night') : time(x.start)), h('b', null, fmtDur(x.secs)), h('span', { class: 'hist-more', title: t('sf.more') }, ico('dots'))), x)));
  const removed = () => addRemoved(h('button', { class: 'hist-row out ringable', type: 'button' }, h('span', { class: 'hist-n' }, t('sf.removed')), h('b', null, String(data.removed.length))));
  if (!data.days.length) { el.append(h('p', { class: 'stt-none big' }, t('sf.none'))); if (data.removed.length) el.append(removed()); }
  function more() {
    if (next >= data.days.length) return false;
    for (let n = 0; next < data.days.length && n < ROWS; next++) { n += data.days[next].items.length; el.append(day(data.days[next])); }
    if (next >= data.days.length && data.more) el.append(h('p', { class: 'stt-none' }, t('hist.more')));
    if (next >= data.days.length && data.removed.length) el.append(removed());
    return true;
  }
  more();
  return { el, more };
}
