// Money text, "updated N min ago" and the price line used by store cards and the store page.
// Prices arrive as integer minor units + ISO currency; "≈" is added here when the value was converted at the CBR rate.
import { h } from '../dom.js';
import { t, locale } from '../i18n.js';

const nf = (opts) => new Intl.NumberFormat(locale(), opts);

// the currency the owner picked in Settings (empty = rubles where a rate exists, as the store always did) and the CBR rates
let shown = { cur: '', perRub: null };
export function setShownCurrency(cur, rates) { shown = { cur: String(cur || '').toUpperCase(), perRub: (rates && rates.perRub) || null }; }

/** The price's minor units in the picked currency, or null when it is that currency already or no rate converts it. */
function inShown(m) {
  const cur = shown.cur, per = shown.perRub;
  if (!cur || !m || m.currency === cur || !per) return null;
  const rub = m.currency === 'RUB' ? m.minor : per[m.currency] ? m.minor * per[m.currency] : null;
  if (rub == null) return null;
  if (cur === 'RUB') return { minor: Math.round(rub), currency: 'RUB' };
  return per[cur] ? { minor: Math.round(rub / per[cur]), currency: cur } : null;
}
// a converted price is an estimate: three significant digits ("≈ 656 000 UZS", "≈ 41,20 $"), whole units from 100 up
function roundShown(m) {
  const major = Math.abs(m.minor) / 100;
  if (major < 100) return m;
  const step = major >= 1000 ? 10 ** (Math.floor(Math.log10(major)) - 2) : 1;
  return { ...m, minor: Math.sign(m.minor) * Math.round(major / step) * step * 100 };
}

/** 359900 kopecks -> "3 599 ₽". Other currencies use the standard currency format. */
export function moneyText(m) {
  if (!m) return '';
  const major = m.minor / 100;
  const frac = Number.isInteger(major) ? 0 : 2;
  if (m.currency === 'RUB') return nf({ minimumFractionDigits: frac, maximumFractionDigits: frac }).format(major) + ' ₽';
  try { return nf({ style: 'currency', currency: m.currency, minimumFractionDigits: frac, maximumFractionDigits: frac }).format(major); }
  catch { return `${major} ${m.currency}`; }
}

/** What the user pays in rubles: the price itself, or "≈ N ₽" for a converted one. */
export function priceText(price) {
  if (!price) return '';
  const conv = inShown(price.money);
  if (conv) return '≈ ' + moneyText(roundShown(conv));
  if (shown.cur && shown.cur === price.money.currency) return moneyText(price.money);
  if (price.money.currency === 'RUB') return moneyText(price.money);
  if (price.rub != null) return (price.approx ? '≈ ' : '') + moneyText({ minor: price.rub, currency: 'RUB' });
  return moneyText(price.money);
}

/** Original price when it is shown struck through (same currency treatment as priceText). */
export function oldPriceText(price) {
  if (!price || !price.initial || price.discountPercent <= 0) return '';
  const conv = inShown(price.initial);
  if (conv) return '≈ ' + moneyText(roundShown(conv));
  if (shown.cur && shown.cur === price.money.currency) return moneyText(price.initial);
  if (price.money.currency === 'RUB' || price.rub == null) return moneyText(price.initial);
  const rub = Math.round(price.rub * price.initial.minor / Math.max(1, price.money.minor));
  return (price.approx ? '≈ ' : '') + moneyText({ minor: rub, currency: 'RUB' });
}

/** "обновлено 12 мин назад" from a unix time. */
export function ageText(fetchedAt, now = Date.now() / 1000) {
  if (!fetchedAt) return '';
  const m = Math.floor((now - fetchedAt) / 60);
  if (m < 1) return t('store.ageNow');
  if (m < 60) return t('store.age', { n: m, u: t('au.min') });
  const hh = Math.floor(m / 60);
  if (hh < 48) return t('store.age', { n: hh, u: t('au.h') });
  return t('store.age', { n: Math.floor(hh / 24), u: t('au.d') });
}

/** Short date "19 дек" / "Dec 19" from a unix time. */
export function dateText(ts) {
  if (!ts) return '';
  return new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
}

/**
 * Price line: [-33%] [old struck] [now]. Free games say "Бесплатно". `stale` greys the whole line.
 * Elements are plain spans so cards and rows can place them freely.
 */
export function priceLine(price, { free = false, soon = false } = {}) {
  const el = h('span', { class: 'pline' + (price && price.stale ? ' stale' : '') });
  if (free) { el.append(h('b', { class: 'pnow' }, t('store.free0'))); return el; }
  if (!price) { el.append(h('span', { class: 'pnone' }, t(soon ? 'store.notReleased' : 'store.priceLater'))); return el; }
  if (price.discountPercent > 0) el.append(h('i', { class: 'pdisc' }, t('store.discount', { n: price.discountPercent })));
  const old = oldPriceText(price);
  if (old) el.append(h('s', { class: 'pold' }, old));
  el.append(h('b', { class: 'pnow' }, price.money.minor === 0 ? t('store.free0') : priceText(price)));
  return el;
}

/** "25 февр. 2022" / "Feb 25, 2022" from a unix time (the year matters for a release date). */
export function dateYearText(ts) {
  if (!ts) return '';
  return new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' }).replace(/\s*г\.$/, '');
}
