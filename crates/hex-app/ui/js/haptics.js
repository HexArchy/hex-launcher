// Pad haptics for the interface. One IPC call per event: Rust (DualSense / DualShock 4 over HID, Xbox over XInput) owns the timing.
// A pad Rust cannot drive falls back to the Gamepad API with a one-shot effect of about the same size.
// Quiet when the setting is Off, the window is hidden, a game runs, or the last input was not the pad.
import { api } from './ipc.js';
import { state } from './state.js';

const GAIN = { soft: 0.6, normal: 1, strong: 1.65 };
// fallback effects: [ms, strong 0..1, weak 0..1] at "normal"
const FALLBACK = {
  focus: [14, 0.18, 0.45], edge: [60, 0.4, 0.2], select: [22, 0.28, 0.8], back: [16, 0.18, 0.55], open: [220, 0.45, 0.2],
  launch: [330, 0.8, 0.5], error: [140, 0.6, 0.35], trophy: [420, 0.6, 0.5], preview: [260, 0.5, 0.5],
};
const GAP = { focus: 120, edge: 250, select: 60, back: 60 };   // ms: the same event again sooner is dropped
const level = () => state.settings.vibration || 'soft';

// The interface sounds follow the same events (sounds.js). Without them there is no file, no listener and nothing to ask.
let voice = null, sounds = null;
export const heard = () => !!voice;
/** An event only for the ear. */
export const sound = (name) => { if (voice) voice(name); };
/** Follows the switch in Settings; true once a sound can be heard. */
export async function syncSounds() {
  if (!state.settings.uiSounds) { if (sounds) sounds.stop(); voice = null; return false; }
  if (voice) return true;
  try { sounds = await import('./sounds.js'); } catch (e) { console.error(e); return false; }
  if (state.settings.uiSounds && !voice) voice = sounds.start();   // switched off again meanwhile
  return !!voice;
}

let rustOk = true, retryAt = 0;
const lastAt = {};
let eventAt = -1;   // when the last launch / error was played

function fallback(name) {
  const f = FALLBACK[name], g = GAIN[level()] || 1;
  const pad = [...(navigator.getGamepads?.() || [])].find((p) => p && p.connected && p.vibrationActuator);
  if (!f || !pad) return;
  const cap = (v) => Math.min(1, v * g);
  pad.vibrationActuator.playEffect('dual-rumble', { startDelay: 0, duration: f[0], strongMagnitude: cap(f[1]), weakMagnitude: cap(f[2]) }).catch(() => {});
}

/** Plays a named pattern (see FALLBACK). `force` skips the "last input was the pad" check, for the Settings preview. */
export function buzz(name, force = false) {
  if (voice) { if (name === 'launch' || name === 'error') eventAt = performance.now(); voice(name); }
  if (level() === 'off' || document.hidden) return;
  if (!force && state.input !== 'pad') return;
  if (Object.values(state.running || {}).some((r) => r !== 'closing')) return;   // back from a game the pad is Hex's again
  const now = performance.now();
  if (GAP[name] && now - (lastAt[name] || 0) < GAP[name]) return;
  lastAt[name] = now;
  if (name === 'launch' || name === 'error') eventAt = now;
  if (!rustOk && now < retryAt) return fallback(name);
  api.haptic(name).then((handled) => {
    rustOk = handled !== false;
    if (!rustOk) { retryAt = performance.now() + 4000; fallback(name); }
  }).catch(() => { rustOk = false; retryAt = performance.now() + 4000; });
}

const MOVES = new Set(['left', 'right', 'up', 'down', 'pageLeft', 'pageRight', 'first', 'last']);
const MARKS = ['focus', 'is-focus', 'on', 'active', 'sel', 'selected'];
const tokens = (s) => new Set((s || '').split(/\s+/).filter(Boolean));

/** Runs one command of the pad (with sounds on: of the keyboard too) and gives it its haptic: a tick when the focus moved, a bump at an edge, a click on accept. */
export function padCommand(cmd, run) {
  if (level() === 'off' && !voice) return run(cmd);
  const t0 = performance.now(), screen = state.screen, overlay = state.overlay, tile = state.focusId, ae = document.activeElement;   // Home only says where the focus goes and draws it a moment later
  const mo = new MutationObserver(() => {});
  mo.observe(document.body, { attributes: true, attributeFilter: ['class'], attributeOldValue: true, subtree: true });
  let res, recs;
  try { res = run(cmd); } finally { recs = mo.takeRecords(); mo.disconnect(); }
  const moved = state.focusId !== tile || document.activeElement !== ae || recs.some((r) => {
    const a = tokens(r.oldValue), b = tokens(r.target.getAttribute('class'));
    return MARKS.some((m) => a.has(m) !== b.has(m));
  });
  const opened = state.screen !== screen && (state.screen === 'page' || state.screen === 'storepage');
  // one press, one answer: Play passes a few resolved questions before it says "launch", so the click waits for that and gives way
  if (cmd === 'accept') setTimeout(() => { if (eventAt < t0) buzz(opened ? 'open' : 'select'); }, 0);
  else if (cmd === 'back') buzz('back');
  else if (MOVES.has(cmd)) buzz(opened ? 'open' : moved || state.screen !== screen || state.overlay !== overlay ? 'focus' : 'edge');
  else if (cmd === 'prevTab' || cmd === 'nextTab') buzz(moved || state.screen !== screen ? 'focus' : 'edge');
  else if (res) buzz('select');
  return res;
}
