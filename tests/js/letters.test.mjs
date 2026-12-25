// The letter jump of the library: titles of one letter stand together in the order the list has, in every language.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';
import { letterOf, jump, SIGNS, IDEOGRAPHS } from '../../crates/hex-app/ui/js/letters.js';
import { sortTitle } from '../../crates/hex-app/ui/js/titlekey.js';

const { SORTS, cmpTitles, titlesLang } = await import('../../crates/hex-app/ui/js/state.js');

const LANGS = ['ru', 'de', 'es', 'fr', 'ja', 'ko', 'pl', 'pt-BR', 'tr', 'uk', 'zh-CN'];
const cmpOf = (l) => new Intl.Collator(l, { sensitivity: 'base', numeric: true }).compare;
const show = (title, l) => letterOf(title, cmpOf(l), l).show;
const TITLES = ['7 Days to Die', '20XX', '«Ведьмак»', '.hack', 'Ąnother', 'Ænima', 'Aeon', 'Azure', 'Baba', 'Ćma', 'Cuphead', 'Çöl', 'Doom', 'Éliza', 'Echo', 'Factorio', 'ＦＦ', 'Hades',
  'Inside', 'İstanbul', 'ırmak', 'Limbo', 'Łódź', 'Lzzz', 'Myst', 'Ñu', 'Nier', 'Œuvre', 'Okami', 'Øre', 'Öland', 'Ozymandia', 'Šest', 'Stray', 'ßtart', 'Şah', 'Übel', 'Undertale', 'Żubr', 'Zelda', 'Źle',
  'Ёлка', 'Елена', 'Єдність', 'Ігри', 'Їжак', 'Игра', 'Йод', 'Как', 'Ґанок', 'Герой', 'Эхо', 'Яма', 'Ωmega', 'あつまれ', 'アトリエ', 'ガンダム', 'かまいたち', 'ぱずる', 'ﾊﾞｲｵ', 'ファイナル', 'んん', 'を',
  '가나다', '까치', '나비', '한글', '배틀', '전설', '黑神话', '原神', '仁王', '三国', '阿尔法', '중국'];

for (const l of LANGS) test('letters stand together: ' + l, () => {
  const cmp = cmpOf(l), keys = [...TITLES].sort(cmp).map((x) => letterOf(x, cmp, l).key);
  const runs = keys.filter((k, i) => k !== keys[i - 1]);
  assert.equal(runs.length, new Set(runs).size, runs.join(' '));
});

test('what the eye gets', () => {
  assert.deepEqual(['7 Days', '.hack', 'Éliza', 'elden', 'Ænima', 'Ёлка', 'Йод', 'Łódź'].map((x) => show(x, 'ru')), [SIGNS, SIGNS, 'E', 'E', 'A', 'Е', 'Й', 'L']);
  assert.equal(show('Łódź', 'pl'), 'Ł');
  assert.deepEqual(['ガンダム', 'ファイナル', 'ん', '원신', '까치', '黑神话'].map((x) => show(x, 'ja')), ['か', 'は', 'わ', 'ㅇ', 'ㄱ', IDEOGRAPHS]);
  assert.deepEqual(['黑神话', '原神', '三国', '阿尔法'].map((x) => show(x, 'zh-CN')), ['H', 'Y', 'S', 'A']);
  assert.deepEqual(['', '   ', '\u{1F3AE} Game'].map((x) => show(x, 'ru')), [SIGNS, SIGNS, SIGNS]);
});

test('the jump', () => {
  const l = [...'##AAABCC'], to = (i, d) => jump(l.length, i, d, (k) => l[k]);
  assert.deepEqual([0, 1, 2, 4, 5, 6, 7].map((i) => to(i, 1)), [2, 2, 5, 5, 6, 7, 7], 'the next letter, at the end the last title');
  assert.deepEqual([7, 6, 5, 4, 3, 2, 1, 0].map((i) => to(i, -1)), [6, 5, 2, 2, 2, 0, 0, 0], 'the start of this letter, from there the one before');
  assert.equal(jump(0, 0, 1, () => ''), 0);
});

test('a leading English article does not count, and nothing else is taken away', () => {
  const same = ['A', 'The', 'A-Train', 'Among Us', 'Theatrhythm', 'Anno 1800', 'The ...', 'Die Siedler', 'Portal'];
  assert.deepEqual(same.map(sortTitle), same);
  assert.deepEqual(['The Witcher 3', 'A Way Out', 'an Elder Scrolls', 'THE  Forest', 'The 7th Guest'].map(sortTitle), ['Witcher 3', 'Way Out', 'Elder Scrolls', 'Forest', '7th Guest']);
});

test('the library stands in that order, and the letters of the jump with it', () => {
  const games = ['Zelda', 'The Forest', 'A Way Out', 'Forest', 'An Elder Scrolls', 'The 7th Guest', 'Among Us', 'Ведьмак', 'Vampyr'].map((title) => ({ title }));
  const list = games.sort(SORTS.name).map((g) => g.title);
  assert.deepEqual(list.filter((x) => x !== 'Ведьмак'), ['The 7th Guest', 'Among Us', 'An Elder Scrolls', 'Forest', 'The Forest', 'Vampyr', 'A Way Out', 'Zelda']);
  const keys = list.map((x) => letterOf(sortTitle(x), cmpTitles, titlesLang()).show), runs = keys.filter((k, i) => k !== keys[i - 1]);
  assert.equal(runs.length, new Set(runs).size, runs.join(' '));
  assert.equal(keys[list.indexOf('The 7th Guest')], SIGNS);
  assert.equal(keys[list.indexOf('A Way Out')], 'W');
});
