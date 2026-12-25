// "Try again" after an update that did not work: a message says that Hex looks, and why nothing came of it (js/parts/update.js). Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();   // what the pages repeat does not keep the test running
const listeners = new Map(), said = [], asked = [];
globalThis.__TAURI__ = {
  core: { invoke: async (cmd, args) => { if (cmd === 'update_answer') asked.push(args.answer); return cmd === 'update_answer' ? true : null; } },
  event: { listen: async (ev, fn) => { listeners.set(ev, [...(listeners.get(ev) || []), fn]); return () => {}; } },
};
const send = (ev, payload) => (listeners.get(ev) || []).forEach((f) => f({ payload }));
const bar = document.createElement('div');
Object.defineProperty(bar, 'textContent', { get: () => said.at(-1), set: (v) => said.push(v) });
const byId = document.getElementById;
document.getElementById = (id) => (id === 'toast' ? bar : byId(id));

const ui = '../../crates/hex-app/ui/js/';
const { state } = await import(ui + 'state.js');
const { t } = await import(ui + 'i18n.js');
const { mountUpdate, updateCommand, isUpdateOpen } = await import(ui + 'parts/update.js');
state.env = { version: '0.4.9' };
mountUpdate();
const wait = (ms) => new Promise((r) => { setTimeout(r, ms); });
const checked = (phase) => send('update-checked', { phase, version: '' });
/** The card that says the update failed, answered with "Try again". */
async function again() {
  said.length = asked.length = 0;
  send('update-changed', { phase: 'failed', version: '0.5.0', current: '0.4.9', notes: '', progress: null, error: 'x' });
  await wait(700);   // a card that came by itself takes no choice at first
  assert.ok(isUpdateOpen());
  updateCommand('accept');
  await wait(5);
}

test('no network: the press is answered at once, and the reason follows', async () => {
  await again();
  assert.deepEqual(asked, ['seen', 'again']);
  assert.deepEqual(said, [t('note.updateHint')]);
  checked('checking');
  assert.equal(said.length, 1);
  checked('offline');
  assert.equal(said.at(-1), `${t('upd.failed')}: ${t('upd.is.offline')}`);
  checked('offline');
  assert.equal(said.length, 2, 'a check nobody asked for says nothing');
});

test('every other end without an update has its words too', async () => {
  const ends = new Set();
  for (const p of ['failed', 'newest', 'later']) { await again(); checked('checking'); checked(p); assert.equal(said.length, 2, p); ends.add(said.at(-1)); }
  assert.equal(ends.size, 3);
  await again(); checked('checking'); checked('found');
  assert.equal(said.length, 1, 'the update itself is the answer');
});
