// The row about Steam's overlay in the menu of a game's page: only with an answer for this very game, and no question once Hex offers nothing.
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/js/';
const { api } = await import(ui + 'ipc.js');
const { set } = await import(ui + 'state.js');
const { overlayItem } = await import(ui + 'parts/overlayrow.js');
const rest = () => new Promise((r) => setTimeout(r, 5));
const asked = [];
let answer = async () => ({ offered: true, game: { off: false, steamOpen: false } });
api.overlayInfo = (id) => { asked.push(id); return answer(id); };
const open = async (id) => { set({ screen: 'page', pageId: id }); await rest(); };

test('the row comes and goes with the game', async () => {
  await open('epic:1');
  assert.deepEqual([asked, overlayItem('epic:1')], [[], null]);
  await open('steam:7');
  assert.ok(overlayItem('steam:7'));
  assert.equal(overlayItem('steam:8'), null);
  answer = async () => ({ offered: true, game: null });
  await open('steam:8');
  assert.deepEqual([overlayItem('steam:7'), overlayItem('steam:8')], [null, null]);
});

test('after "nothing for any game" nobody is asked again', async () => {
  answer = async () => ({ offered: false, game: null });
  await open('steam:9');
  const n = asked.length;
  await open('steam:10');
  assert.deepEqual([asked.length, overlayItem('steam:10')], [n, null]);
});
