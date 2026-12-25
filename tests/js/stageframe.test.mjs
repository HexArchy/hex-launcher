// The launch screen on a page that is not drawn. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { frame, preText } = await import('../../crates/hex-app/ui/js/parts/stage.js');
const { setLang } = await import('../../crates/hex-app/ui/js/i18n.js');

/** Whether `p` is through by now, on a clock that stands still. */
const through = async (p) => { let yes = false; p.then(() => { yes = true; }); for (let i = 0; i < 20; i++) await null; return yes; };

test('a hidden page gets no frames, and the return from a game ends all the same', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  globalThis.requestAnimationFrame = () => 0;
  const p = frame();
  assert.equal(await through(p), false);
  t.mock.timers.tick(250);
  assert.ok(await through(p));
});

test('a page that is drawn goes on with the frame', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  globalThis.requestAnimationFrame = (fn) => queueMicrotask(fn);
  assert.ok(await through(frame()));
});

test('a window that grows is measured when it covers the screen, also when the page hears of it before the answer', async (t) => {
  const { grown } = await import('../../crates/hex-app/ui/js/parts/stage.js');
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const heard = new Set(), resize = () => [...heard].forEach((f) => f()), after = (ms) => t.mock.timers.tick(ms);
  globalThis.addEventListener = (k, f) => { if (k === 'resize') heard.add(f); };
  globalThis.removeEventListener = (k, f) => heard.delete(f);
  globalThis.screen = { width: 1920, height: 1080 };
  const size = (w, h) => { globalThis.innerWidth = w; globalThis.innerHeight = h; };
  // the size comes, the answer never does
  size(1280, 720);
  const first = grown(new Promise(() => {}));
  assert.equal(await through(first), false);
  size(1920, 1080); resize();
  assert.ok(await through(first));
  assert.equal(heard.size, 0, 'the listener is gone');
  // the size fits already
  assert.ok(await through(grown(new Promise(() => {}))));
  // a bar stays: the size that came is the one
  size(1280, 720);
  const bar = grown(Promise.resolve());
  await through(bar);
  after(20); size(1920, 1040); resize(); after(99);
  assert.equal(await through(bar), false);
  after(1);
  assert.ok(await through(bar));
  // no window at all: 400 ms like before
  size(1280, 720);
  const none = grown(Promise.resolve());
  await through(none);
  after(399);
  assert.equal(await through(none), false);
  after(1);
  assert.ok(await through(none));
});

test('a client that only opened the page: the screen says which button to press', () => {
  setLang('ru');
  assert.equal(preText('play', 'battlenet'), 'Нажмите «Играть» в Battle.net');
  setLang('en');
  assert.equal(preText('play', 'battlenet'), 'Press Play in Battle.net');
  assert.notEqual(preText('store', 'battlenet'), preText('play', 'battlenet'));
  assert.notEqual(preText('signIn', 'battlenet'), preText('play', 'battlenet'));
});

test('after Back on the launch screen the next button ends the way back and is for the screen under it; after a game nothing is passed on', async () => {
  const { openStage, stageCommand, endReturn, isStageOpen, leave } = await import('../../crates/hex-app/ui/js/parts/stage.js');
  const proto = Object.getPrototypeOf(document.body);
  Object.assign(proto, { animate: () => ({ finished: new Promise(() => {}), cancel() {}, pause() {}, play() {} }), getAnimations: () => [], cloneNode() { return this; } });
  globalThis.getComputedStyle = () => ({ getPropertyValue: () => '', opacity: '1', transform: 'none', filter: 'none' });
  globalThis.requestAnimationFrame = (f) => setTimeout(f, 0);
  const { setInterval: every } = globalThis;
  globalThis.setInterval = (...a) => every(...a).unref();
  const wait = (ms) => new Promise((r) => { setTimeout(r, ms); }), g = { id: 'steam:1', title: 'One', source: 'steam' };
  const bg = document.createElement('i');
  bg.attrs.id = 'bg';
  document.body.append(bg);
  // the picture and the frames before it take as long as they take
  const opened = async () => { openStage(g); for (let i = 0; i < 2000 && !document.querySelector('.stage-title'); i++) await wait(5); assert.ok(document.querySelector('.stage-title') && isStageOpen()); };
  await opened();
  assert.equal(endReturn('menu'), false, 'while the game starts everything stays here');
  stageCommand('back');
  await wait(50);
  assert.ok(isStageOpen());
  assert.equal(endReturn('menu'), false, 'not used up: the screen under it gets it');
  assert.equal(isStageOpen(), false);
  await opened();
  stageCommand('back');
  await wait(50);
  assert.equal(endReturn('back'), true, 'a second Back only ends it');
  assert.equal(isStageOpen(), false);
  await opened();
  leave('cancel');   // not the user's Back
  await wait(50);
  assert.equal(endReturn('accept'), false);
  assert.ok(isStageOpen());
});
