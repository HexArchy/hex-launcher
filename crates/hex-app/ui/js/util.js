import { t, plural, locale, IS_LINUX } from './i18n.js';

export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// Brand names are not translated; only "custom", "thirdparty" and "prism" (Minecraft instances) are.
const BRAND = {
  steam: 'Steam', epic: 'Epic Games', ea: 'EA', riot: 'Riot', gog: 'GOG', ubisoft: 'Ubisoft', battlenet: 'Battle.net', itch: 'itch.io', amazon: 'Amazon Games', rockstar: 'Rockstar', hydra: 'Hydra', heroic: 'Heroic', lutris: 'Lutris', crossover: 'CrossOver', xbox: 'Xbox',
  vkplay: 'VK Play', wargaming: 'Wargaming', lesta: 'Lesta Games', hoyoplay: 'HoYoPlay', humble: 'Humble', indiegala: 'IndieGala', gamejolt: 'Game Jolt', legacy: 'Legacy Games',
};
const BRAND_SHORT = { epic: 'Epic', prism: 'Minecraft' };
const APP = {
  steam: 'Steam', epic: 'Epic Games Launcher', ea: 'EA app', riot: 'Riot Client', gog: 'GOG Galaxy', ubisoft: 'Ubisoft Connect', battlenet: 'Battle.net', xbox: 'Xbox', itch: 'itch app', amazon: 'Amazon Games', rockstar: 'Rockstar Games Launcher', hydra: 'Hydra', heroic: 'Heroic Games Launcher', lutris: 'Lutris', crossover: 'CrossOver',
  vkplay: 'VK Play', wargaming: 'Wargaming Game Center', lesta: 'Lesta Game Center', hoyoplay: 'HoYoPlay', humble: 'Humble App', indiegala: 'IndieGala Client', gamejolt: 'Game Jolt', legacy: 'Legacy Games Launcher', prism: 'Minecraft',
};
export const sourceName = (s) => BRAND[s] || (s === 'prism' ? t('src.prism') : s === 'custom' ? t('src.custom') : s === 'thirdparty' ? t('src.thirdparty') : s === 'emulators' ? t('src.emulators') : s);
export const sourceShort = (s) => BRAND_SHORT[s] || BRAND[s] || (s === 'custom' ? t('src.customShort') : s === 'thirdparty' ? t('src.thirdpartyShort') : s === 'emulators' ? t('src.emulators') : s);
/** Where a game is from, in one or two words: its launcher, or the console of an emulated game. */
export const originName = (g) => g.system || sourceName(g.source);
// on Linux Heroic brings the games of these stores, and Heroic is what opens
const HEROICS = ['epic', 'gog', 'amazon'];
/** Name of the launcher program for "open launcher" commands. */
export const sourceApp = (s, linux = IS_LINUX) => APP[linux && HEROICS.includes(s) ? 'heroic' : s] || t('app.custom');

// The play time names whoever counted it (`playtimeFrom`, see "Play time" in docs/ARCHITECTURE.md). A game added by hand starts counting here, so its time
// is all there is. A game without time counted shows none at all, except in launchers that always count: the others (EA, Ubisoft...) do not say, it may
// well have been played outside Hex.
const COUNTS = new Set(['steam', 'itch', 'hydra', 'custom']);
export function playtimeInfo(g) {
  const s = g.playtimeSecs || 0;
  if (g.source === 'custom' || (s < 60 && COUNTS.has(g.source))) return { label: t('info.time'), text: fmtPlaytime(s), own: false };
  if (s >= 60 && g.playtimeFrom === 'store') return { label: g.system ? t('info.time') : t('info.timeIn', { s: sourceShort(g.source) }), text: fmtPlaytime(s), own: false };
  if (s >= 60 && g.playtimeFrom === 'playnite') return { label: t('info.timePlaynite'), text: fmtPlaytime(s), own: false };
  if (s < 60) return { label: t('info.time'), text: '', own: true };
  return { label: t('info.timeHex'), text: fmtPlaytime(s), own: true };
}

export function fmtPlaytime(secs) {
  if (!secs || secs < 60) return t('fmt.never');
  const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
  if (h === 0) return t('fmt.min', { n: m });
  if (h < 10 && m) return t('fmt.hm', { h, m });
  return t('fmt.h', { h: h.toLocaleString(locale()) });
}

export function fmtLastPlayed(ts, now = Date.now() / 1000) {
  if (!ts) return t('fmt.neverLaunched');
  const d = now - ts;
  if (d < 90) return t('fmt.justNow');
  if (d < 3600) return t('fmt.minAgo', { n: Math.round(d / 60) });
  const days = Math.floor(d / 86400);
  if (days < 1) { const n = Math.floor(d / 3600); return t('fmt.hoursAgo', { n, w: plural('u.hour', n) }); }
  if (days === 1) return t('fmt.yesterday');
  if (days < 30) return t('fmt.daysAgo', { n: days, w: plural('u.day', days) });
  if (days < 365) { const n = Math.floor(days / 30); return t('fmt.monthsAgo', { n, w: plural('u.month', n) }); }
  const n = Math.floor(days / 365);
  return t('fmt.yearsAgo', { n, w: plural('u.year', n) });
}

const decs = new Map();   // toLocaleString builds a formatter each time
function dec(v, digits) {
  const k = locale() + digits;
  if (!decs.has(k)) decs.set(k, new Intl.NumberFormat(locale(), { minimumFractionDigits: digits, maximumFractionDigits: digits }));
  return decs.get(k).format(v);
}
export function fmtSize(bytes) {
  if (bytes == null) return null;
  const gb = bytes / 1024 ** 3;
  if (gb >= 100) return `${Math.round(gb)} ${t('size.gb')}`;
  if (gb >= 1) return `${dec(gb, gb < 10 ? 1 : 0)} ${t('size.gb')}`;
  return `${Math.max(1, Math.round(bytes / 1024 ** 2))} ${t('size.mb')}`;
}

/** For comparing what somebody typed: lower case, е for ё, plain letters for the full-width ones an input method types, hiragana for katakana.
 *  Turkish has a dotted and a dotless i: "İ", "I" and "ı" all count as "i". */
export const normalize = (s) => (s || '').toLowerCase().replace(/ё/g, 'е').replace(/ı/g, 'i').replace(/i\u0307/g, 'i')
  .replace(/[\u3000\uff01-\uff5e\u30a1-\u30f6]/g, (c) => { const n = c.charCodeAt(0); return n === 0x3000 ? ' ' : String.fromCharCode(n - (n > 0xff00 ? 0xfee0 : 0x60)); });

export function debounce(fn, ms) {
  let tm;
  return (...a) => { clearTimeout(tm); tm = setTimeout(() => fn(...a), ms); };
}

/** "40%", in German and French "40 %". */
export const percent = (n) => t('cat.score', { p: n });

let hours = '';   // 'h23' | 'h12' | a locale that has the answer, from the system; '' = as in the language of Hex
export const setClock = (c) => { hours = c || ''; };
function hourCycle() {
  if (/^h\d\d$/.test(hours)) return hours;
  for (const l of [hours, locale()]) {
    try { if (l) return /^h1[12]$/.test(new Intl.DateTimeFormat(l, { hour: 'numeric' }).resolvedOptions().hourCycle) ? 'h12' : 'h23'; } catch { /* not a locale: the next one */ }
  }
  return 'h23';
}
/** For a date with its time: `toLocaleString(locale(), { day: …, ...clockOpts() })`. "08:23", or "8:23 AM" without the nought. */
export function clockOpts() { const c = hourCycle(); return { hour: c === 'h12' ? 'numeric' : '2-digit', minute: '2-digit', hourCycle: c }; }
/** Every time of day in Hex goes through here (or `clockOpts`), so that all of them look the same. */
export const clockText = (d = new Date(), more = {}) => d.toLocaleTimeString(locale(), { ...clockOpts(), ...more });

/** Backend errors are English diagnostics; the user gets one plain sentence in the UI language. */
export function plainError(e) {
  const s = String(e && e.message || e || '').toLowerCase();
  if (/checksum|sha-?256|hash|mismatch|corrupt/.test(s)) return t('err.checksum');
  if (/dns|offline|network|connect|resolve|timed? ?out|unreachable|os error 1100|no route|internet/.test(s)) return t('err.offline');
  if (/403|404|50\d|refused|blocked|tls|ssl|certificate|proxy|status/.test(s)) return t('err.blocked');
  if (/space|disk|permission|denied|access is denied|read-only|os error (3|5|112)\b/.test(s)) return t('err.disk');
  return t('err.other');
}

/** "Last played" of a game: time played without any recorded launch (imported / played elsewhere) is "unknown", not "never". */
export const fmtLast = (g) => (!g.lastPlayed && g.playtimeSecs >= 60 ? t('fmt.unknown') : neverKnown(g) ? '' : fmtLastPlayed(g.lastPlayed));

// These launchers tell when a game was played, so no date really means "never"; the others only know what Hex saw.
const KNOWS_PLAYED = new Set(['steam', 'hydra', 'riot', 'custom']);
/** No date and no way to know: say nothing rather than "not launched yet". */
export const neverKnown = (g) => !g.lastPlayed && !KNOWS_PLAYED.has(g.source) && !(g.playtimeSecs >= 60);

/** Size line for a game page / card: the real size, else the store's figure marked as approximate, else null. */
export const fmtSizeOrApprox = (g, approxBytes) => fmtSize(g.sizeBytes) || (approxBytes ? t('size.approx', { s: fmtSize(approxBytes) }) : null);

/** A duration for the statistics: "0 мин" for nothing, "12 мин", "3 ч 20 мин", "142 ч". */
export function fmtDur(secs) {
  const s = Math.max(0, secs || 0);
  if (s < 60) return t('fmt.min', { n: s === 0 ? 0 : '<1' });
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  if (h === 0) return t('fmt.min', { n: m });
  if (h < 10 && m) return t('fmt.hm', { h, m });
  return t('fmt.h', { h: h.toLocaleString(locale()) });
}

/** The one launcher order for every list (launcher bar, Settings > Launchers, Accounts, the wizard). */
export const LAUNCHER_ORDER = ['steam', 'epic', 'ea', 'riot', 'gog', 'battlenet', 'ubisoft', 'xbox', 'itch', 'amazon', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'prism', 'hydra'];
/** Launchers that are only mentioned when they are on this PC (never in a "not found" list). */
export const OPTIONAL_LAUNCHERS = ['hydra', 'rockstar', 'amazon', 'itch', 'vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'prism', 'emulators'];
/** Sources that are not a store of their own (custom, third-party tile, Heroic, Lutris and CrossOver / Whisky libraries, emulators): not in the list of stores in Settings > Launchers, no "open launcher" row. */
export const NOT_A_STORE = ['custom', 'thirdparty', 'heroic', 'lutris', 'crossover', 'emulators'];
const orderOf = (s) => { const i = LAUNCHER_ORDER.indexOf(s); return i < 0 ? LAUNCHER_ORDER.length : i; };
/** Sorts a list by launcher order (unknown sources last, then as they came). `src` picks the source id of an item. */
export const byLauncherOrder = (list, src = (x) => x.source) => [...list].sort((a, b) => orderOf(src(a)) - orderOf(src(b)));
/** "211 games" / "No games": the one string for a launcher's game count (Settings and the wizard). */
export const gamesCountText = (n) => (n > 0 ? t('set.l.games', { n, w: plural('u.game', n) }) : t('set.l.noGames'));
