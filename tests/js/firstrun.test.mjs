// The first opening and the update card never stand between a user and Home. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const events = {}, answers = [];
window.__TAURI__ = {
  core: { invoke: async (cmd, args) => { if (cmd === 'update_answer') answers.push(args.answer); return null; } },
  event: { listen: async (name, fn) => { events[name] = (payload) => fn({ payload }); return () => {}; } },
};
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { playOpening } = await import('../../crates/hex-app/ui/js/parts/opening.js');
const update = await import('../../crates/hex-app/ui/js/parts/update.js');
const tick = () => new Promise((r) => setImmediate(r));

const wizard = () => { const w = document.createElement('div'); w.getAnimations = () => []; app.append(w); return w; };
const covered = () => app.querySelectorAll('.op').length;

test('an old WebView without animations gets the setup, not a black screen', (t) => {
  const w = wizard();
  const warn = t.mock.method(console, 'warn', () => {});
  playOpening(w, { sound: false });   // no Element.animate here
  warn.mock.restore();
  assert.equal(covered(), 0);
  assert.equal(w.classList.contains('opening'), false);
  assert.equal(state.opening, null);
});

test('the opening ends by itself without a sound device', (t) => {
  const proto = Object.getPrototypeOf(app);
  t.after(() => { delete proto.animate; });
  proto.animate = () => ({ cancel() {}, pause() {}, finish() {} });
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const w = wizard();
  globalThis.Audio = class { constructor() { throw new Error('no device'); } };
  playOpening(w, {});
  assert.equal(covered(), 1);
  assert.equal(typeof state.opening, 'function');
  t.mock.timers.tick(3100);
  assert.equal(covered(), 0);
  assert.equal(state.opening, null);
});

test('"Try again" is a yes to the next question only for a short time', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval', 'Date'], now: 1e12 });
  update.mountUpdate();
  await tick();
  const push = events['update-changed'];
  const failed = { phase: 'failed', version: '0.5.0', current: '0.4.9', notes: '', error: 'x' }, ask = { ...failed, phase: 'ask', error: null };
  const again = () => app.querySelectorAll('.upd').at(-1).querySelectorAll('.cbtn')[0].click();
  push(failed); again(); await tick();
  t.mock.timers.setTime(1e12 + 5000);
  answers.length = 0;
  push(ask); await tick();
  assert.ok(answers.includes('yes'));
  push(null); push(failed); again(); await tick();
  // that check found no network; the next one is hours later
  t.mock.timers.setTime(1e12 + 6 * 3600e3);
  answers.length = 0;
  push(ask); await tick();
  assert.deepEqual(answers, ['taken']);
  assert.ok(update.isUpdateOpen());
  push(null);
});

test('an update that waits for a game to end takes its picture away', () => {
  const push = events['update-changed'], base = { version: '0.5.0', current: '0.4.9', notes: '', error: null };
  push({ ...base, phase: 'download', progress: 0.5 });
  const full = app.querySelector('.upd-full');
  assert.ok(full.classList.contains('shown'));
  push({ ...base, phase: 'wait', progress: 1 });
  assert.equal(full.classList.contains('shown'), false);
  assert.equal(update.isUpdateOpen(), false);
  push({ ...base, phase: 'install', progress: 1 });
  assert.ok(full.classList.contains('shown'));
  push(null);
});
