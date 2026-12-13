// Pad haptics for the interface. One IPC call per event: Rust (DualSense / DualShock 4 over HID, Xbox over XInput) owns all timing.
// A pad Rust cannot drive falls back to the Gamepad API (vibrationActuator) with a one-shot effect of about the same size.
// Quiet when: the setting is Off, the window is hidden, a game runs, or the last input was not the pad (a mouse click never buzzes the hand).
import { api } from './ipc.js';
import { state } from './state.js';

const GAIN = { soft: 0.6, normal: 1, strong: 1.65 };
// fallback effects: [ms, strong 0..1, weak 0..1] at "normal"
const FALLBACK = {
  focus: [14, 0.18, 0.45], edge: [60, 0.4, 0.2], select: [22, 0.28, 0.8], back: [16, 0.18, 0.55], open: [220, 0.45, 0.2],
  launch: [330, 0.8, 0.5], error: [140, 0.6, 0.35], trophy: [420, 0.6, 0.5], preview: [260, 0.5, 0.5],
};
const GAP = { focus: 120, edge: 250, select: 60, back: 60 };   // the same event again sooner is dropped (Rust limits again, on its clock)
const level = () => state.settings.vibration || 'soft';

let rustOk = true, retryAt = 0;
const lastAt = {};

function fallback(name) {
  const f = FALLBACK[name], g = GAIN[level()] || 1;
  const pad = [...(navigator.getGamepads?.() || [])].find((p) => p && p.connected && p.vibrationActuator);
  if (!f || !pad) return;
  const cap = (v) => Math.min(1, v * g);
  pad.vibrationActuator.playEffect('dual-rumble', { startDelay: 0, duration: f[0], strongMagnitude: cap(f[1]), weakMagnitude: cap(f[2]) }).catch(() => {});
}

/** Plays a named pattern: focus edge select back open launch error trophy preview. `force` skips the "last input was the pad" check (Settings preview). */
export function buzz(name, force = false) {
  if (level() === 'off' || document.hidden) return;
  if (!force && state.input !== 'pad') return;
  if (Object.keys(state.running || {}).length) return;
  const now = performance.now();
  if (GAP[name] && now - (lastAt[name] || 0) < GAP[name]) return;
  lastAt[name] = now;
  if (!rustOk && now < retryAt) return fallback(name);
  api.haptic(name).then((handled) => {
    rustOk = handled !== false;
    if (!rustOk) { retryAt = performance.now() + 4000; fallback(name); }
  }).catch(() => { rustOk = false; retryAt = performance.now() + 4000; });
}

const MOVES = new Set(['left', 'right', 'up', 'down', 'pageLeft', 'pageRight', 'first', 'last']);
const MARKS = ['focus', 'on', 'active', 'sel', 'selected'];
const tokens = (s) => new Set((s || '').split(/\s+/).filter(Boolean));

/** Runs one pad command and gives it its haptic: focus tick when the focus moved, soft bump at an edge, click on accept, and so on. */
export function padCommand(cmd, run) {
  if (level() === 'off') return run(cmd);
  const screen = state.screen, overlay = state.overlay, ae = document.activeElement;
  const mo = new MutationObserver(() => {});
  mo.observe(document.body, { attributes: true, attributeFilter: ['class'], attributeOldValue: true, subtree: true });
  let res, recs;
  try { res = run(cmd); } finally { recs = mo.takeRecords(); mo.disconnect(); }
  const moved = document.activeElement !== ae || recs.some((r) => {
    const a = tokens(r.oldValue), b = tokens(r.target.getAttribute('class'));
    return MARKS.some((m) => a.has(m) !== b.has(m));
  });
  const opened = state.screen !== screen && (state.screen === 'page' || state.screen === 'storepage');
  if (cmd === 'accept') buzz(opened ? 'open' : 'select');
  else if (cmd === 'back') buzz('back');
  else if (MOVES.has(cmd)) buzz(opened ? 'open' : moved || state.screen !== screen || state.overlay !== overlay ? 'focus' : 'edge');
  else if (cmd === 'prevTab' || cmd === 'nextTab') buzz('focus');
  else if (res) buzz('select');
  return res;
}
