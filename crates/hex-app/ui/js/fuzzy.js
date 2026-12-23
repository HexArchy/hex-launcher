// Forgiving title match for search: a typo ("minecarft"), a missing letter or a title typed in Cyrillic ("майнкрафт",
// "валорант") still finds the game. Two cheap checks on top of the plain substring match:
//   * a sound skeleton: Cyrillic is transliterated, vowels and y/j/h/w dropped, look-alike consonants merged, doubles collapsed;
//   * per word, an edit distance of 1 (2 for long words), with swapped neighbours counting as one edit.
import { normalize } from './util.js';

const CYR = { а: 'a', б: 'b', в: 'v', г: 'g', д: 'd', е: 'e', ж: 'zh', з: 'z', и: 'i', й: 'j', к: 'k', л: 'l', м: 'm', н: 'n', о: 'o', п: 'p', р: 'r', с: 's', т: 't', у: 'u', ф: 'f', х: 'h', ц: 'ts', ч: 'ch', ш: 'sh', щ: 'sch', ъ: '', ы: 'y', ь: '', э: 'e', ю: 'u', я: 'a' };

const translit = (s) => s.replace(/[а-я]/g, (c) => CYR[c] ?? c);
const words = (s) => translit(normalize(s).normalize('NFD').replace(/\p{M}/gu, '')).split(/[^a-z0-9]+/).filter(Boolean);

/** Consonant skeleton of one word: "minecraft" and "майнкрафт" both give "mnkrft". */
export function skeleton(w) {
  return w.replace(/ph/g, 'f').replace(/ck|q|c/g, 'k').replace(/x/g, 'ks').replace(/z/g, 's')
    .replace(/[aeiouyjhw]/g, '').replace(/(.)\1+/g, '$1');
}
// A soft "c" (cyber, ace) is also tried as "s", so "сайбер" and "кибер" both find it.
const skeletons = (w) => [...new Set([skeleton(w), skeleton(w.replace(/c(?=[eiy])/g, 's'))])];

/** Damerau-Levenshtein (optimal string alignment) with an early exit above `max`. */
function within(a, b, max) {
  if (Math.abs(a.length - b.length) > max) return false;
  if (max === 0) return a === b;
  let pp = null, p = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const c = [i];
    let best = i;
    for (let j = 1; j <= b.length; j++) {
      let v = Math.min(p[j] + 1, c[j - 1] + 1, p[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (pp && i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) v = Math.min(v, pp[j - 2] + 1);
      c[j] = v; best = Math.min(best, v);
    }
    if (best > max) return false;
    pp = p; p = c;
  }
  return p[b.length] <= max;
}

const budget = (w) => (w.length >= 8 ? 2 : w.length >= 5 ? 1 : 0);
// A 4-letter word may only have two neighbours swapped, else "doom" would find "room".
const swapped = (a, b) => a.length === b.length && a.length >= 4 && [...a].filter((c, i) => c !== b[i]).length === 2 && [...a].sort().join('') === [...b].sort().join('') && within(a, b, 1);

/** The words of a title with their skeletons, for `fuzzyMatcher`. The skeletons are filled in on first use. */
export const titleWords = (title) => words(title).map((w) => ({ w, sk: null }));

/** A test for one query over `titleWords` lists, or null when the query has no word long enough to guess from.
 *  Every word of the query (3+ letters) matches the start of some word of the title, allowing a small slip. */
export function fuzzyMatcher(query) {
  const qs = words(query).filter((w) => w.length >= 3).map((q) => ({ q, sq: skeleton(q), max: budget(q) }));
  if (!qs.length) return null;
  return (ts) => qs.every(({ q, sq, max }) => ts.some((x) => {
    const t = x.w;
    if (t.startsWith(q)) return true;
    const pre = t.slice(0, q.length);
    if (within(q, t, max) || within(q, pre, max) || swapped(q, pre)) return true;
    // a short skeleton ("rust" -> rst would find "Resist") only counts for a 5+ letter word and only as an exact match ("апекс")
    if (sq.length < 3 || (sq.length === 3 && q.length < 5)) return false;
    // the start of a title word ("кибер" -> Cyberpunk); a slip in the skeleton only for longer ones ("стардью" must not find "Strike")
    // a missed consonant is fine from 4 on ("форнайт" -> frnt ~ frtnt), a different one only from 5 on
    return (x.sk || (x.sk = skeletons(t))).some((st) => st === sq || st.startsWith(sq) || (sq.length >= 4 && st.length === sq.length + 1 && within(sq, st, 1)) || (sq.length >= 5 && within(sq, st, 1)));
  }));
}
