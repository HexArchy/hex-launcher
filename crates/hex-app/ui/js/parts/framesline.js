// "How games run" (src/frames.rs): how a game ran the last time, as one calm line on its page and as cards on its second screen.
// The numbers and the words come from crates/hex-frames; here they only get their names.
import { h } from '../dom.js';
import { t, locale, plural } from '../i18n.js';
import { fmtDur } from '../util.js';

const num = (n, digits = 0) => new Intl.NumberFormat(locale(), { maximumFractionDigits: digits }).format(n);

/** The share of the time that went into stutters, in words. */
export function lostText(r) {
  if (!r.stutters) return t('ran.none');
  const p = r.lost * 100;
  return p < 0.1 ? t('ran.lostLess', { p: num(0.1, 1) }) : t('ran.lost', { p: num(p, p < 10 ? 1 : 0) });
}

/** The line: what it says, and what stands quietly behind it. */
export const lineParts = (r) => (r.word ? [t('ran.w.' + r.word), lostText(r)] : [t('ran.w.unknown'), t('ran.y.' + r.why)]);

/** The cards: [name, value, wide?]. The last one says what the numbers mean, or why there are none. */
export function cardsOf(r) {
  if (!r.word) return [[t('ran.w.unknown'), t('ran.why.' + r.why, { page: t('set.cat.net') }), true]];
  const p = r.lost * 100;
  return [
    [t('ran.avg'), t('ran.fps', { n: num(r.fps) })],
    [t('ran.low'), t('ran.fps', { n: num(r.low) })],
    [t('ran.stutters', { d: fmtDur(r.secs) }), r.stutters ? `${num(r.stutters)} ${plural('ran.stutter', r.stutters)}` : t('ran.none')],
    [t('ran.time'), r.stutters && p < 0.1 ? t('ran.less', { p: num(0.1, 1) }) : t('ran.p', { p: num(p, p < 10 ? 1 : 0) })],
    [t('ran.how'), t('ran.howText'), true],
  ];
}

export const fillLine = (el, r) => { const [a, b] = lineParts(r); el.replaceChildren(h('b', null, a), h('span', { class: 'ptro-next' }, b)); };
