// "Will it run here?" (shop_hardware): the judgement as one sentence, and the published requirements it was made from.
import { h } from '../dom.js';
import { onMac } from '../state.js';
import { t, locale } from '../i18n.js';

const TIER = { platinum: 'good', gold: 'good', silver: 'mixed', bronze: 'mixed', borked: 'bad' };
// "12.05" is macOS 12.5, "10.15" is 10.15
const macVersion = (v) => { const minor = Math.round((v % 1) * 100); return Math.floor(v) + (minor ? '.' + minor : ''); };
const gb = (n) => new Intl.NumberFormat(locale(), { maximumFractionDigits: n < 10 ? 1 : 0 }).format(n);

export const fitTitle = () => t(onMac() ? 'fit.titleMac' : 'fit.title');

/** The sentence, only when it warns: before installing. Too little space is no reason (the choice of a drive shows it), a Windows game on
 * a Mac without good reports is one. `fit` is null when nothing is known about the game. */
export const fitWarning = (fit) => (!fit ? null : fit.wont || (fit.via === 'crossover' && TIER[fit.tier] !== 'good') || (fit.antiCheat && !lacks(fit)) || fit.firmware ? fitText(fit) : null);
const lacks = (fit) => !!fit.verdict && fit.verdict.level === 'no' && fit.verdict.parts[0] !== 'disk';

/** One sentence for the answer of `shop_hardware`. */
export function fitText(fit) {
  const v = fit.verdict, mac = onMac();
  const say = (key, more) => t('fit.' + key, { pc: t(mac ? 'fit.pcMac' : 'fit.pc'), ...more });
  const part = v && v.parts[0], many = v && v.parts.length > 1;
  // Linux: a game kept out by its anti-cheat. That nothing starts says more than a weak part, a closed online game less
  if (fit.antiCheat && (fit.antiCheat === 'all' || !lacks(fit))) return say('anti.' + (fit.valve ? fit.rated : fit.antiCheat));
  // what can be switched on in the PC's settings; a part that is too weak cannot
  if (fit.firmware && !lacks(fit)) return say('fw.' + fit.firmware);
  if (v && v.level === 'no') {
    if (part === 'system') return say(mac ? 'no.systemMac' : 'no.system', { need: mac ? macVersion(v.need) : v.need, have: mac ? macVersion(v.have) : v.have });
    return say('no.' + part, v.need != null ? { need: gb(v.need), have: gb(v.have) } : {});
  }
  // Valve rates SteamOS on other computers without trying this one: what its parts say comes first, and 2 is the best there
  const parts = fit.rated === 'steamos' && fit.valve > 1 && !fit.via && v && ['well', 'enough', 'below'].includes(v.level);
  if (fit.valve && !parts) return say(fit.rated + '.' + (fit.rated === 'steamos' ? Math.min(fit.valve, 2) : fit.valve));
  if (fit.via) return say(fit.via + (TIER[fit.tier] ? '.' + TIER[fit.tier] : ''));
  if (!v) return say('unsure');
  const newer = (fit.newer || [])[0];   // from after Hex's tables: only its place in the family is known
  if (newer && ['well', 'enough', 'below'].includes(v.level)) return say('newer.' + newer);
  if (v.level === 'well' || v.level === 'enough') return say(v.level);
  if (v.level === 'below') return many ? say('below.many') : say('below.' + part, v.need != null ? { need: gb(v.need), have: gb(v.have) } : {});
  if (v.level === 'partly') {
    if (many || part === 'memory') return say('partly.many');
    return say((fit.strange.includes(part) ? 'strange.' : 'partly.') + part);
  }
  return say(part === 'system' ? (mac ? 'unsure.systemMac' : 'unsure.system') : 'unsure');
}

/** The published text: minimum and recommended side by side; null when there is none. */
export function fitDetails(fit) {
  const col = (title, lines) => (lines.length ? h('div', { class: 'fitcol' }, h('h4', null, t(title)), ...lines.map((l) => {
    const at = l.indexOf(':');
    if (at < 1 || at > 40) return h('p', null, niceReq(l));
    return h('p', null, h('span', null, l.slice(0, at).replace(/\s*\*$/, '')), niceReq(l.slice(at + 1)));
  })) : null);
  const cols = [col('fit.min', fit.text.min), col('fit.rec', fit.text.rec)].filter(Boolean);
  const at = fit.antiCheat && fit.antiCheatAt && new Date(fit.antiCheatAt + 'T12:00:00Z');
  if (at) cols.push(h('p', { class: 'fitsrc' }, t('fit.antiSrc', { d: at.toLocaleDateString(locale(), { month: 'long', year: 'numeric' }) })));
  return cols.length ? h('div', { class: 'fitcols' }, cols) : null;
}

// Some pages are written in capitals: tidy the case.
const UPPER = new Set(['AMD', 'NVIDIA', 'GPU', 'CPU', 'GTX', 'RTX', 'GT', 'RX', 'HD', 'UHD', 'APU', 'FX', 'XT', 'TI', 'SLI', 'DDR', 'DX', 'GB', 'MB', 'RAM', 'VRAM', 'SSD', 'HDD', 'SSE', 'AVX', 'II', 'III', 'IV', 'VR', 'LE', 'SE']);
const NAMES = { GEFORCE: 'GeForce', RADEON: 'Radeon', RYZEN: 'Ryzen', THREADRIPPER: 'Threadripper', BIT: 'bit', WINDOWS: 'Windows', CORE: 'Core', INTEL: 'Intel', DIRECTX: 'DirectX', OR: 'or', AND: 'and' };
export function niceReq(text) {
  const s = String(text).trim(), letters = s.replace(/[^A-Za-z]/g, '');
  if (letters.length <= 5 || s.replace(/[^A-Z]/g, '').length / letters.length <= 0.6) return s;
  return s.replace(/[A-Za-z][A-Za-z0-9]*/g, (w) => {
    if (/\d/.test(w)) return /^I[3579]$/.test(w) ? w.toLowerCase() : w;
    const u = w.toUpperCase();
    return NAMES[u] || (UPPER.has(u) ? u : u[0] + u.slice(1).toLowerCase());
  });
}
