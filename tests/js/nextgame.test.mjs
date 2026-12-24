// The message after a finished game names the next one of "Play next": how long F2 leads there. Run: npm test (node only).
import test, { mock } from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';
import { registerHooks } from 'node:module';

const x = (globalThis.hexGo = { state: { goNext: null, undo: null, overlay: null, sel: null, homeMove: null, screen: 'home' } });
const STUBS = {
  './ipc.js': 'export const api = {};',
  './state.js': 'const x = globalThis.hexGo; export const state = x.state; export const set = (o) => Object.assign(x.state, o); export const gameById = (id) => ({ id });',
  './i18n.js': 'export const t = (k) => k; export const plural = t, numbered = t;',
  './a11y.js': 'export const sayAloud = () => {};',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && /\/js\/(undo|parts\/toast)\.js$/.test(ctx.parentURL) ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const box = document.createElement('div');
box.setAttribute('id', 'toast');
app.append(box);
document.getElementById = (id) => (id === 'toast' ? box : null);
const { offerUndo, canGoNext, goToNext } = await import('../../crates/hex-app/ui/js/undo.js');
const { toast } = await import('../../crates/hex-app/ui/js/parts/toast.js');

test('the way to the next game goes with the message that names it', () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  offerUndo('done', { token: 1 }, 'b');
  assert.ok(canGoNext());
  toast('something else');
  assert.equal(x.state.goNext, null);
  assert.ok(x.state.undo, 'the change itself can still be taken back');
  offerUndo('done', { token: 1 }, 'b');
  offerUndo('done', { token: 2 }, 'c');
  assert.equal(x.state.goNext, 'c', 'two finished games in a row: the message before does not take the new way with it');
  mock.timers.tick(13000);
  assert.equal(x.state.goNext, null);
  mock.timers.reset();
});

test('F2 keeps its own job where it has one', () => {
  offerUndo('done', null, 'b');
  for (const busy of [{ overlay: 'search' }, { sel: new Set() }, { homeMove: 'a' }, { screen: 'store' }]) {
    const was = { ...x.state };
    Object.assign(x.state, busy);
    assert.equal(canGoNext(), false, Object.keys(busy)[0]);
    Object.assign(x.state, was);
  }
  assert.ok(goToNext());
  assert.deepEqual([x.state.screen, x.state.pageId, canGoNext()], ['page', 'b', false]);
});
