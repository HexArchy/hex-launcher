// The dialog that asks for one line of text. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { askText, askCommand, isAskOpen } = await import(ui + 'parts/ask.js');
const field = () => app.querySelector('.ask-input'), press = (n) => app.querySelector('.ask').querySelectorAll('.cbtn')[n].click();

test('OK with an empty field leaves the question open and marks the field', async () => {
  const answer = askText({ title: 'Name' });
  for (const empty of ['', '   ']) {
    field().value = empty;
    askCommand('down'); askCommand('accept');
    assert.deepEqual([isAskOpen(), field().classList.contains('focus')], [true, true]);
  }
  field().value = ' Evening ';
  press(0);
  assert.equal(await answer, 'Evening');
});

test('Cancel and Back answer null, an emptied field answers only where that means something', async () => {
  let answer = askText({ title: 'Name' });
  press(1);
  assert.equal(await answer, null);
  answer = askText({ title: 'Name' });
  askCommand('back');
  assert.equal(await answer, null);
  answer = askText({ title: 'Note', value: 'old', empty: true });
  field().value = '';
  press(0);
  assert.equal(await answer, '');
});
