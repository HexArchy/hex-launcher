// The interface sounds: when they are silent, how they get out of the way of a fast list, and that they cost nothing when off.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';

const G = globalThis.hexSounds = { state: { running: {}, settings: {} }, idle: false };
const STUBS = {
  './state.js': 'export const state = globalThis.hexSounds.state;',
  './parts/idle.js': 'export const isIdle = () => globalThis.hexSounds.idle;',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && ctx.parentURL.endsWith('/js/sounds.js') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });

let now = 10000, played = 0, open = 0;
const node = () => new Proxy({ connect: (x) => x, start() {}, stop() {} }, { get: (o, k) => (k in o ? o[k] : k === 'type' ? '' : { value: 0, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {} }), set: () => true });
globalThis.AudioContext = class {
  constructor() { open++; this.state = 'running'; this.currentTime = 0; }
  createBiquadFilter() { played++; return node(); }   // one per sound
  createOscillator() { return node(); }
  createGain() { return node(); }
  async suspend() {} async resume() {} async close() { open--; }
};
const listeners = new Set();
globalThis.window = { addEventListener: (_, f) => listeners.add(f), removeEventListener: (_, f) => listeners.delete(f) };
globalThis.document = { hidden: false, hasFocus: () => document.focus, focus: true };
Object.defineProperty(globalThis, 'performance', { value: { now: () => now }, configurable: true });

const { start, stop, TONES } = await import('../../crates/hex-app/ui/js/sounds.js');
const voice = start();
const heard = (event, after = 1000) => { now += after; const n = played; voice(event); return played > n; };

test('the five events are heard, an edge and the vibration preview are not', () => {
  for (const e of ['focus', 'select', 'back', 'trophy', 'note', 'launch']) assert.equal(heard(e), true, e);
  for (const e of ['edge', 'error', 'preview']) assert.equal(heard(e), false, e);
});
test('a list that scrolls fast is silent after its first step', () => {
  assert.equal(heard('focus'), true);
  for (let i = 0; i < 20; i++) assert.equal(heard('focus', 95), false);
  assert.equal(heard('focus', 400), true);
});
test('silent while a game runs, in the tray, behind another window, in the idle pictures and in the opening', () => {
  const quiet = (on, off) => { on(); for (const e of ['focus', 'select', 'note']) assert.equal(heard(e), false, String(on)); off(); assert.equal(heard('select'), true); };
  quiet(() => { G.state.running = { 'steam:1': 'running' }; }, () => { G.state.running = {}; });
  quiet(() => { document.hidden = true; }, () => { document.hidden = false; });
  quiet(() => { document.focus = false; }, () => { document.focus = true; });
  quiet(() => { G.idle = true; }, () => { G.idle = false; });
  quiet(() => { G.state.opening = () => {}; }, () => { G.state.opening = null; });
});
test('the start of a game speaks alone', () => {
  assert.equal(heard('launch'), true);
  assert.equal(heard('select', 50), false);
});
test('switched off nothing stays behind', () => {
  stop();
  assert.equal(open, 0);
  assert.equal(listeners.size, 0);
});
test('the file is loaded by the switch only', () => {
  const src = readFileSync(new URL('../../crates/hex-app/ui/js/haptics.js', import.meta.url), 'utf8');
  assert.doesNotMatch(src, /^import .*sounds\.js/m);
  assert.ok(Object.values(TONES).flat().every(([, from, ms]) => from + ms < 900));
});
