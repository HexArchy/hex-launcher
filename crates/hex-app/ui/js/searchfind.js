// Finding a setting, a screen or something to do with a game by what a person types (views/search.js). The rows are in settingsindex.js, the
// screens and actions in searchplaces.js, their words in searchwords.js, what a language says everywhere in searchlang/<language>.js.
// How a typed word is understood, each step only when the ones before it found nothing:
//   1. the word itself, its other endings, its unfinished start, what means the same;
//   2. the other keyboard layout;   3. a name written by ear in the other alphabet ("стим", "zagruzki");   4. a slip of the fingers.
// Then the words of the whole sentence are weighed: the rarer a word, the more it says. A row has to answer for most of what was said, and
// words nobody here knows speak for the name of a game: no row at all is better than an unrelated one. Loaded with the search, not at start.
import { state, gameById, isChild } from './state.js';
import { searchGames } from './libsearch.js';
import { t, lang } from './i18n.js';
import { normalize } from './util.js';
import { swapLayout } from './searchindex.js';
import { translit, within } from './fuzzy.js';
import { stemOf } from './searchstem.js';
import { WORDS, FILLER, VERBS } from './searchwords.js';
import { PLACES, ACTIONS } from './searchplaces.js';
import { ROWS, has } from './settingsindex.js';
import { leftRows } from './parts/rows.js';
import { wayTo, parentOf, TOPS } from './ways.js';
import ru from './searchlang/ru.js';
import en from './searchlang/en.js';

const CJK = /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/, CYR = /[а-яіїєґ]/;
const split = (s) => normalize(s).replace(/['’`]/g, '').split(/[^\p{L}\p{N}_]+/u).filter(Boolean);

// ---- the languages: Russian and English always, the language of Hex when it is another one

const more = {};   // language -> its file, once it is here
/** Everything the search of this language needs. Asked for when the search opens; until it is here Russian and English answer. */
export async function ready() {
  const l = lang();
  if (l !== 'ru' && l !== 'en' && !more[l]) {
    more[l] = (await import(`./searchlang/${l}.js`)).default;
    dict = null;
  }
  book();   // before the first key, not with it
}

// ---- a word by ear

const EAR = [[/tion/g, 'shn'], [/ph/g, 'f'], [/sch|tsch/g, 'sh'], [/ck|q/g, 'k'], [/^x/, 'iks'], [/x/g, 'ks'], [/c(?=[eiy])/g, 's'], [/ch/g, '4'], [/c/g, 'k'], [/ee|ea|ie/g, 'i'], [/oo|ou|ue|ew/g, 'u'], [/ay|ey|ai|ei/g, 'e'], [/oy|oi/g, 'o'],
  [/dzh|zh|j|g(?=[ei])/g, '8'], [/sh/g, '5'], [/th/g, 't'], [/w/g, 'v'], [/z/g, 's'], [/y/g, 'i'], [/h/g, ''], [/(?<=.{3})e$/, ''], [/(.)\1+/g, '$1']];
/** Spellings that sound alike get one form: "стим" and "steam", "дуалсенс" and "dualsense". */
export const ear = (w) => EAR.reduce((s, [a, b]) => s.replace(a, b), CYR.test(w) ? translit(w.replace(/дж/g, 'zh').replace(/кс/g, 'x').replace(/ей|эй/g, 'ay').replace(/ой/g, 'oy').replace(/ю/g, 'u')) : w);
const bones = (s) => s.replace(/[aeiou]/g, '');

// ---- the words there are

let dict = null, dictOf = '';
/** Every line there is and every word that leads to one, in the language of the interface. Whether a line exists right now is asked when it is found. */
function book() {
  if (dict && dictOf === lang()) return dict;
  const langs = [ru, en, more[lang()]].filter(Boolean), l3 = more[lang()] || {};
  const apart = new Set(langs.flatMap((l) => split(l.apart || ''))), stem = (w) => (apart.has(w) ? w.slice(0, 5) + '!' : stemOf(w, l3.endings));
  const stems = (l) => new Set(langs.flatMap((x) => split(x[l] || '')));
  const words = new Map();   // word -> { w, s, own: Map(line -> worth), groups }
  const word = (w) => { let e = words.get(w); if (!e) words.set(w, e = { w, s: stem(w), lines: new Map(), groups: new Set(), said: false }); return e; };
  const phrases = [], lines = [];   // phrases: { stems, line | group, worth }
  const tell = (line, text, worth) => {
    for (const w of split(text)) {
      if (w.includes('_')) { phrases.push({ text: w, parts: w.split('_'), stems: w.split('_').map(stem), line, worth }); w.split('_').forEach(word); word(w.replace(/_/g, '')).lines.set(line, worth); continue; }
      const e = word(w);
      e.lines.set(line, Math.max(e.lines.get(line) || 0, worth));
    }
  };
  const filler = new Set([...FILLER, ...stems('filler')]);
  const add = (kind, id, key, x) => {
    const i = lines.length, name = t(key), also = [WORDS[key] || '', l3.places && l3.places[key] || '', x.words || ''].join(' ');
    const own = split(name).map((w) => ({ w, s: stem(w) }));
    lines.push({ kind, id, name, own, core: own.filter((w) => !filler.has(w.w)), second: new Set((also.match(/=\S+/g) || []).map((w) => stem(normalize(w.slice(1))))), ...x });
    tell(i, name, 1);
    tell(i, also.replace(/=\S+/g, ''), 0.85);
    tell(i, (also.match(/=\S+/g) || []).join(' ').replace(/=/g, ''), 1);
  };
  for (const [page, rows] of Object.entries(ROWS)) for (const { key } of leftRows(Object.keys(rows).map((k) => ({ key: k })))) add('row', page + '/' + key, rows[key][0], { page, row: key, words: typeof rows[key][1] === 'string' ? rows[key][1] : '' });
  for (const [id, p] of Object.entries(PLACES)) add('place', id, p[0], { p });
  for (const [id, a] of Object.entries(ACTIONS)) add('act', id, a[0], { a });
  // what means the same: a line that knows one word of a group is found by the others
  const groups = langs.flatMap((l) => l.same || []).map((text) => ({ all: split(text), leads: new Set(split(text.replace(/\S+\?/g, ''))) }));
  const byStem = new Map();
  const index = (e) => { const l = byStem.get(e.s); if (l) l.push(e); else byStem.set(e.s, [e]); };
  groups.forEach((g, i) => { for (const w of g.all) if (w.includes('_')) phrases.push({ stems: w.split('_').map(stem), group: i }), word(w.replace(/_/g, '')).groups.add(i); else word(w).groups.add(i); });
  words.forEach(index);
  const lead = groups.map((g, i) => {
    const m = new Map(), put = (line, v) => m.set(line, Math.max(m.get(line) || 0, v));
    for (const w of g.leads) if (!w.includes('_')) for (const e of byStem.get(stem(w)) || []) e.lines.forEach((v, line) => put(line, v * 0.8));
    for (const p of phrases) if (p.line != null && g.leads.has(p.text)) put(p.line, p.worth * 0.8);
    return m;
  });
  words.forEach((e) => byStem.get(e.s).forEach((x) => x.groups.forEach((g) => e.groups.add(g))));
  const ears = new Map();
  for (const e of words.values()) { const k = ear(e.w); if (k.length > 2 && !filler.has(e.w)) { const l = ears.get(k); if (l) l.push(e); else ears.set(k, [e]); } }
  dict = { lines, words, byStem, phrases: [...phrases.filter((p) => p.group != null), ...phrases.filter((p) => p.group == null)], lead, ears, list: [...words.values()], filler, talk: stems('talk'), weak: new Set([...stems('weak')].map(stem)), stem, seen: new Map() };
  dictOf = lang();
  return dict;
}

// ---- one typed word

let titled = null, titledOf = null;
/** The words of the titles in the library: "hades" is no slip of "hides". */
function titles() {
  if (titledOf !== state.games) { titledOf = state.games; titled = new Set(state.games.flatMap((g) => split(g.title))); b0(); }
  return titled;
}
const b0 = () => { if (dict) dict.seen.clear(); };

/** How many slips a word may have: a short one is another word at once. */
const slips = (n) => (n < 5 ? 0 : n < 8 ? 1 : 2);
const swapped = (a, b) => a.length === 4 && b.length === 4 && a !== b && within(a, b, 1) && [...a].sort().join() === [...b].sort().join();

/** The words of the book a typed one may be: [entry, how sure]. `open`: it is the last one and may be unfinished. */
function plainly(b, w, open) {
  const out = [], s = b.stem(w), exact = b.words.get(w);
  if (exact) out.push([exact, 1]);
  if (w.length > 2) for (const e of b.byStem.get(s) || []) if (e !== exact) out.push([e, 0.9]);
  if (CJK.test(w)) { for (const e of b.list) if (e !== exact && (e.w.includes(w) || (e.w.length > 1 && w.includes(e.w)))) out.push([e, 0.8]); return out; }
  const loose = !out.length;   // a word that is known needs no guessing: "working" is not "workshop"
  for (const e of b.list) if (e !== exact && e.s !== s && ((open && w.length > 2 && e.w.startsWith(w)) || (loose && s.length > 3 && e.w.startsWith(s)) || (loose && e.s.length > 3 && w.startsWith(e.s) && w.length - e.s.length < 5))) out.push([e, open && e.w.startsWith(w) ? 0.8 : 0.7]);
  // "потише", "побольше": a little more of the same
  if (!out.length && /^по.{4,}(?:е|ше|ей)$/.test(w)) return plainly(b, w.slice(2), false).map(([e, v]) => [e, v * 0.95]);
  return out;
}
function slipped(b, w, open) {
  const k = ear(w), out = [];
  let least = 3;
  for (const e of b.list) {
    if (e.w[0] !== w[0] && !(w.length > 6 && e.w[1] === w[1]) && e.w[0] !== w[1]) continue;
    if (swapped(w, e.w)) { least = Math.min(least, 1); out.push([e, 1]); continue; }
    const max = Math.min(slips(Math.min(w.length, e.w.length + 1)), least);
    if (!max) continue;
    let d = 1;
    for (; d <= max; d++) if (within(w, e.w, d) || (open && w.length > 5 && e.w.length > w.length && within(w, e.w.slice(0, w.length), d))) break;
    if (d <= max) { least = d; out.push([e, d]); }
  }
  const near = out.filter(([, d]) => d === least).map(([e, d]) => [e, 0.85 - 0.1 * d]);
  // by ear with a slip: "дуалшок" and "dualshock", "иксбох"
  if (!near.length && k.length > 5) for (const [x, l] of b.ears) if (x[0] === k[0] && x.length > 4 && within(k, x, 1) && bones(k).length > 2) near.push(...l.map((e) => [e, 0.7]));
  // slang makes its own endings: "скидосы", "темка"
  if (!near.length && CYR.test(w)) for (const e of b.list) { let n = 0; while (n < w.length && w[n] === e.w[n]) n++; if (n > 3 && w.length - n < 4 && e.w.length - n < 4) near.push([e, 0.65]); }
  return near;
}
function meaning(b, w, open) {
  const id = w + (open ? '…' : '');
  let m = b.seen.get(id);
  if (m) return m;
  let hits = plainly(b, w, open);
  if (w.length > 2) {
    if (!hits.length && w.length > 3) { const o = swapLayout(w); hits = /^[\p{L}\p{N}]+$/u.test(o) ? plainly(b, o, open).map(([e, v]) => [e, v * 0.95]) : []; }
    // the name itself in Latin letters, also when the Russian spelling is known: "стим" is "steam"
    if (hits.length && CYR.test(w)) for (const k of new Set([ear(w), ear(b.stem(w))])) if (k.length > 3) for (const e of b.ears.get(k) || []) if (!CYR.test(e.w) && [...e.lines.values()].includes(1)) hits.push([e, 0.9]);
    if (!hits.length) for (const k of new Set([ear(w), ear(b.stem(w))])) for (const e of b.ears.get(k) || []) if (!hits.some((x) => x[0] === e)) hits.push([e, 0.9]);
    if (!titles().has(w) && !hits.some(([, v]) => v > 0.7)) { const near = slipped(b, w, open); if (near.length) hits = near; }
  }
  // line -> how well this word speaks for it
  const lines = new Map(), put = (line, v) => { if (v > (lines.get(line) || 0)) lines.set(line, v); };
  for (const [e, v] of hits) {
    e.lines.forEach((worth, line) => put(line, worth * v));
    e.groups.forEach((g) => b.lead[g].forEach((worth, line) => put(line, worth * v)));
  }
  m = { w, s: b.stem(w), hits, lines, groups: new Set(hits.flatMap(([e, v]) => (v > 0.6 ? [...e.groups] : []))), sure: hits.reduce((x, [, v]) => Math.max(x, v), 0) };
  if (b.seen.size > 2000) b.seen.clear();
  b.seen.set(id, m);
  return m;
}

// ---- the whole of it

const ENOUGH = 0.36;   // of what was said, by weight or by the number of words, a row has to answer for

/** A row this system does not have, or not yet, leads to the page it would be on: "пригласить" to Friends while they are off. */
const instead = (b, l) => {
  for (let p = l.kind === 'row' ? l.page : null; p && !TOPS.includes(p); p = parentOf(p)) {
    const up = b.lines.find((x) => x.page === parentOf(p) && x.row === 'nav-' + p);
    if (up && there(up)) return up;
  }
  return null;
};
/** Whether one can get to a page: its row is on the page above it, and so on. */
const open = (page) => TOPS.includes(page) || (has(parentOf(page), 'nav-' + page) && open(parentOf(page)));
const there = (l) => (l.kind === 'row' ? has(l.page, l.row) && open(l.page) : l.kind === 'place' ? !l.p[2] || !!l.p[2]() : true);
/** The game the search was opened over: its page, or the one in focus. */
const currentGame = () => gameById(state.screen === 'page' ? state.pageId : state.screen === 'library' ? state.libFocusId : state.focusId);
const result = (l, g, named = false) => {
  if (l.kind === 'row') return { page: l.page, key: l.row, label: l.name, where: l.page === 'root' ? t('set.title') : wayTo(l.page) };
  if (l.kind === 'act') return { page: 'game:' + g.id, key: l.id, label: l.name, where: g.title, run: (at) => l.a[1](g, at), named };
  const [, go, , on] = l.p, where = t(on || 'hint.menu');
  return typeof go === 'function' ? { page: 'place', key: l.id, label: l.name, where, run: go } : { ...go, label: l.name, where };
};

/**
 * What was typed as places: [{ page, key, label, where, run?, named?, exact? }], the best first, at most `max`. What is left beside the words of an
 * action may name a game ("удалить hades"); without a name it is the game the search was opened over.
 */
export function findPlaces(query, max = 5) {
  const found = search(query, max);
  // the other layout has letters on the keys of "." and ",": the whole line once more ("dsrk.xbnm" is "выключить")
  return found.length || !/[\p{L}][,.;'[\]`]\S/u.test(query) ? found : search(swapLayout(query), max);
}
function search(query, max) {
  const b = book(), said = split(query).filter((w) => !/^\d+$/.test(w)), whole = said.join('');
  if (!said.length || (whole.length < 3 && !(CJK.test(whole) && whole.length > 1) && !/^(?:ии|ai|тв|tv|pc|пк)$/.test(whole))) return [];
  const stems = said.map(b.stem), open = !/\s$/.test(query);
  // expressions first: their words count as understood, also those that say nothing alone ("не", "get")
  const spoken = new Map(), spokenOf = new Map(), understood = new Set();
  // an expression of all rows by its own words ("не_работает"), one of a single row also by others that mean the same: "удалить_игру" is "get rid of a game"
  const meant = said.map((w, i) => (b.filler.has(w) ? new Set() : meaning(b, w, open && i === said.length - 1).groups)), groups = new Map();
  const kin = (w) => { for (const g of b.words.get(w).groups) { const i = meant.findIndex((m) => m.has(g)); if (i >= 0) return i; if (groups.has(g)) return groups.get(g); } return -1; };
  for (const p of b.phrases) {
    const at = p.stems.map((s, k) => { const i = stems.indexOf(s); return i < 0 && p.parts ? kin(p.parts[k]) : i; });
    if (at.includes(-1)) continue;
    at.forEach((i) => understood.add(i));
    const put = (line, v) => { spoken.set(line, Math.max(spoken.get(line) || 0, v)); spokenOf.set(line, Math.max(spokenOf.get(line) || 0, at.length)); };
    if (p.group != null) groups.set(p.group, at[0]);
    if (p.line != null) put(p.line, p.worth); else b.lead[p.group].forEach((v, line) => put(line, v * 0.9));
  }
  let q = said.map((w, i) => ({ i, m: null, w })).filter((x) => !b.filler.has(x.w));
  if (!q.length && !spoken.size) q = said.map((w, i) => ({ i, m: null, w }));
  for (const x of q) { x.m = meaning(b, x.w, open && x.i === said.length - 1); x.weak = b.weak.has(x.m.s); }
  q = q.filter((x) => x.w.length > 1 || CJK.test(x.w) || x.m.lines.size);
  const known = q.filter((x) => x.m.lines.size || understood.has(x.i)), strange = q.filter((x) => !known.includes(x) && !(x.m.sure >= 0.9 && x.m.groups.size));   // a word Hex knows and has no row for is no title
  if (!known.length && !spoken.size) return [];
  const plain = known.every((x) => x.weak);
  if (!spoken.size && plain && !b.lines.some((l) => l.core.length === 1 && l.own.length === said.length && l.core[0].s === known[0].m.s)) return [];
  for (const x of known) x.weight = x.m.lines.size ? (x.weak ? 0.1 : 1) / (1 + Math.log(x.m.lines.size)) : 0.35;
  const sum = known.reduce((a, x) => a + x.weight, 0) || 1;
  // words nobody here knows: the name of a game, unless the sentence is clear without them
  const clear = !strange.length || !known.every((x) => VERBS.has(x.w)) && trusted(known, strange, spoken, said.some((w) => b.talk.has(w)));
  const g = currentGame(), hits = [], named = new Map();
  const gamesOf = (text) => { if (!named.has(text)) named.set(text, text.length < 2 ? [] : searchGames(text).slice(0, 2)); return named.get(text); };
  const last = q[q.length - 1], lone = q.length === 1;
  b.lines.forEach((l, i) => {
    const phrase = spoken.get(i) || 0, fit = known.map((x) => x.m.lines.get(i) || 0), n = fit.filter(Boolean).length;
    if (!phrase && (!n || (plain && spoken.size))) return;
    const covered = known.reduce((a, x, k) => a + Math.max(fit[k], understood.has(x.i) ? phrase : 0) * x.weight, 0) / sum;
    const share = 0.9 * known.reduce((a, x, k) => a + Math.max(fit[k], understood.has(x.i) ? phrase : 0), 0) / (known.length || 1);
    const all = plain ? n === known.length : known.every((x, k) => x.weak || fit[k] || (phrase && understood.has(x.i)));
    const second = lone && (l.second.has(q[0].m.s) || q[0].m.hits.some(([e, v]) => v > 0.8 && l.second.has(e.s)));
    const names = (w, x) => w.w === x.w || w.s === x.m.s || (x === last && open && x.w.length > 2 && w.w.startsWith(x.w)) || x.m.hits.some(([e, v]) => v > 0.6 && e.s === w.s);
    const starts = second || (q.length <= l.own.length && q.every((x, k) => names(l.own[k], x)));
    const rank = (starts ? (l.kind === 'place' ? 0.33 : 0.3) : 0) + (all ? 0.2 : 0) + (phrase ? 0.15 + 0.05 * spokenOf.get(i) : 0) + (!plain && known.some((x, k) => x.weak && fit[k]) ? 0.15 : 0)
      + 0.3 * (second ? 1 : l.core.reduce((a, w) => a + (q.some((x) => names(w, x)) ? 1 : 0), 0) / (l.core.length || 1));
    // what was typed is its name, or a word of it
    const exact = q.every((x) => l.second.has(x.m.s) || l.core.some((w) => w.s === x.m.s));
    if (l.kind !== 'act') { if (!clear || Math.max(covered, share) <= ENOUGH) return; const at = there(l) ? l : isChild() ? null : instead(b, l); if (at) hits.push({ score: covered + rank + (at !== l ? -0.3 : l.kind === 'place' || l.row?.startsWith('nav-') ? 0.03 : 0), make: () => ({ ...result(at), exact: exact && at === l }) }); return; }
    if (isChild() && !l.a) return;
    const rest = q.filter((x) => !x.weak && !x.m.lines.get(i) && !(phrase && understood.has(x.i)));
    if (!rest.length || (clear && covered > 0.6)) { if (g && l.a[2](g)) hits.push({ act: true, score: covered + rank - 0.12, make: () => result(l, g) }); }
    if (!rest.length || q.length < 2) return;
    // the name of a game is worth more than any setting that knows only the other word
    for (const x of gamesOf(rest.map((y) => y.w).join(' '))) if (l.a[2](x)) hits.push({ act: true, named: true, score: 10 * (covered + 0.1 * n), make: () => result(l, x, true) });
  });
  if (!hits.length) return [];
  hits.sort((x, y) => y.score - x.score);
  const seen = new Set();
  return hits.filter((x) => x.score > hits[0].score * (x.act ? 0.8 : 0.5)).map((x) => x.make()).filter((r) => { const k = r.page + '/' + r.key; return !seen.has(k) && seen.add(k); }).slice(0, max);
}

const DOING = /(?:ть|ться|тся|л|ла|ли|ите|йте)$/;   // titles are nouns, sentences have verbs
const ACTS = /(?:ть|ться|тся|[аяеи]л[аи]?|[аяуюе]ет|ют|ит|ите|йте)$/;
/** Whether a sentence is clear in spite of words nobody here knows. */
function trusted(known, strange, spoken, talk) {
  if (spoken.size) return strange.length <= 2;
  const strong = known.filter((x) => !x.weak && x.m.sure >= 0.7), latin = strange.filter((x) => !CYR.test(x.w)).length;
  if (!strong.length) return false;
  if (talk && strange.length <= 2 && strong.some((x) => x.m.sure >= 0.9 && [...x.m.lines.values()].some((v) => v >= 0.8))) return true;
  if (!latin && strange.length < 3 && strange.every((x) => ACTS.test(x.w)) && strong.some((x) => x.m.sure >= 0.9)) return true;
  if (latin) return strong.length >= 2 && strong.length > strange.length;
  return strong.length > strange.length || (strong.length === strange.length && strong.some((x) => x.m.sure >= 0.9 && (DOING.test(x.w) || [...x.m.lines.values()].some((v) => v >= 0.9))));
}
