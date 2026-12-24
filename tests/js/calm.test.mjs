// What comes by itself takes no press in its first moment (docs/ui-rules.md, "Input"). Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { openMenu, menuCommand, closeMenu, isMenuOpen, CALM } = await import(ui + 'parts/menu.js');
const { holdCard, promptCommand } = await import(ui + 'parts/prompt.js');
Object.getPrototypeOf(app).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : byId(id));
let now = 1000;
performance.now = () => now;
const src = (f) => fs.readFileSync(new URL(ui + f, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

test('a menu that comes by itself: keys, Back and the mouse do nothing at first, then everything', () => {
  const done = [], list = [{ label: 'a', run: () => done.push('a') }, { label: 'b', run: () => done.push('b') }];
  const open = (o) => openMenu(null, list, { title: 'x', onclose: () => done.push('closed'), ...o });
  open({ byItself: true });
  for (const c of ['down', 'accept', 'back', 'menu']) menuCommand(c);
  layer.querySelectorAll('.menu-item')[1].click();
  assert.deepEqual([done, isMenuOpen()], [[], true]);
  now += CALM;
  menuCommand('accept');
  assert.deepEqual(done, ['closed', 'a']);   // the focus had not moved either
  open();   // asked for by this press: at once
  menuCommand('down'); menuCommand('accept');
  assert.deepEqual(done.slice(2), ['closed', 'b']);
  open({ byItself: true });
  closeMenu();   // Hex itself may take it away
  assert.equal(isMenuOpen(), false);
});

test('a card follows the same rule', () => {
  const done = [];
  const card = holdCard({ title: 'x', buttons: [['yes', () => done.push('yes')]], back: () => done.push('back') });
  promptCommand('accept'); promptCommand('back');
  app.querySelector('.prompt').querySelector('.cbtn').click();
  assert.deepEqual(done, []);
  now += CALM;
  promptCommand('accept'); promptCommand('back');
  assert.deepEqual(done, ['yes', 'back']);
  card.close();
});

test('every menu nobody pressed for says so, and nobody has a time of his own', () => {
  // file -> words of the menus in it that open after an event or a wait
  const all = { 'getlauncher.js': ["'gl.needPage'", "'gl.signIn'", 'issueText(v), align'], 'actions.js': ["title: t('gog.late'), onclose", "t('quit.ask')", 'byItself: failed', 'byItself: true, title, ', 'shortageText(lack), index', "'tp.pick'"],
    'mcp.js': ["'mcp.ask'"], 'family.js': ["'fam.no.' + k), by", "'fam.asked'"], 'parts/goodnight.js': ["true, title: t('night.game')"], 'parts/pathpicker.js': ['byItself, title'], 'addons.js': ["'addon.exe.ask'"], 'addonstores.js': ["'addon.store.where'"],
    'addonupdates.js': ["'adu.older', {"], 'custom.js': ["'cg.confirmAsk'"], 'steam.js': ["'sw.ask', {"], 'views/gamescreen.js': ["'gs.askOn'", 'onclose: () => { clearTimeout(late)'], 'parts/nolauncher.js': ["'nl.which'"] };
  for (const [f, words] of Object.entries(all)) {
    const lines = src(f).split('\n');
    for (const w of words) {
      const i = lines.findIndex((l) => l.includes(w));
      assert.ok(i >= 0, `${f}: ${w}`);
      assert.ok(lines.slice(Math.max(0, i - 1), i + 2).join('\n').includes('byItself'), `${f}: ${w} opens without byItself`);
    }
  }
  for (const f of ['savesgate.js', 'parts/update.js', 'parts/prompt.js']) assert.ok(!/performance\.now\(\)|_MS = /.test(src(f)), f);
});
