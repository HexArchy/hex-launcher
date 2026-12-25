// The ways of a controller that js/input.js decides: a surplus Back on Home, Up held down. A fake pad on the small page of the helper. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => { const t = every(...a); t.unref(); return t; };
globalThis.requestAnimationFrame = (f) => setTimeout(() => f(performance.now()), 16);
const Node = Object.getPrototypeOf(app);
Object.assign(Node, { animate: () => ({ cancel() {} }), after() {}, scrollIntoView() {}, contains: () => false, matches: () => false, hasAttribute: () => false });
Object.assign(globalThis, { devicePixelRatio: 1, MutationObserver: class { observe() {} disconnect() {} takeRecords() { return []; } } });
Object.assign(document, { hidden: false, hasFocus: () => true, activeElement: null });
document.documentElement.append(document.body);
const buttons = Array.from({ length: 17 }, () => ({ pressed: false, value: 0 }));
Object.defineProperty(globalThis, 'navigator', { value: { getGamepads: () => [{ id: 'test (STANDARD GAMEPAD)', index: 0, connected: true, mapping: 'standard', axes: [0, 0, 0, 0], buttons, timestamp: 0 }] }, configurable: true });

const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home&nonotes';
const { api } = await import(ui + 'ipc.js');
const { state, set } = await import(ui + 'state.js');
const { mountInput } = await import(ui + 'input.js');
const { isMenuOpen, closeMenu } = await import(ui + 'parts/menu.js');
const { t } = await import(ui + 'i18n.js');
Object.assign(state, { settings: { ...await api.getSettings(), vibration: 'off', uiSounds: false }, screen: 'home' });
for (const id of ['topbar', 'menu']) { const e = document.createElement('div'); e.setAttribute('id', id); app.append(e); }
const view = () => ({ command: (cmd) => { heard.push(cmd); return false; }, here: () => ({}), cycle: () => false });
let heard = [];
const views = Object.fromEntries(['home', 'library', 'store', 'settings', 'downloads', 'search'].map((k) => [k, view()]));
mountInput(views);

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const BTN = { A: 0, B: 1, Y: 3, start: 9, up: 12, down: 13 };
const press = async (b, ms = 40) => { buttons[BTN[b]].pressed = true; await wait(ms); buttons[BTN[b]].pressed = false; await wait(60); };
const marked = () => document.querySelectorAll('.menu-item').find((x) => x.names.has('on'))?.textContent;

test('one Back too many on Home: the next press sends nothing away', async () => {
  let gone = 0;
  Object.assign(api, { windowMinimize: async () => { gone++; }, windowClose: async () => { gone++; } });
  await press('B');
  assert.equal(marked(), t('ask.cancel'));
  await press('A');
  assert.deepEqual([isMenuOpen(), gone], [false, 0]);
  await press('B');
  await press('start');
  assert.deepEqual([isMenuOpen(), state.overlay], [false, 'settings'], 'Start leads to the menu from here too');
  set({ overlay: null });
  closeMenu();
});

test('Up held down stops at the first row, a press of its own leads into the bar above', async () => {
  let bar = 0, row = 5;
  const b = document.createElement('button');
  b.focus = () => { bar++; };
  document.getElementById('topbar').append(b);
  const all = document.getElementById('topbar').querySelectorAll;
  document.getElementById('topbar').querySelectorAll = function (s) { return all.call(this, s.split(':')[0]); };   // the helper knows no :not()
  let past = 0;
  views.home.command = (cmd) => { if (cmd !== 'up') return false; if (!row) past++; return row > 0 && row--; };
  // held until the first row has been told a few times more, however slowly the repeats come
  buttons[BTN.up].pressed = true;
  for (let i = 0; i < 6000 && past < 3; i++) await wait(5);
  buttons[BTN.up].pressed = false;
  await wait(60);
  assert.deepEqual([row, past >= 3, bar], [0, true, 0]);
  await press('up');
  assert.equal(bar, 1);
  views.home.command = () => false;
});

test('Y searches from the menu and the screens behind it, and remembers where it was pressed', async () => {
  set({ overlay: 'downloads' });
  await press('Y');
  assert.equal(state.overlay, 'search');
  assert.deepEqual(state.searchFrom, { overlay: 'downloads', at: { keep: true, line: null } });
  views.settings.here = () => false;   // a page that has no address
  set({ overlay: 'settings', searchFrom: null });
  await press('Y');
  assert.deepEqual([state.overlay, state.searchFrom, heard.at(-1)], ['settings', null, 'search']);
  set({ overlay: null });
});

const count = async (f) => { Object.assign(views.home, view()); const from = heard.length; await f(); await wait(80); return heard.slice(from).filter((c) => c === 'menu').length; };
const tap = async (ms, gap = 60) => { buttons[2].pressed = true; await wait(ms); buttons[2].pressed = false; await wait(gap); };

test('a short press counts while the frames are far apart, once each, and a held arrow goes no faster than the frames', async () => {
  const { requestAnimationFrame: frame, cancelAnimationFrame: drop } = globalThis;
  Object.assign(globalThis, { requestAnimationFrame: (f) => setTimeout(() => f(performance.now()), 300), cancelAnimationFrame: clearTimeout });
  try {
    Object.assign(views.home, view());
    await press('down');   // the hands are on the pad: from here on it is read on frames
    assert.equal(await count(async () => { for (let i = 0; i < 4; i++) await tap(40, 40); }), 4);
    const from = heard.length;
    await press('down', 1100);
    const downs = heard.slice(from).filter((c) => c === 'down').length;
    assert.ok(downs >= 2 && downs <= 4, `${downs} steps in 1.1 s with a frame every 300 ms`);
  } finally { Object.assign(globalThis, { requestAnimationFrame: frame, cancelAnimationFrame: drop }); }
});

test('without the focus: a press is one press, however short it is and however long the question takes', async () => {
  const { hasFocus } = document, { padIsOurs } = api;
  let yes = true, asked = 0;
  document.hasFocus = () => false;
  api.padIsOurs = async () => { asked++; await wait(90); return yes; };
  try {
    assert.equal(await count(() => tap(40, 120)), 1, 'over before the answer');
    await wait(1600);
    assert.equal(await count(() => tap(300)), 1, 'still held when the answer comes');
    assert.equal(await count(() => tap(1800, 150)), 1, 'held while it is asked again');
    assert.ok(asked >= 3, `asked ${asked} times`);
    await wait(1600);
    yes = false;
    assert.equal(await count(async () => { await tap(40, 120); await tap(300); }), 0, 'it was meant for another window');
  } finally { document.hasFocus = hasFocus; api.padIsOurs = padIsOurs; }
});

test('an arrow that finds nothing scrolls the page, but not under the arrow at the top and not behind a picture', async () => {
  const page = document.createElement('div'), back = document.createElement('button'), viewer = document.createElement('div');
  page.className = 'screen.active';   // one name: the helper knows no pairs
  back.className = 'st-back';
  back.contains = (e) => e === back;
  back.getBoundingClientRect = () => ({ left: 0, top: 0, width: 9, height: 9 });
  page.contains = (e) => e === page || e === back;
  page.append(back, viewer);
  let at = 0;
  Object.assign(page, { isConnected: true, getClientRects: () => [1], clientHeight: 500, clientWidth: 900, scrollHeight: 5000, scrollWidth: 900, scrollTop: 0, scrollTo: ({ top }) => { at++; page.scrollTop = top; } });
  const find = page.querySelector;
  document.elementFromPoint = () => back;
  globalThis.getComputedStyle = () => ({ overflowY: 'auto', overflowX: 'visible' });
  app.append(page);
  try {
    await press('down');
    assert.equal(at, 1);
    page.scrollTop = 1000;
    buttons[14].pressed = true; await wait(40); buttons[14].pressed = false; await wait(60);   // Left: the arrow
    assert.ok(back.names.has('is-focus'));
    await press('up');
    assert.equal(at, 1, 'on the arrow');
    await press('down');
    assert.ok(!back.names.has('is-focus'));
    at = 0;
    page.querySelector = function (s) { return s.includes('.pview') ? viewer : find.call(this, s); };
    await press('down');
    assert.equal(at, 0, 'behind a picture');
  } finally { page.remove(); delete globalThis.getComputedStyle; }
});
