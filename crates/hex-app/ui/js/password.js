// How easy a password is to guess, in one word. A help while typing, never a rule: only its length counts, and that it is not one of those everybody tries first.

/** What people take most (the head of every published list). Digits and signs around them change nothing. */
const COMMON = new Set(('password passwort motdepasse contrasena senha haslo parola sifre пароль qwerty qwertyuiop qwertz azerty asdfgh asdfghjkl zxcvbn zxcvbnm йцукен йцукенгшщзхъ фывапролдж ' +
  'abc abcd abcdef abcdefgh letmein welcome admin administrator iloveyou ilove monkey dragon master football baseball basketball superman batman sunshine princess shadow ' +
  'michael jordan charlie jennifer whatever trustno starwars pokemon minecraft fortnite roblox steam computer internet samsung google login hello secret changeme default ' +
  'любовь привет наташа максим qazwsx qazwsxedc qweasd qweasdzxc passw p@ssw p@ssword pa$$word hexlauncher').split(' '));
const RUNS = ['01234567890123456789', '1q2w3e4r5t6y7u8i9o0p', 'abcdefghijklmnopqrstuvwxyz', 'qwertyuiopasdfghjklzxcvbnm', 'йцукенгшщзхъфывапролджэячсмитьбю', 'абвгдеёжзийклмнопрстуфхцчшщъыьэюя'];
const turned = (s) => [...s].reverse().join('');

function everyone(p) {
  const s = p.toLowerCase().replace(/\s+/g, ''), whole = /^(.+?)\1+$/u.exec(s), unit = whole ? whole[1] : s;
  if (new Set(s).size < 5 || whole && [...unit].length < 8) return true;
  const word = unit.replace(/^\P{L}+|\P{L}+$/gu, '');   // more than a year and a sign around it is something of one's own
  return COMMON.has(unit) || COMMON.has(word) && unit.length - word.length <= 6 || RUNS.some((r) => r.includes(unit) || turned(r).includes(unit));
}

/** '' (nothing typed), 'short' (under `min`), 'known', 'weak', 'good' or 'strong'. */
export function strength(p, min) {
  const n = [...p].length;
  if (!n) return '';
  if (n < min) return 'short';
  if (everyone(p)) return 'known';
  return n < 12 ? 'weak' : n < 16 ? 'good' : 'strong';
}
