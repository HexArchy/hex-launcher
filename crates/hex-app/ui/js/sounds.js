// The quiet sounds of the interface (Settings > Controller, off by default). This file is loaded only while the switch is on: haptics.js
// hands over the same events the pad feels. Every sound is a few soft tones made here; there are no sound files.
// `node tools/sounds.mjs` renders them without playing and measures peak, loudness, length and clicks.
import { state } from './state.js';
import { isIdle } from './parts/idle.js';

// [frequency, start ms, length ms, level, frequency at the end]
export const TONES = {
  focus: [[587, 0, 46, 0.062]],
  select: [[523, 0, 80, 0.052], [784, 18, 105, 0.052]],
  back: [[494, 0, 105, 0.07, 370]],
  launch: [[262, 0, 620, 0.042], [392, 70, 620, 0.042], [523, 140, 640, 0.042], [784, 210, 640, 0.022]],
  note: [[784, 0, 260, 0.042], [1047, 110, 380, 0.042]],
};
const IS = { focus: 'focus', select: 'select', open: 'select', back: 'back', launch: 'launch', trophy: 'note', note: 'note' };   // events without a sound: edge, error, preview
const ATTACK = 0.006, TAIL = 0.012;
const FAST = 170;         // ms: a step that follows the last one sooner is a list that scrolls
const LATE = 120;         // ms: a step heard later than this says nothing any more
const REST = 4000;        // ms without a sound until the audio device is given back

/** Puts one sound into `ctx`, which may be an OfflineAudioContext; returns when it ends. */
export function render(ctx, name, at = ctx.currentTime) {
  const soft = ctx.createBiquadFilter();
  soft.type = 'lowpass'; soft.frequency.value = 2200; soft.Q.value = 0.5;
  soft.connect(ctx.destination);
  let end = at;
  for (const [f, from, ms, level, to] of TONES[name]) {
    const osc = ctx.createOscillator(), g = ctx.createGain(), t0 = at + from / 1000, t1 = t0 + ms / 1000;
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(f, t0);
    if (to) osc.frequency.exponentialRampToValueAtTime(to, t1);
    // up and down without a corner that could click
    g.gain.setValueAtTime(0, t0);
    g.gain.linearRampToValueAtTime(level, t0 + ATTACK);
    g.gain.exponentialRampToValueAtTime(level * 0.02, t1 - TAIL);
    g.gain.linearRampToValueAtTime(0, t1);
    osc.connect(g).connect(soft);
    osc.start(t0); osc.stop(t1);
    end = Math.max(end, t1);
  }
  return end;
}

/** Nobody is at Hex right now, or something else has the ear. The volume and the mute of the system hold anyway: this is ordinary sound. */
const silent = () => document.hidden || !document.hasFocus() || isIdle() || !!state.opening || Object.values(state.running || {}).some((r) => r !== 'closing');

let ctx = null, rest = 0, stepAt = -1e9, launchAt = -1e9;

async function sound(name) {
  const now = performance.now();
  clearTimeout(rest);
  rest = setTimeout(() => { if (ctx) ctx.suspend().catch(() => {}); }, REST);
  if (!ctx) ctx = new AudioContext({ latencyHint: 'interactive' });
  if (ctx.state !== 'running') {
    await ctx.resume();
    if (!ctx || (name === 'focus' && performance.now() - now > LATE)) return;
  }
  render(ctx, name, ctx.currentTime + 0.005);
}

function voice(event) {
  const name = IS[event];
  if (!name) return;
  const now = performance.now();
  if (name === 'focus') { const before = stepAt; stepAt = now; if (now - before < FAST) return; }
  if (silent()) return;
  if (name === 'launch') launchAt = now;
  else if (now - launchAt < 700) return;   // the start of a game speaks alone
  sound(name).catch((e) => console.warn('sound', e));
}

// keys and the pad come through haptics.js; a click of the mouse is a choice too
const click = (e) => {
  const b = e.isTrusted && e.detail > 0 && e.target.closest?.('button');
  if (b) voice(b.matches('.st-back') ? 'back' : 'select');
};

export function start() { window.addEventListener('click', click, true); return voice; }
export function stop() {
  window.removeEventListener('click', click, true);
  clearTimeout(rest);
  if (ctx) ctx.close().catch(() => {});
  ctx = null;
}
