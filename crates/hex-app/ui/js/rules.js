// Library rules: one engine for the library filter and for smart collections (a filter saved under a name).
// A rule set is an open map, stored as it is in library.json (docs/ARCHITECTURE.md, "Smart collections"). A rule this build does
// not know, or whose value it can not read, is ignored when matching and kept when the collection is edited. No DOM, no state here.
import { normalize } from './util.js';

const str = (v) => typeof v === 'string' && v.trim() !== '';
const num = (v) => typeof v === 'number' && Number.isFinite(v);
/** { min?, max? } with at least one number and nothing else. */
const range = (v) => !!v && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).length > 0 && Object.entries(v).every(([k, x]) => (k === 'min' || k === 'max') && num(x));
const within = (n, r) => n != null && (r.min == null || n >= r.min) && (r.max == null || n <= r.max);
const STATUS = {
  open: (s) => s !== 'done' && s !== 'dropped',
  playing: (s) => s === 'playing', done: (s) => s === 'done', planned: (s) => s === 'planned', dropped: (s) => s === 'dropped',
};
const never = (g) => !g.lastPlayed && (g.playtimeSecs || 0) < 60;

/** What `goodFor` may ask for (src/goodfor.rs). */
export const GOOD_FOR = ['pad', 'sofa', 'online', 'offline', 'lang'];

/** The game, or its copy, from this store: a game owned twice is a game of both stores, whichever copy Play starts. */
export const copyIn = (g, source) => (g.source === source ? g : (g.copies || []).find((c) => c.source === source));

/** How a game runs on a Mac, as `macRun` of state.js says it. */
export const MAC_RUN = ['native', 'crossover', 'maybe'];

// rule -> [value is readable, (value, ctx) -> (game) -> bool]
const RULES = {
  source: [str, (v) => (g) => !!copyIn(g, v)],
  /** Console of an emulated game, by its name (`PlayStation 2`). */
  system: [str, (v) => (g) => g.system === v],
  genre: [num, (v, c) => (g) => (c.genres[g.id] || []).some((x) => x.id === v)],
  /** One of GOOD_FOR. A game nothing is known about does not match; the filter sheet says how many those are. */
  goodFor: [(v) => GOOD_FOR.includes(v), (v, c) => (g) => ((c.goodFor || {})[g.id] || {})[v] === true],
  /** One of MAC_RUN. Nothing is known (another system, no Steam page): no match. */
  mac: [(v) => MAC_RUN.includes(v), (v, c) => (g) => !!c.mac && c.mac(g) === v],
  status: [(v) => Object.hasOwn(STATUS, v), (v) => (g) => STATUS[v](g.status)],
  collection: [str, (v) => (g) => (g.collections || []).includes(v)],
  text: [str, (v) => { const q = normalize(v.trim()); return (g) => normalize(g.title).includes(q) || (!!g.originalTitle && normalize(g.originalTitle).includes(q)); }],
  installed: [(v) => typeof v === 'boolean', (v) => (g) => !!g.installed === v],
  favorite: [(v) => typeof v === 'boolean', (v) => (g) => !!g.favorite === v],
  /** Main story, hours. */
  timeToBeat: [range, (v, c) => (g) => within(c.hours[g.id], v)],
  /** { never: true } | { withinDays: n } | { notForDays: n } (played, but not lately). */
  played: [(v) => !!v && typeof v === 'object' && Object.keys(v).length === 1 && (v.never === true || num(v.withinDays) || num(v.notForDays)),
    (v, c) => (v.never ? never : v.withinDays != null ? (g) => g.lastPlayed > c.now - v.withinDays * 86400 : (g) => !!g.lastPlayed && g.lastPlayed < c.now - v.notForDays * 86400)],
  /** The user's own rating: { min?, max? } of 1 to 5, or { none: true }. */
  rating: [(v) => range(v) || (!!v && typeof v === 'object' && Object.keys(v).length === 1 && v.none === true), (v) => (v.none ? (g) => !g.rating : (g) => within(g.rating || null, v))],
  /** Size on disk, GB. */
  size: [range, (v) => (g) => within(g.sizeBytes == null ? null : g.sizeBytes / 1024 ** 3, v)],
};

export const knows = (k, v) => Object.hasOwn(RULES, k) && RULES[k][0](v);

/** One predicate for a rule set. `ctx`: { genres: id -> [{id}], goodFor: id -> { pad, sofa, online, offline, lang }, hours: id -> n, mac: game -> MAC_RUN or null, now: unix seconds }. */
export function matcher(rules, ctx) {
  const tests = Object.entries(rules || {}).filter(([k, v]) => knows(k, v)).map(([k, v]) => RULES[k][1](v, ctx));
  return (g) => tests.every((f) => f(g));
}

/** Splits stored rules into the ones this build can show and the rest, which has to be kept. */
export function splitRules(rules) {
  const known = {}, unknown = {};
  for (const [k, v] of Object.entries(rules || {})) (knows(k, v) ? known : unknown)[k] = v;
  return { known, unknown };
}

/** The rules behind the fields of the filter sheet (empty fields give no rule). */
export function rulesOf(f) {
  const r = {};
  for (const k of Object.keys(RULES)) if (knows(k, f[k])) r[k] = k === 'text' ? f[k].trim() : f[k];
  return r;
}

/** Rules that need data loaded besides the library itself. */
export const needsData = (rules) => !!rules && (rules.genre != null || rules.timeToBeat != null || rules.goodFor != null);
