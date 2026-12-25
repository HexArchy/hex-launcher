import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { app } from './helpers/dom.mjs';
import { setLang } from '../../crates/hex-app/ui/js/i18n.js';
import { releaseWords, releaseRank } from '../../crates/hex-app/ui/js/parts/release.js';

const now = new Date(2026, 11, 24, 12).getTime(), DAY = 86400;
const at = (days, releaseBy = 'day') => ({ comingSoon: true, releaseAt: now / 1000 + days * DAY, releaseBy });
const utc = (y, m, d, releaseBy) => ({ comingSoon: true, releaseAt: Date.UTC(y, m - 1, d, 8) / 1000, releaseBy });

test('a release date in words, both languages', () => {
  const both = (item, ru, en) => { setLang('ru'); assert.equal(releaseWords(item, now), ru); setLang('en'); assert.equal(releaseWords(item, now), en); };
  both(at(0.1), 'сегодня', 'today');
  both(at(1), 'завтра', 'tomorrow');
  both(at(2), 'через 2 дня', 'in 2 days');
  both(at(12), 'через 12 дней', 'in 12 days');
  both(at(21), 'через 21 день', 'in 21 days');
  both(at(78), '12 марта 2027', 'March 12, 2027');
  both(utc(2027, 12, 31, 'year'), 'в 2027 году', 'in 2027');
  both(utc(2027, 6, 30, 'quarter'), 'в 2 квартале 2027', 'in Q2 2027');
  both(utc(2027, 5, 31, 'month'), 'в мае 2027', 'in May 2027');
});

test('no date, or one that has passed, has no words', () => {
  assert.equal(releaseWords({ comingSoon: true, releaseAt: null }, now), null);
  assert.equal(releaseWords(at(-2), now), null);
  assert.equal(releaseWords(null, now), null);
});

test('the nearest release leads, games without a date follow, then what is out', () => {
  const list = [{ n: 'out', comingSoon: false, releaseAt: 5 }, { n: 'someday', comingSoon: true, releaseAt: null }, { n: 'late', ...at(300, 'year') }, { n: 'soon', ...at(3) }, { n: 'overdue', ...at(-3) }];
  list.sort((a, b) => { const x = releaseRank(a, now), y = releaseRank(b, now); return x === y ? 0 : x - y; });
  assert.deepEqual(list.map((x) => x.n), ['soon', 'late', 'someday', 'overdue', 'out']);
});

const DAYS = (n) => now / 1000 - n * DAY;

test('what is new since the last start, and where the player stopped', async () => {
  const { sinceLast } = await import('../../crates/hex-app/ui/js/parts/leftoff.js');
  const posts = [4, 60, 110].map((d) => ({ at: DAYS(d) }));
  assert.deepEqual(sinceLast(posts, DAYS(90)), { n: 2, here: 2 });
  assert.deepEqual(sinceLast(posts, DAYS(1)), { n: 0, here: null });
  assert.deepEqual(sinceLast(posts, DAYS(200)), { n: 3, here: null }, 'older than all of them: there is no place to mark');
  assert.deepEqual(sinceLast(posts, null), { n: 0, here: null }, 'never played');
});

test('"Where you left off" needs two things, and shows the latest', async () => {
  const { leftParts } = await import('../../crates/hex-app/ui/js/parts/leftoff.js');
  const sess = { sessions: [{ start: DAYS(29), secs: 20 }, { start: DAYS(30), secs: 4800 }] }, shot = (n) => ({ path: String(n) });
  const tro = { items: [{ id: 'a', unlocked: true, at: 5 }, { id: 'b', unlocked: false }, { id: 'c', unlocked: true, at: 9 }, { id: 'd', unlocked: true, at: 7 }, { id: 'e', unlocked: true, at: null }] };
  assert.equal(leftParts({}), null);
  assert.equal(leftParts({ sess, note: '  ', shots: { items: [] }, tro: null }), null);
  const p = leftParts({ sess, note: ' boss ', shots: { items: [1, 2, 3, 4].map(shot) }, tro });
  assert.equal(p.session.secs, 4800, 'a start of seconds is no session');
  assert.deepEqual([p.note, p.shots.length, p.trophies.map((x) => x.id).join('')], ['boss', 3, 'cd']);
});

test('a post without its text is read when it is opened, once, and never fills another one', async () => {
  setLang('en');
  const x = (globalThis.hexNotes = { asked: [], opened: [] });
  const STUBS = {
    'ipc.js': 'export const api = { getGamePost: (...a) => new Promise((ok, no) => globalThis.hexNotes.asked.push({ a, ok, no })) }; export const imgUrl = (u) => u || "";',
    'art.js': 'export const heroSrc = () => "", devW = () => 1;', 'shop.js': 'export const openExternal = (u) => globalThis.hexNotes.opened.push(u);',
  };
  registerHooks({
    resolve: (spec, c, next) => {
      const stub = /views\/patchnotes\.js$/.test(c.parentURL || '') && STUBS[spec.split('/').pop()];
      return stub ? { url: 'data:text/javascript,' + encodeURIComponent(stub), shortCircuit: true } : next(spec, c);
    },
  });
  Object.getPrototypeOf(app).animate = () => ({ cancel() {}, finished: Promise.resolve() });
  const { mountPatchNotes, openPatchNotes } = await import('../../crates/hex-app/ui/js/views/patchnotes.js');
  const root = document.createElement('div'), wait = () => new Promise((r) => setTimeout(r, 5));
  app.append(root);
  const view = mountPatchNotes(root), text = () => root.querySelector('.pn-post').textContent, web = () => root.querySelector('.pn-end').querySelector('.cbtn');
  const riot = (id, more) => ({ id, at: DAYS(+id), title: 'Patch ' + id, lead: 'Lead ' + id, blocks: more ? [] : [{ k: 'p', t: 'Text ' + id }], cut: false, more, from: 'riot', url: 'https://playvalorant.com/' + id });
  const posts = [riot('1', false), riot('2', true), riot('3', true)];
  openPatchNotes('riot:valorant.live', posts);
  await wait();
  assert.ok(text().includes('Text 1') && !text().includes('Steam'), text());
  assert.deepEqual([x.asked.length, web().textContent], [0, 'Open on the game\'s site']);
  // the link is in view, as below a short text
  const { set } = await import('../../crates/hex-app/ui/js/state.js');
  for (const el of [web(), root.querySelector('.pn-scroll')]) el.getBoundingClientRect = () => ({ top: 10, bottom: 20, height: 10 });
  set({ input: 'pad' });
  view.command('first');
  const onLink = () => web().classList.contains('focus');
  assert.ok(onLink());
  view.command('right');
  assert.ok(text().includes('Patch 2') && text().includes('Lead 2'), 'the title and the first words at once');
  assert.ok(!onLink(), 'a second press must not open the browser while the text is on its way');
  view.command('right');
  view.command('left');
  view.command('right');
  assert.deepEqual(x.asked.map((q) => q.a), [['riot:valorant.live', '2', 'english'], ['riot:valorant.live', '3', 'english']], 'each once while it is on its way');
  x.asked[0].ok(riot('2', false));
  await wait();
  assert.ok(text().includes('Lead 3') && !text().includes('Text 2'), 'the answer for another post does not show');
  x.asked[1].no('offline');
  await wait();
  assert.ok(text().includes('Lead 3'), 'without an answer the first words stay');
  assert.ok(onLink(), 'and the link is what is left to press');
  web().click();
  assert.deepEqual(x.opened, ['https://playvalorant.com/3']);
  view.command('left');
  assert.ok(text().includes('Text 2') && x.asked.length === 2, 'what was read is there');
  view.command('right');
  assert.equal(x.asked.length, 3, 'and what failed is asked for again');
  x.asked[2].ok(riot('3', false));
  await wait();
  assert.ok(text().includes('Text 3') && !text().includes('Lead 3'));
  // a post of Steam still leads to Steam
  openPatchNotes('riot:valorant.live', posts);
  view.command('back');
  await wait();
  openPatchNotes('steam:1', [{ ...riot('1', false), from: 'steam', cut: true }]);
  await wait();
  assert.ok(web().textContent === 'Open in Steam' && text().includes('Steam page'), text());
});
