// The first letters of a list in the order by name: where the next one begins (views/library.js). No DOM here.
// A letter is what the order itself takes for one (É stands with E), so the titles of a letter always stand together. Digits and signs are one
// group. Kana go by the rows of the syllabary, Korean by the first consonant, Chinese by the first letter of the reading; other ideographs are one group.

const KANA = [...'あかさたなはまやらわ'];
const CONSONANTS = [...'ㄱㄱㄴㄷㄷㄹㅁㅂㅂㅅㅅㅇㅈㅈㅊㅋㅌㅍㅎ'];   // the doubled ones stand right behind the plain ones
const HANGUL = [...'가나다라마바사아자차카타파하'];
/** The first character of each reading, in the order of pinyin (no reading begins with i, u or v). */
const PINYIN = [...'阿八嚓哒妸发旮哈讥咔垃痳拏噢妑七呥扨它穵夕丫帀'], READING = [...'ABCDEFGHJKLMNOPQRSTWXYZ'];
const LATIN = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
export const SIGNS = '#', IDEOGRAPHS = '漢';

/** The letter of a title: `{ key, show }`. Titles with the same key belong together, `show` is what the eye gets. `cmp` compares as the list does. */
export function letterOf(title, cmp, lang) {
  const c = [...String(title).normalize('NFKC')][0] || '';
  const one = (key, show) => ({ key, show });
  if (/[\p{sc=Hira}\p{sc=Kana}]/u.test(c)) {
    let row = 0;
    while (row + 1 < KANA.length && cmp(KANA[row + 1], c) <= 0) row++;
    return one('k' + row, KANA[row]);
  }
  if (c >= '가' && c <= '힣') { const s = CONSONANTS[Math.floor((c.charCodeAt(0) - 0xac00) / 588)]; return one('h' + s, s); }
  if (/\p{sc=Han}/u.test(c)) {
    if (/^ko/.test(lang)) return letterOf(HANGUL.findLast((x) => cmp(x, c) <= 0) || HANGUL[0], cmp, lang);   // in Korean they stand by their reading
    if (!/^zh/.test(lang)) return one('i', IDEOGRAPHS);
    let i = 0;
    while (i + 1 < PINYIN.length && cmp(PINYIN[i + 1], c) <= 0) i++;
    return one('p' + READING[i], READING[i]);
  }
  if (!/\p{L}/u.test(c)) return one(SIGNS, SIGNS);
  if (/\p{sc=Latn}/u.test(c)) {
    // Æ and Œ stand among the A and the O; the Polish Ł has a place of its own behind the L
    let i = 0;
    while (i + 1 < LATIN.length && cmp(LATIN[i + 1], c) <= 0) i++;
    if (cmp(c, LATIN[i] + 'zzz') <= 0) return one(LATIN[i], LATIN[i]);
  }
  const plain = c.normalize('NFD')[0], up = [...(cmp(plain, c) === 0 ? plain : c).toLocaleUpperCase(lang)][0];
  return one(up, up);
}

/** Where a jump from `i` ends: forward the first title of the next letter, back the start of this letter or, from there, of the one before.
 *  `letter(i)` gives the key of a title. At the end of the list it is the last title. */
export function jump(n, i, dir, letter) {
  if (!n) return 0;
  const here = letter(i);
  if (dir > 0) {
    let k = i;
    while (k < n && letter(k) === here) k++;
    return Math.min(k, n - 1);
  }
  let k = i;
  if (k > 0 && letter(k - 1) !== here) k--;
  const mine = letter(k);
  while (k > 0 && letter(k - 1) === mine) k--;
  return k;
}
