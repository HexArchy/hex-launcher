// What comes by itself takes no choice in its first moment (docs/ui-rules.md, "Input"). Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { openMenu, menuCommand, isMenuOpen, CALM, LATE } = await import(ui + 'parts/menu.js');
const { askChoice, askCommand, isAskOpen } = await import(ui + 'parts/ask.js');
const { holdCard, promptCommand } = await import(ui + 'parts/prompt.js');
Object.getPrototypeOf(app).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : byId(id));
let now = 1000;
performance.now = () => now;
const src = (f) => fs.readFileSync(new URL(ui + f, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

test('a menu that comes by itself: nothing is chosen at first, Back works at once', () => {
  const done = [], list = [{ label: 'a', run: () => done.push('a') }, { label: 'b', run: () => done.push('b') }];
  const open = (o) => { done.length = 0; openMenu(null, list, { title: 'x', onclose: () => done.push('closed'), ...o }); };
  open({ byItself: true });
  menuCommand('accept');
  layer.querySelectorAll('.menu-item')[1].click();
  assert.deepEqual([done, isMenuOpen()], [[], true]);
  menuCommand('down');
  now += CALM;
  menuCommand('accept');
  assert.deepEqual(done, ['closed', 'b']);
  for (const way of ['back', 'menu']) {
    open({ byItself: true });
    menuCommand(way);
    assert.deepEqual([done, isMenuOpen()], [['closed'], false], way);
  }
});

test('a menu that follows from a press is an ordinary one, unless the answer took long', () => {
  const done = [], open = (o) => openMenu(null, [{ label: 'a', run: () => done.push('a') }], o);
  open(); menuCommand('accept');
  const pressedAt = now;
  now += LATE;
  open({ pressedAt }); menuCommand('accept');
  assert.equal(done.length, 2);
  now += 1;
  open({ pressedAt }); menuCommand('accept');
  assert.equal(done.length, 2);
  now += CALM;
  menuCommand('accept');
  assert.equal(done.length, 3);
});

test('a question with buttons only follows it too: the best way has the focus, the last button and Back answer null', async () => {
  const ask = (o) => askChoice({ title: 'x', buttons: [['yes', 'yes']], ...o });
  let answer = ask({ byItself: true });
  askCommand('accept');
  app.querySelector('.ask').querySelectorAll('.cbtn')[1].click();
  assert.ok(isAskOpen());
  now += CALM;
  askCommand('accept');
  assert.equal(await answer, 'yes');
  answer = ask({ byItself: true });
  askCommand('back');
  assert.equal(await answer, null);
  answer = ask({ pressedAt: now });
  askCommand('right'); askCommand('accept');
  assert.equal(await answer, null);
});

test('a card follows the same rule', () => {
  const done = [], open = (o) => holdCard({ title: 'x', buttons: [['yes', () => done.push('yes')]], back: () => done.push('back'), ...o });
  let card = open();
  promptCommand('accept');
  app.querySelector('.prompt').querySelector('.cbtn').click();
  assert.deepEqual(done, []);
  promptCommand('back');
  now += CALM;
  promptCommand('accept');
  assert.deepEqual(done, ['back', 'yes']);
  card.close();
  card = open({ byItself: false });
  promptCommand('accept');
  assert.equal(done.length, 3);
  card.close();
});

test('two cards side by side: Down goes to Cancel below them, Up back to the card one came from', () => {
  const card = holdCard({ title: 'pair', pair: true, focus: 0, buttons: ['a', 'b', 'no'].map((x) => [x, () => {}]), back() {} });
  const on = () => app.querySelector('.prompt').querySelectorAll('.cbtn').findIndex((b) => b.names.has('focus')), go = (...cmds) => { cmds.forEach((c) => promptCommand(c)); return on(); };
  assert.deepEqual([go(), go('up'), go('down'), go('down'), go('up')], [0, 0, 2, 2, 0]);
  assert.deepEqual([go('right', 'down'), go('up'), go('right')], [2, 1, 2]);
  card.close();
});

test('every menu that can come late or by itself says which, and nobody has a time of his own', () => {
  // file -> words of the menus in it. EVENT: nobody pressed. WAIT: the answer to a press
  const EVENT = { 'getlauncher.js': ["'gl.signIn'", 'issueText(v), align'], 'actions.js': ["title: t('gog.late'), onclose", "t('quit.ask')"], 'mcp.js': ["'mcp.ask'"], 'parts/goodnight.js': ['byItself: true, title, full'], 'views/gamescreen.js': ["'gs.ask'"] };
  const WAIT = { 'getlauncher.js': ["'gl.needPage'"], 'actions.js': ["launch.failTitle', { t: name", 'shortageText(lack), index', "'tp.pick'"], 'family.js': ["'fam.no.' + k), buttons", "'fam.asked'"], 'addons.js': ["'addon.exe.ask'"],
    'addonstores.js': ["'addon.store.where'"], 'addonupdates.js': ["'adu.older', {"], 'steam.js': ["'sw.ask', {"], 'parts/nolauncher.js': ["'nl.which'"] };
  for (const [all, word] of [[EVENT, 'byItself'], [WAIT, 'pressedAt']]) for (const [f, words] of Object.entries(all)) {
    const lines = src(f).split('\n');
    for (const w of words) {
      const i = lines.findIndex((l) => l.includes(w));
      assert.ok(i >= 0, `${f}: ${w}`);
      assert.ok(lines.slice(Math.max(0, i - 1), i + 2).join('\n').includes(word), `${f}: ${w} opens without ${word}`);
    }
  }
  for (const f of ['savesgate.js', 'parts/update.js', 'parts/prompt.js']) assert.ok(!/performance\.now\(\)|_MS = /.test(src(f)), f);
});
