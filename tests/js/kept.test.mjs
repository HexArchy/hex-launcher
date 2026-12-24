// The second visit to the trophies, the statistics and the drives: the last answer in the first frame, and never somebody else's. The real screens, with
// answers handed out by hand. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

// a module of the app that polls must not keep this file running
const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();

const UI = '../../crates/hex-app/ui/js/';
const { api } = await import(UI + 'ipc.js');
const { state, set } = await import(UI + 'state.js');
const { keeper } = await import(UI + 'parts/kept.js');
const { mountTrophies } = await import(UI + 'views/trophies.js');
const { mountStorage } = await import(UI + 'views/storage.js');

Object.getPrototypeOf(app).animate = () => ({ cancel() {} });
const wait = () => new Promise((r) => setTimeout(r, 5));
let answer = null;
api.trophiesOverview = () => new Promise((ok, no) => { answer = { ok, no }; });
const game = (id, percent = 50) => ({ gameId: id, title: 'T ' + id, unlocked: 1, total: 2, percent, platinum: false });
const told = (...games) => ({ available: true, publicGone: false, scanning: false, scanDone: 0, scanTotal: 0, earned: games.length, platinums: 0, totals: {}, recent: [], games });

const root = document.createElement('div');
app.append(root);
const screen = mountTrophies(root);
const rows = () => root.querySelectorAll('.stt-game');
const names = () => rows().map((r) => r.querySelector('.stt-gn').textContent);
const lit = () => root.querySelectorAll('.on').map((r) => r.textContent).join();
async function open() { set({ overlay: 'trophies' }); await wait(); }
async function close() { set({ overlay: null }); await wait(); }
async function visit(d) { await open(); answer.ok(d); await wait(); await close(); }

test('the second visit begins with the last answer, and an equal one changes nothing', async () => {
  await open();
  assert.equal(rows().length, 0, 'nothing is known yet');
  answer.ok(told(game('a'), game('b')));
  await wait(); await close();
  await open();
  assert.deepEqual(names(), ['T a', 'T b']);
  const stood = rows();
  answer.ok(told(game('a'), game('b')));
  await wait();
  assert.ok(rows().every((r, i) => r === stood[i]), 'not drawn again');
  await close();
});

test('the focus stays on its game when the answer differs', async () => {
  await open();
  screen.command('down');
  assert.match(lit(), /T b/);
  answer.ok(told(game('new', 90), game('a'), game('b')));
  await wait();
  assert.deepEqual(names(), ['T new', 'T a', 'T b']);
  assert.match(lit(), /T b/);
  await close();
});

test('a failed question leaves the last answer', async () => {
  await visit(told(game('a')));
  await open();
  const quiet = console.error; console.error = () => {};
  answer.no(new Error('no')); await wait();
  console.error = quiet;
  assert.deepEqual(names(), ['T a']);
  await close();
});

const others = {
  'another profile': () => set({ family: { profile: 'kid', child: true, hiddenLocked: false } }),
  'another account or a finished game': () => set({ trophyVer: state.trophyVer + 1 }),
  'a game hidden meanwhile': () => set({ games: [{ id: 'a', title: 'T a', hidden: true }] }),
};
for (const [what, change] of Object.entries(others)) {
  test(`nothing is shown again after: ${what}`, async () => {
    await visit(told(game('a')));
    change(); await wait();
    await open();
    assert.equal(rows().length, 0);
    answer.ok(told()); await wait(); await close();
  });
}

test('the drives are drawn again for another text, not for a few bytes', async () => {
  const GB = 1024 ** 3, place = document.createElement('div');
  place.hidden = true;
  app.append(place);
  mountStorage(place);
  let free = 400 * GB, tell = null;
  api.storageOverview = () => new Promise((ok) => { tell = () => ok({ measure: { state: 'idle' }, games: [], drives: [{ id: 'd1', name: 'D:', kind: 'fixed', ready: true, total: 1000 * GB, free, games: 0, count: 0 }] }); });
  /** The drive as it stands from the last visit, and after the answer. */
  const look = async () => {
    set({ overlay: 'storage' }); await wait();
    const drive = () => place.querySelectorAll('.dsk-drive').find((x) => !x.names.has('dsk-temp')), stood = drive();
    tell(); await wait();
    const now = drive();
    set({ overlay: null }); await wait();
    return { stood, now, same: stood === now };
  };
  assert.match((await look()).now.textContent, /400/);
  free -= 5 * 1024 ** 2;
  assert.ok((await look()).same, '5 MB less: the same picture');
  free -= 2 * GB;
  const third = await look();
  assert.ok(!third.same);
  assert.match(third.now.textContent, /398/);
});

test('an answer that was asked for by one profile is not kept for the next', () => {
  const k = keeper(), asked = k.mark();
  state.family = { profile: 'second' };
  k.put(asked, { secret: true });
  assert.equal(k.take(), null);
  k.put(k.mark(), { own: true });
  assert.deepEqual(k.take(), { own: true });
  state.family = { profile: 'third' };
  assert.equal(k.take(), null);
  state.family = { profile: 'second' };
  assert.equal(k.take(), null, 'it is gone for good');
});
