// The last step of the library search (searchindex.js), a forgiving title match: a typo ("minecarft"), a missing letter or a title typed in Cyrillic ("майнкрафт",
// "валорант") still finds the game. Two cheap checks on top of the plain substring match:
//   * a sound skeleton: Cyrillic is transliterated, vowels and y/j/h/w dropped, look-alike consonants merged, doubles collapsed;
//   * per word, an edit distance of 1 (2 for long words), with swapped neighbours counting as one edit.

const CYR = { а: 'a', б: 'b', в: 'v', г: 'g', д: 'd', е: 'e', ж: 'zh', з: 'z', и: 'i', й: 'j', к: 'k', л: 'l', м: 'm', н: 'n', о: 'o', п: 'p', р: 'r', с: 's', т: 't', у: 'u', ф: 'f', х: 'h', ц: 'ts', ч: 'ch', ш: 'sh', щ: 'sch', ъ: '', ы: 'y', ь: '', э: 'e', ю: 'u', я: 'a', і: 'i', ї: 'i', є: 'e', ґ: 'g' };

export const translit = (s) => s.replace(/[а-яіїєґ]/g, (c) => CYR[c] ?? c);

/** Consonant skeleton of one word: "minecraft" and "майнкрафт" both give "mnkrft". */
export function skeleton(w) {
  return w.replace(/ph/g, 'f').replace(/ck|q|c/g, 'k').replace(/x/g, 'ks').replace(/z/g, 's')
    .replace(/[aeiouyjhw]/g, '').replace(/(.)\1+/g, '$1');
}
// A soft "c" (cyber, ace) is also tried as "s", so "сайбер" and "кибер" both find it.
const known = new Map();   // title word -> its skeletons, kept between key presses
function skeletons(w) {
  let s = known.get(w);
  if (!s) { if (known.size > 40000) known.clear(); known.set(w, s = [...new Set([skeleton(w), skeleton(w.replace(/c(?=[eiy])/g, 's'))])]); }
  return s;
}

let pp = [], p = [], c = [];   // the last three rows, kept: this runs for every word of every title
/** Damerau-Levenshtein (optimal string alignment) with an early exit above `max`. */
export function within(a, b, max) {
  const n = a.length, m = b.length;
  if (Math.abs(n - m) > max) return false;
  if (max === 0) return a === b;
  // every letter that `b` lacks costs an edit: most words end here
  let lacks = 0;
  for (let i = 0; i < n; i++) if (!b.includes(a[i]) && ++lacks > max) return false;
  for (let j = 0; j <= m; j++) p[j] = j;
  for (let i = 1; i <= n; i++) {
    const x = a.charCodeAt(i - 1), x1 = i > 1 ? a.charCodeAt(i - 2) : -1;
    let best = c[0] = i;
    for (let j = 1; j <= m; j++) {
      const y = b.charCodeAt(j - 1);
      let v = p[j - 1] + (x === y ? 0 : 1);
      if (p[j] + 1 < v) v = p[j] + 1;
      if (c[j - 1] + 1 < v) v = c[j - 1] + 1;
      if (j > 1 && x1 === y && x === b.charCodeAt(j - 2) && pp[j - 2] + 1 < v) v = pp[j - 2] + 1;
      c[j] = v;
      if (v < best) best = v;
    }
    if (best > max) return false;
    const free = pp; pp = p; p = c; c = free;
  }
  return p[m] <= max;
}

const budget = (w) => (w.length >= 8 ? 2 : w.length >= 5 ? 1 : 0);
// A 4-letter word may only have two neighbours swapped, else "doom" would find "room".
const swapped = (a, b) => a.length === b.length && a.length >= 4 && [...a].filter((c, i) => c !== b[i]).length === 2 && [...a].sort().join('') === [...b].sort().join('') && within(a, b, 1);

/** One query against many titles. Titles share most of their words, so the answer for a word is worked out once.
 *  Every word of the query (3+ letters) must match the start of some word of the title, allowing a small slip, or the words together sound like
 *  words of the title that stand side by side. Words are lower-case Latin (translit). */
export function matcherFor(query) {
  const qs = query.filter((w) => w.length >= 3).map((q) => ({ q, sq: skeleton(q), max: budget(q), seen: new Map() }));
  if (!qs.length) return () => false;
  const fits = ({ q, sq, max, seen }, t) => {
    let r = seen.get(t);
    if (r === undefined) seen.set(t, r = close(q, sq, max, t));
    return r;
  };
  const phrase = qs.length > 1 && qs.reduce((n, x) => n + x.sq.length, 0) >= 3;
  return (ts) => qs.every((x) => ts.some((t) => fits(x, t))) || (phrase && sideBySide(qs, ts, fits));
}

/** "рокет лига", "ред дед", "блэк мит": a word too short to be trusted alone ("лига" is only "lg") counts when it sounds exactly like the
 *  title word at that place, and all the others fit in the same order. */
function sideBySide(qs, ts, fits) {
  const long = ts.filter((t) => t.length >= 3);
  for (let i = 0; i + qs.length <= long.length; i++) if (qs.every((x, k) => sounds(x.sq, long[i + k]) || fits(x, long[i + k]))) return true;
  return false;
}
// "вейк", "вар": an English w is a "в" as often as it is silent
const sounds = (sq, t) => skeletons(t).includes(sq) || (t.includes('w') && skeleton(t.replace(/w/g, 'v')) === sq);

function close(q, sq, max, t) {
  if (t.startsWith(q)) return true;
  if (/^\d/.test(t)) return false;   // numbers are compared exactly, by the caller
  const pre = t.slice(0, q.length);
  if ((max && (within(q, t, max) || within(q, pre, max))) || swapped(q, pre)) return true;
  // a short skeleton ("rust" -> rst would find "Resist") only counts for a 5+ letter word and only as an exact match ("апекс")
  if (sq.length < 3 || (sq.length === 3 && q.length < 5)) return false;
  // the start of a title word ("кибер" -> Cyberpunk); a slip in the skeleton only for longer ones ("стардью" must not find "Strike")
  // a missed consonant is fine from 4 on ("форнайт" -> frnt ~ frtnt), a different one only from 5 on
  return skeletons(t).some((st) => st === sq || st.startsWith(sq) || (sq.length >= 4 && st.length === sq.length + 1 && within(sq, st, 1)) || (sq.length >= 5 && within(sq, st, 1)));
}
