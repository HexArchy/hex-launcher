// A page with nothing on it looks the same everywhere: js/parts/empty.js. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import './helpers/dom.mjs';

const ui = new URL('../../crates/hex-app/ui/js/', import.meta.url);
const { h } = await import(new URL('dom.js', ui));
const { emptyState, emptyPage } = await import(new URL('parts/empty.js', ui));
const inFocus = (page) => page.btn && page.btn.classList.contains('is-focus') && page.btn.textContent;

test('a title, one line, the first button white; a word for waiting is no heading', () => {
  const e = emptyState({ title: 'Nothing', hint: 'Do this', acts: [{ label: 'Go', run() {} }, { label: 'Or', run() {} }] });
  assert.equal(e.el.textContent, 'NothingDo thisGoOr');
  assert.deepEqual(e.btns.map((b) => b.classList.contains('alt')), [false, true]);
  const w = emptyState({ title: 'Loading', wait: true });
  assert.ok(w.el.classList.contains('wait') && w.el.getAttribute('role') === 'status');
});

test('it stands in place of the list, keeps the focus and runs what was given last', () => {
  const root = h('div'), list = h('div'), page = emptyPage(root, list), ran = [];
  const state = (n) => ({ title: 'Nothing', acts: ['a', 'b'].map((label) => ({ label, run: () => ran.push(label + n) })) });
  assert.equal(page.command('accept'), false, 'the list has the keys');
  page.show(state(1));
  assert.ok(list.hidden && page.shown);
  assert.equal(inFocus(page), 'a');
  page.command('right');
  const btn = page.btn;
  page.show(state(2));   // drawn again while a finger is on the button
  assert.equal(page.btn, btn);
  page.command('accept');
  assert.deepEqual(ran, ['b2']);
  assert.equal(page.command('back'), false, 'Back belongs to the screen');
  page.show(null);
  assert.ok(!list.hidden && !page.shown);
});

test('no screen lays out an empty page of its own', () => {
  const bad = [];
  for (const f of fs.readdirSync(new URL('views/', ui)).filter((x) => !/^(settings|wizard|manage)\.js$/.test(x))) {
    fs.readFileSync(new URL('views/' + f, ui), 'utf8').split('\n').forEach((line, i) => {
      if (/key: '(retry|again|fail)', kind:|class: 'play [^']*(empty|none)[^']*btn/.test(line)) bad.push(`${f}:${i + 1}`);
    });
  }
  assert.deepEqual(bad, [], 'emptyState() or emptyPage() of js/parts/empty.js');
});
