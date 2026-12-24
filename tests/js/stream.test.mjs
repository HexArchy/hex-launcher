// Playing from another PC: which way a game can be played, and the row of the "..." menu.
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

const STUBS = {
  './ipc.js': 'export const api = {}; export const onSyncChanged = () => {};',
  './state.js': 'export const state = globalThis.hexStream = { streaming: null }; export const set = () => {}; export const subscribe = () => {}; export const isReady = (g) => !!g.installed && !g.away;',
  './i18n.js': 'export const t = (k, p) => k + ":" + (p ? p.pc : "");',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && ctx.parentURL.endsWith('/js/stream.js') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { routeOf, streamItem, streamUsed, withCloud } = await import('../../crates/hex-app/ui/js/stream.js');

const pc = (o = {}) => ({ id: 'a', name: 'PC', paired: true, hex: true, desktop: true, games: [], known: true, has: [], steam: false, ...o });
const here = { id: 'steam:1', installed: true }, away = { id: 'steam:1', installed: false };

test('a game offered by its name comes first', () => {
  assert.equal(routeOf(pc({ games: ['steam:1'], has: ['steam:1'] }), here), 'game');
  assert.equal(routeOf(pc({ games: ['steam:1'], known: false }), here), 'game');
});
test('a PC that has the game is played through Hex, else its desktop', () => {
  assert.equal(routeOf(pc({ has: ['steam:1'] }), here), 'hex');
  assert.equal(routeOf(pc({ has: ['steam:1'], hex: false }), away), 'desktop');
  assert.equal(routeOf(pc({ has: ['steam:1'], hex: false, desktop: false }), away), null);
});
test('no row where it would be a guess', () => {
  assert.equal(routeOf(pc(), away), null, 'the PC says it does not have it');
  assert.equal(routeOf(pc({ known: false }), here), null, 'nobody knows, and the game is here');
  assert.equal(routeOf(pc({ known: false }), away), 'hex');
  assert.equal(routeOf(pc({ known: false }), { ...here, away: true }), 'hex', 'its drive is not connected here');
  assert.equal(routeOf(pc({ paired: false, games: ['steam:1'] }), here), null, 'not paired');
});
test('one PC is a row, several are a list, none is nothing', () => {
  const s = globalThis.hexStream, show = (...pcs) => { s.streaming = { view: { client: true, pcs }, host: null }; };
  assert.equal(streamItem(here), null);
  assert.equal(streamUsed(), false);
  show(pc());
  assert.equal(streamItem(here), null);
  show(pc({ has: ['steam:1'] }));
  assert.equal(streamItem(here).label, 'sm.from.hex:PC');
  show(pc({ has: ['steam:1'] }), pc({ name: 'B', games: ['steam:1'] }));
  let rows = null;
  streamItem(here, (l) => { rows = l; }).run();
  assert.deepEqual(rows.map((r) => r.label), ['sm.from.hex:PC', 'sm.from.game:B']);
  assert.equal(streamUsed(), true);
});
test('GeForce NOW is one more target, only when its app is here', () => {
  const s = globalThis.hexStream, show = (cloud, ...pcs) => { s.streaming = { view: { client: true, pcs, cloud }, host: null }; };
  const gone = { ...away, source: 'steam' }, own = { ...here, source: 'steam' };
  show(null);
  assert.equal(streamItem(gone), null, 'nothing without the app');
  show({ games: [], shortcuts: true });
  assert.equal(streamItem(gone).label, 'gfn.open:');
  assert.equal(streamItem(own), null, 'an installed game is played here');
  assert.equal(streamItem({ ...gone, source: 'emulators' }), null);
  show({ games: ['steam:1'], shortcuts: true });
  assert.equal(streamItem(own).label, 'gfn.play:', 'the user made a shortcut to it');
  show({ games: ['steam:1'], shortcuts: true }, pc({ has: ['steam:1'] }));
  let rows = null;
  streamItem(own, (l) => { rows = l; }).run();
  assert.deepEqual(rows.map((r) => r.label), ['sm.from.hex:PC', 'gfn.play:']);
});
test('"will it run here" names GeForce NOW only for a PC that is too weak', () => {
  const s = globalThis.hexStream, fit = (level, part) => ({ verdict: { level, parts: [part] } });
  s.streaming = { view: { client: false, pcs: [], cloud: { games: ['steam:1'], shortcuts: true } }, host: null };
  assert.match(withCloud('weak', fit('no', 'graphics')), /^gfn\.fit:/);
  assert.match(withCloud('weak', fit('no', 'memory'), 'steam:1'), /^gfn\.fitHas:/);
  assert.equal(withCloud('full', fit('no', 'disk')), 'full', 'space is no weakness');
  assert.equal(withCloud('fine', fit('well', 'graphics')), 'fine');
  assert.equal(withCloud('?', { verdict: null }), '?');
  s.streaming.view.cloud = null;
  assert.equal(withCloud('weak', fit('no', 'graphics')), 'weak', 'no advertising');
  s.streaming = null;
  assert.equal(withCloud('weak', fit('no', 'graphics')), 'weak');
});
test('Steam only for the games that PC has', () => {
  assert.equal(routeOf(pc({ paired: false, steam: true, has: ['steam:1'] }), away), 'steam');
  assert.equal(routeOf(pc({ paired: false, steam: true }), away), null);
});
