// Library search: which titles a query means. Three steps, each used only as far as needed:
//   1. sure hits: the text itself, every word of it in any order, "gta5" / "cs2" initials, roman numerals ("dark souls 3"), glued words,
//      well-known short and Russian names;
//   2. nothing found: the same for the query as if typed in the other keyboard layout ("ызгащт" -> "spelunky");
//   3. few sure hits: close matches of both (typos, sounds: fuzzy.js).
// A title is taken apart once and remembered, so a key press at 5000 games is a walk over ready strings.
import { normalize } from './util.js';
import { translit, matcherFor, within } from './fuzzy.js';
import { cjkAlias, cjkMatcher, hangulKeys } from './searchcjk.js';

const EN = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`", RU = 'йцукенгшщзхъфывапролджэячсмитьбюё';
const SWAP = new Map([...EN].flatMap((c, i) => [[c, RU[i]], [RU[i], c]]).concat([['і', 's'], ['ї', ']'], ['є', "'"], ['ґ', '\\']]));   // and the four keys a Ukrainian keyboard has instead
/** The same keys in the other layout: "цшескук" <-> "witcrer". */
export const swapLayout = (s) => (/[\u3131-\u318e\uac00-\ud7a3]/.test(s) ? hangulKeys(s) : [...s.toLowerCase()].map((c) => SWAP.get(c) ?? c).join(''));

const ROMAN = { ii: '2', iii: '3', iv: '4', v: '5', vi: '6', vii: '7', viii: '8', ix: '9', x: '10', xi: '11', xii: '12', xiii: '13', xiv: '14', xv: '15', xvi: '16' };
const STOP = new Set(['the', 'a', 'an', 'of', 'and', 'in', 'to', 'for']);

// Names people type that no rule can derive from the title. The value is searched like a query.
const ALIAS = {
  ведьмак: 'witcher', дота: 'dota', контра: 'counter strike', кс: 'counter strike', ксго: 'counter strike', cs: 'counter strike', csgo: 'counter strike', 'контр страйк': 'counter strike',
  гта: 'grand theft auto', рдр: 'red dead redemption', вов: 'world of warcraft', лол: 'league of legends', 'лига легенд': 'league of legends', пубг: 'pubg', пабг: 'pubg',
  дум: 'doom', аид: 'hades', скайрим: 'skyrim', фоллаут: 'fallout', фолаут: 'fallout', фоллач: 'fallout', халфа: 'half life', 'халф лайф': 'half life', кибер: 'cyberpunk', киберпанк: 'cyberpunk',
  'одни из нас': 'last of us', 'бог войны': 'god of war', 'мир танков': 'world of tanks', танки: 'world of tanks', 'мир кораблей': 'world of warships', 'герои меча и магии': 'heroes of might and magic', герои: 'heroes',
  цивилизация: 'civilization', цива: 'civilization', 'обитель зла': 'resident evil', резидент: 'resident evil', 'ассасин': 'assassins creed', асасин: 'assassins creed', 'кредо ассасина': 'assassins creed',
  батла: 'battlefield', батлфилд: 'battlefield', колда: 'call of duty', 'кол оф дьюти': 'call of duty', 'смертельная битва': 'mortal kombat', мортал: 'mortal kombat', мк: 'mortal kombat',
  'элден ринг': 'elden ring', 'дарк соулс': 'dark souls', 'хогвартс': 'hogwarts legacy', 'принц персии': 'prince of persia', 'космические рейнджеры': 'space rangers', 'тихий холм': 'silent hill',
  майн: 'minecraft', овер: 'overwatch', 'врата балдура': 'baldurs gate', 'балдурс гейт': 'baldurs gate', балда: 'baldurs gate', старкрафт: 'starcraft', варкрафт: 'warcraft', метро: 'metro', мафия: 'mafia', симс: 'sims', форза: 'forza', раст: 'rust',
  роблокс: 'roblox', валик: 'valorant', 'ред дед': 'red dead', 'холлоу найт': 'hollow knight',
  // Ukrainian, where the name is another one than in Russian
  відьмак: 'witcher', кібер: 'cyberpunk', кіберпанк: 'cyberpunk', 'останні з нас': 'last of us', 'бог війни': 'god of war', 'світ танків': 'world of tanks', 'світ кораблів': 'world of warships', 'ліга легенд': 'league of legends',
  герої: 'heroes', 'герої меча і магії': 'heroes of might and magic', 'герої меча та магії': 'heroes of might and magic', цивілізація: 'civilization', 'оселя зла': 'resident evil', 'кредо асасина': 'assassins creed',
  'смертельна битва': 'mortal kombat', гогвортс: 'hogwarts legacy', гоґвортс: 'hogwarts legacy', 'принц персії': 'prince of persia', 'космічні рейнджери': 'space rangers', 'тихий пагорб': 'silent hill', 'брама балдура': 'baldurs gate', мафія: 'mafia',
};
const ALIASES = Object.entries(ALIAS).sort((a, b) => b[0].length - a[0].length);

const plain = (s) => normalize(s).replace(/ł/g, 'l').replace(/[™®©]/g, '').replace(/['’`´]/g, '').normalize('NFD').replace(/\p{M}/gu, '').normalize('NFC')
  .replace(/(^|[^\p{L}])((?:\p{L}\.){2,}\p{L}?)/gu, (_, a, b) => a + b.replace(/\./g, ''));   // S.T.A.L.K.E.R. is one word
/** Words in Latin letters; "gta5" is two. */
const words = (s) => translit(s).match(/[a-z]+|\d+/g) || [];
/** Spellings that sound alike get one form, so Cyrillic typed by ear matches. */
const fold = (w) => w.replace(/ck|c|q/g, 'k').replace(/w/g, 'v').replace(/x/g, 'ks').replace(/z/g, 's').replace(/(.)\1+/g, '$1');

/** Initials a title is known by: from its start and after ":" or " - ", with and without the small words. */
function initials(s) {
  const out = new Set(), starts = s.split(/:| [-–—] /);
  for (let i = 0; i < starts.length; i++) {
    const ws = words(starts.slice(i).join(' '));
    if (ws.length < 2) continue;
    // the number both ways: gta5 and gtav
    for (const num of [(w, k) => (k && ROMAN[w]) || (/\d/.test(w) ? w : w[0]), (w, k) => (k && ROMAN[w]) || /\d/.test(w) ? w : w[0]]) {
      out.add(ws.map(num).join(''));
      out.add(ws.map((w, k) => (STOP.has(w) ? '' : num(w, k))).join(''));
    }
  }
  return [...out].filter((x) => x.length > 1);
}

const cache = new Map();
function entry(title) {
  let e = cache.get(title);
  if (e) return e;
  if (cache.size > 20000) cache.clear();
  const p = plain(title), ws = words(p), nums = ws.map((w, i) => (i ? ROMAN[w] || w : w));
  e = { raw: normalize(title), ws, nums, folded: ws.map(fold), glued: nums.join(''), glued0: ws.join(''), ini: initials(p) };
  cache.set(title, e);
  return e;
}

/** A renamed game is found by both names. */
const names = (g) => (g.originalTitle ? [entry(g.title), entry(g.originalTitle)] : [entry(g.title)]);

function parse(text) {
  const p = plain(text), all = words(p), some = all.filter((w) => !STOP.has(w)), ws = some.length ? some : all;
  const nums = ws.map((w, i) => (i ? ROMAN[w] || w : w));
  return { raw: normalize(text.trim()), ws, nums, folded: /[а-яіїєґ]/.test(p) ? ws.map(fold) : null, glued: all.join(''), letters: /[a-z]/.test(all.join('')) };
}

const number = (q, e) => e.nums.some((t) => t === q || (t.length > 3 && t.startsWith(q)));
function hasWord(q, i, e) {
  const w = q.ws[i], n = q.nums[i];
  if (/^\d/.test(n)) return number(n, e) || (n !== w && e.ws.includes(w));
  if (e.ws.some((t) => t.startsWith(w))) return true;
  if (w.length > 2 && e.ini.some((a) => a.startsWith(w))) return true;   // "gta vice"
  return !!q.folded && q.folded[i].length > 2 && w.length > 3 && e.folded.some((t) => t.startsWith(q.folded[i]));
}
/** 0: no, 1: yes, 2: exactly its initials ("gtav" is V before Vice City). */
function sure(q, e) {
  if (!q.ws.length) return 0;
  if (q.glued.length > 2 && q.letters && e.ini.includes(q.glued)) return 2;
  if (q.ws.every((_, i) => hasWord(q, i, e))) return 1;
  if (!q.letters) return 0;
  if (q.glued.length > 3 && (e.glued.includes(q.glued) || e.glued0.includes(q.glued))) return 1;   // "rocketleague"
  // "gta5", "l4d2"; two letters must be all of it ("gw" is Guild Wars, not Guilty Whatever Something)
  return +(q.glued.length > 1 && e.ini.some((a) => (q.glued.length > 2 ? a.startsWith(q.glued) : a.replace(/\d+$/, '') === q.glued)));
}

/** The query with a well-known name replaced, or null. The last word may be unfinished from 4 letters on ("ведьм"); from 6 on one slip is allowed ("ведмак 3"). */
function alias(text) {
  const s = normalize(text).trim().replace(/[\s-]+/g, ' ');
  for (const [name, to] of ALIASES) {
    if (s === name || (s.length > 3 && name.startsWith(s))) return to;
    if (s.startsWith(name) && /^[\s\d]/.test(s.slice(name.length))) return to + ' ' + s.slice(name.length).trim();
  }
  const [, said, num] = /^(.*?)( \d+)?$/.exec(s), near = said.length > 5 && ALIASES.find(([name]) => name.length > 5 && within(said, name, 1));
  return near ? near[1] + (num || '') : null;
}

/** Takes titles apart ahead of the first key press, a slice at a time, so that typing never waits for it. */
export function warmTitles(games) {
  let i = 0;
  const step = () => {
    const end = performance.now() + 6;
    while (i < games.length && performance.now() < end) names(games[i++]);
    if (i < games.length) setTimeout(step, 16);
  };
  setTimeout(step, 0);
}

const ENOUGH = 8, CLOSE = 6;

/** Games whose title the query means, best first; within a step in the order of `cmp`. `sureOnly`: without those that only look or sound like it. */
export function searchTitles(query, games, cmp, sureOnly = false) {
  if (!query.trim()) return [];
  const find = (text) => {
    const q = parse(text), al = alias(text) || cjkAlias(q.raw), qa = al && parse(al), own = cjkMatcher(q.raw), steps = [[], [], []];
    for (const g of games) {
      const s = Math.max(...names(g).map((e) => (q.raw && (e.raw.includes(q.raw) || own?.(e.raw)) ? 3 : Math.max(sure(q, e), qa ? sure(qa, e) : 0))));
      if (s) steps[3 - s].push(g);
    }
    return steps.flatMap((l) => l.sort(cmp));
  };
  const other = swapLayout(query);
  let hits = find(query);
  if (!hits.length && query.trim().length > 2) hits = find(other);
  if (sureOnly || hits.length >= ENOUGH) return hits;
  const have = new Set(hits), close = [];
  for (const text of hits.length ? [query] : [query, other]) {
    const q = parse(text), nums = q.nums.filter((w) => /^\d/.test(w)), near = matcherFor(q.ws);
    const more = games.filter((g) => { if (have.has(g)) return false; return names(g).some((e) => nums.every((n) => number(n, e)) && near(e.ws)); }).sort(cmp);
    more.forEach((g) => have.add(g));
    close.push(...more);
  }
  return [...hits, ...close.slice(0, CLOSE)];
}
