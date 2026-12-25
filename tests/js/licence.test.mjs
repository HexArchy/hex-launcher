// The licence of an itch.io game is accepted only on purpose. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/js/';
const { askLicence, promptCommand, isPromptOpen } = await import(ui + 'parts/prompt.js');
const card = () => app.querySelector('.prompt'), focused = () => card().querySelectorAll('.cbtn').findIndex((b) => b.classList.contains('focus'));
async function answer(...cmds) {
  const all = askLicence('Game', 'long text');
  Object.assign(card().querySelector('.pr-text'), { clientHeight: 100, scrollHeight: 100 });   // read to its end
  for (const c of cmds) promptCommand(c);
  return all;
}

test('from the end of the text every way leads to "No", "I accept" is one step further', async () => {
  for (const way of ['down', 'left', 'right']) assert.equal(await answer(way, 'accept'), false, way);
  assert.equal(await answer('down', 'left', 'accept'), true);
  assert.equal(await answer('accept', 'back'), false);   // on the text a press accepts nothing
});

test('the main button stays the first, the focus starts on the text', async () => {
  const all = askLicence('Game', 'long text');
  assert.equal(focused(), -1);
  assert.deepEqual(card().querySelectorAll('.cbtn').map((b) => b.classList.contains('ghost')), [false, true]);
  promptCommand('back');
  assert.equal(await all, false);
});

test('OK on the text marks "No", but not the second press of Play', async () => {
  const all = askLicence('Game', 'long text');
  promptCommand('accept');
  assert.equal(focused(), -1, 'it has only just opened');
  await new Promise((r) => setTimeout(r, 650));
  promptCommand('accept');
  assert.equal(focused(), 1);
  assert.ok(isPromptOpen(), 'nothing is answered yet');
  promptCommand('accept');
  assert.equal(await all, false);
});
