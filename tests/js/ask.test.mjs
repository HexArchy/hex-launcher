// The dialog that asks for one line of text. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { askText, askReview, askCommand, isAskOpen } = await import(ui + 'parts/ask.js');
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

test('a text that fits starts on the button only where that is asked for', async () => {
  const proto = Object.getPrototypeOf(app), size = (n) => Object.defineProperty(proto, 'scrollHeight', { value: n, configurable: true });
  Object.defineProperty(proto, 'clientHeight', { value: 100, configurable: true });
  const ask = async (over) => { const a = askReview({ title: 'T', text: 'x', buttons: [['Add', true]], ...over }); await new Promise((r) => setTimeout(r, 10)); askCommand('accept'); const open = isAskOpen(); askCommand('back'); await a; return open; };
  size(100);
  assert.equal(await ask({ ready: true }), false);
  assert.equal(await ask({}), true, 'a report is read first');
  size(400);
  assert.equal(await ask({ ready: true }), true, 'a longer text is read first');
  delete proto.scrollHeight; delete proto.clientHeight;
});
