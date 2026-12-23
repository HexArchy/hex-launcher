// When a game comes out, in words: "in 12 days", "Mar 12", "in March 2027", "in 2027". Steam sends the last day of the month, quarter or
// year a studio named, so only `releaseBy: 'day'` is a day to count down to.
import { t, plural, locale } from '../i18n.js';

const DAY = 86400000;
const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** The words after "out": null when there is no date, or it has passed and the game is still not out. */
export function releaseWords(item, now = Date.now()) {
  if (!item || !item.releaseAt) return null;
  const d = new Date(item.releaseAt * 1000);
  if (d.getTime() < now) return null;
  const y = d.getUTCFullYear(), m = d.getUTCMonth();   // the end of a span, given in UTC
  switch (item.releaseBy) {
    case 'year': return t('rd.year', { y });
    case 'quarter': return t('rd.quarter', { q: Math.floor(m / 3) + 1, y });
    case 'month': return t('rd.month', { m: t('rd.months').split('|')[m], y });
    default: {
      const n = Math.round((midnight(d) - midnight(new Date(now))) / DAY);
      if (n < 1) return t('rd.today');
      if (n === 1) return t('rd.tomorrow');
      if (n <= 31) return t('rd.days', { n, u: plural('u.day', n) });
      const same = d.getFullYear() === new Date(now).getFullYear();
      return d.toLocaleDateString(locale(), { day: 'numeric', month: 'long', ...(same ? {} : { year: 'numeric' }) }).replace(/\s*г\.$/, '');
    }
  }
}

/** The line of a tile for a game that is not out: "out in 12 days", or just "Coming soon". */
export const soonText = (item) => { const date = releaseWords(item); return date ? t('cat.soonDate', { date }) : t('sp.soon'); };

/** For sorting: the nearest release first, then the games without a date, then what is out already. */
export function releaseRank(item, now = Date.now()) {
  if (!item.comingSoon) return Infinity;
  return item.releaseAt && item.releaseAt * 1000 >= now ? item.releaseAt : 1e12;
}
