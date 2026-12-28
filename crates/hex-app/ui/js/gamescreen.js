// "Экран и звук" of a game without its page: what this PC can set (the answer of display_info), the choice in words, the suggestion.
import { t } from './i18n.js';

export const sameMode = (a, b) => !!a && !!b && a.w === b.w && a.h === b.h && a.hz === b.hz;
const SIZES = { '7680x4320': '8K', '3840x2160': '4K' };
const size = (m) => SIZES[m.w + 'x' + m.h] || `${m.w}×${m.h}`;
export const modeText = (m) => `${size(m)}, ${m.hz} ${t('gs.hz')}`;

/** What a display is called here: a laptop panel has no name, and two of the same monitor have the same one. */
export function screenName(info, s) {
  const i = info.screens.findIndex((x) => x.id === s.id);
  if (!s.name) return i < 0 ? t('gs.screen') : t('gs.screenN', { n: i + 1 });
  return info.screens.filter((x) => x.name === s.name).length > 1 && i >= 0 ? `${s.name} (${i + 1})` : s.name;
}
/** "LG TV (NVIDIA High Definition Audio)": what comes first is what the user calls it, unless two outputs share that. */
export function soundName(info, o) {
  const short = (n) => n.replace(/\s*\([^()]*(\([^()]*\)[^()]*)*\)$/, '') || n;
  return info.outputs.some((x) => x.id !== o.id && short(x.name) === short(o.name)) ? o.name : short(o.name);
}
export const planName = (p) => p.name || (['performance', 'balanced', 'power-saver'].includes(p.id) ? t('gs.p.' + p.id) : p.id);

const isSet = (p) => !!p && !!(p.hdr || p.mode || p.screen || p.sound || p.plan);

const idOf = (x) => (x ? x.id : null);
/** The same choice, whatever the devices were called when it was made. */
const samePref = (a, b) => !!a.hdr === !!b.hdr && (a.mode ? sameMode(a.mode, b.mode) : !b.mode)
  && ['screen', 'sound', 'plan'].every((k) => idOf(a[k]) === idOf(b[k]));

/** Games whose choice can be taken over: `[{ title, pref, said }]`, by title. One that is chosen here already is no choice. */
export function takeFrom(info, titleOf) {
  return Object.entries(info.others || {})
    .filter(([, p]) => isSet(p) && !samePref(p, info.pref || {}))
    .map(([id, pref]) => ({ title: titleOf(id), pref, said: sentence({ ...info, pref }) }))
    .filter((x) => x.title)
    .sort((a, b) => a.title.localeCompare(b.title));
}

/** The display the picture settings are for; undefined: the chosen one is not connected. */
export const targetOf = (info, p) => info.screens.find((s) => (p.screen || info.here ? s.id === (p.screen ? p.screen.id : info.here) : s.main));

/** What there is to choose from on this PC, or was chosen before. */
export function choices(info) {
  const p = info.pref || {}, s = targetOf(info, p);
  return {
    screen: info.screens.length > 1 || !!p.screen,
    mode: (!!s && s.modes.length > 1) || !!p.mode,
    hdr: (!!s && s.hdr != null) || !!p.hdr,
    sound: info.outputs.length > 1 || !!p.sound,
    plan: info.plans.length > 1 || !!p.plan,
  };
}

/** "4K, 120 Hz, HDR, sound on TV"; null: nothing is chosen. */
export function sentence(info) {
  const p = info.pref;
  if (!isSet(p)) return null;
  return [
    p.mode && modeText(p.mode), p.hdr && t('gs.hdr'), p.screen && t('gs.s.screen', { n: screenName(info, p.screen) }),
    p.sound && t('gs.s.sound', { n: soundName(info, p.sound) }), p.plan && t('gs.s.plan', { n: planName(p.plan) }),
  ].filter(Boolean).join(', ');
}

/** The line of the row in "Управление игрой"; null: no row (its end is not seen, or there is nothing to choose). */
export function screenLine(info) {
  if (!info || (!isSet(info.pref) && (!info.followed || !Object.values(choices(info)).some(Boolean)))) return null;
  return { value: sentence(info) || t('gs.asis') };
}

/** One thing worth turning on, from what is known already; null: nothing. */
export function suggestion(info) {
  const p = info.pref || {}, s = targetOf(info, p);
  if (!s || info.streaming) return null;
  if (info.hdrGame && s.hdr === false && !p.hdr) return { kind: 'hdr' };
  if (p.mode) return null;
  const best = s.modes.filter((m) => m.w === s.mode.w && m.h === s.mode.h).reduce((a, m) => (m.hz > a.hz ? m : a), s.mode);
  return best.hz >= s.mode.hz + 20 ? { kind: 'hz', mode: best, now: s.mode.hz } : null;
}

/** One row per resolution at its best refresh rate, the chosen one in place of its resolution; at most five. */
export function shortModes(modes, cur) {
  const best = new Map();
  for (const m of modes) if (!best.has(m.w + 'x' + m.h)) best.set(m.w + 'x' + m.h, m);   // best first already
  if (cur) best.set(cur.w + 'x' + cur.h, cur);
  const list = [...best.values()].sort((a, b) => b.w * b.h - a.w * a.h);
  const keep = list.slice(0, 5);
  if (cur && !keep.includes(cur)) keep[4] = cur;
  return keep;
}
