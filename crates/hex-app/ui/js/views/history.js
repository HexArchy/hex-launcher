// Play history: what was played, day by day. A page of the statistics screen (stats.js) and the "sessions" row of the
// game's second screen (details.js) share the wording here.
import { h } from '../dom.js';
import { t, plural, locale } from '../i18n.js';
import { fmtDur } from '../util.js';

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

/** The day list. `add(el, item)` makes a row reachable by keyboard and pad. */
export function historyDays(data, add) {
  const days = data.days.map((d) => h('section', { class: 'hist-day' },
    h('h2', null, dayTitle(d.date), h('span', null, fmtDur(d.secs))),
    d.items.map((x) => add(h('button', { class: 'hist-row ringable', type: 'button' },
      h('span', { class: 'hist-t' }, x.continued ? t('hist.night') : time(x.start)), h('span', { class: 'hist-n' }, x.title), h('b', null, fmtDur(x.secs))), x))));
  return h('div', { class: 'hist' }, days, data.more ? h('p', { class: 'stt-none' }, t('hist.more')) : null);
}
