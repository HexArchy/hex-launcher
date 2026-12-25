// How well the search understands people: lists of wishes written down before they were tried (tests/js/wishes). The floors keep what was
// reached; the lists are a measure, not a word list: a miss is cured by a rule or a word that helps others too, never word by word.
// To see the misses: WISHES=1 node --test tests/js/searchwishes.test.mjs. The old way of finding: FIND=old.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { measure, list, find, nameOf, setLang, state } from './helpers/wishes.mjs';

const js = new URL('../../crates/hex-app/ui/js/', import.meta.url);
const { WORDS } = await import(new URL('searchwords.js', js));
const { ear, ready } = await import(new URL('searchfind.js', js));
const { stemOf } = await import(new URL('searchstem.js', js));

// stranger-b was never looked at while the rules were made
for (const [name, first, five] of [['fresh-eyes', 0.72, 0.85], ['five-people', 0.88, 0.95], ['stranger-a', 0.8, 0.9], ['stranger-b', 0.7, 0.82]]) {
  test(`wishes: ${name}`, () => {
    const r = measure(name);
    console.log(`# ${name}: ${r.first} first, ${r.five} among five, of ${r.all}`);
    if (process.env.WISHES) console.log(r.misses.join('\n'));
    assert.ok(r.first / r.all >= first && r.five / r.all >= five, `${r.first}, ${r.five} of ${r.all}\n` + r.misses.join('\n'));
  });
}

test('nothing is better than something unrelated', () => {
  for (const [q, , en] of list('nothing')) { setLang(en ? 'en' : 'ru'); assert.deepEqual(find(q).map(nameOf), [], q); }
});

test('by ear, by stem, in the other layout, with a slip', () => {
  for (const [a, b] of [['стим', 'steam'], ['дуалсенс', 'dualsense'], ['юбисофт', 'ubisoft']]) assert.equal(ear(a), ear(b), a);
  for (const [a, b] of [['обложку', 'обложками'], ['скачивается', 'скачивать'], ['covers', 'cover'], ['crashing', 'crashes']]) assert.equal(stemOf(a), stemOf(b), a);
  setLang('ru');
  for (const [q, to] of [['pfuheprb', 'place/downloads'], ['dsrk.xbnm rjvgm.nth', 'place/shutdown'], ['zagruzki', 'place/downloads']]) assert.ok(find(q).map(nameOf).includes(to), `${q}: ${find(q).map(nameOf)}`);
});

test('a key press stays far below a frame', () => {
  const games = state.games;
  state.games = Array.from({ length: 5000 }, (_, i) => ({ ...games[i % games.length], id: 'x' + i, title: games[i % games.length].title + ' ' + i }));
  setLang('ru'); find('диск');
  const took = [];
  for (const q of ['игра не запускается', 'поменять крестик и нолик', 'dualsence', 'удалить hades']) for (let i = 1; i <= q.length; i++) { const at = performance.now(); find(q.slice(0, i)); took.push(performance.now() - at); }
  state.games = games;
  took.sort((a, b) => a - b);
  assert.ok(took[took.length >> 1] < 8, `median ${took[took.length >> 1]} ms`);   // about 0.2 ms; the room is for a busy PC
});

test('a line of hostile text costs no time', () => {
  const from = process.cpuUsage();   // not the clock on the wall: that also counts what else the PC does
  for (const q of ['а'.repeat(5000), 'x'.repeat(5000), 'не '.repeat(2000), '_'.repeat(3000), '((((.*+'.repeat(500)]) assert.ok(find(q).length <= 5);
  const took = process.cpuUsage(from).user / 1000;
  assert.ok(took < 2000, `${took} ms`);
});

test('every language has its file of everyday words, all of one shape', async () => {
  const files = readdirSync(new URL('searchlang/', js)), langs = readdirSync(new URL('lang/', js)).filter((f) => f.endsWith('.js'));
  assert.deepEqual(langs.filter((f) => !files.includes(f)), []);
  for (const f of files) {
    const l = (await import(new URL('searchlang/' + f, js))).default;
    assert.ok(Array.isArray(l.same) && l.same.every((s) => typeof s === 'string') && typeof l.filler === 'string' && typeof l.weak === 'string' && typeof l.talk === 'string', f);
    assert.deepEqual(Object.keys(l.places || {}).filter((k) => !(k in WORDS)), [], f);
  }
  await setLang('de'); await ready();
  assert.ok(find('trophies').length, 'English words find in every language');
  setLang('ru');
});
