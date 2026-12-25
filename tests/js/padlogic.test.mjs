import test from 'node:test';
import assert from 'node:assert/strict';
import { BIT, arrows, confirmsRight, createPads, hatBits, pacer, padKindOf, padName, past, readPad, repeatGap } from '../../crates/hex-app/ui/js/padlogic.js';

const XBOX = 'Xbox 360 Controller (XInput STANDARD GAMEPAD)';
const PRO = 'Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)';
const pad = (down = [], axes = [0, 0, 0, 0], over = {}) => ({
  id: XBOX, index: 0, connected: true, mapping: 'standard', axes,
  buttons: Array.from({ length: over.count || 17 }, (_, i) => ({ pressed: down.includes(i), value: down.includes(i) ? 1 : 0 })), ...over,
});
const cfg = (over = {}) => ({ dead: 15, confirm: 'auto', kind: (p) => padKindOf(p.id), ...over });

test('pads are recognised by maker and name', () => {
  const id = (name, v, p) => `${name} (STANDARD GAMEPAD Vendor: ${v} Product: ${p})`;
  assert.equal(padKindOf(id('Wireless Controller', '054c', '0ce6')), 'ps');
  assert.equal(padKindOf('054c-05c4-Wireless Controller'), 'ps');
  assert.equal(padKindOf(XBOX), 'xbox');
  assert.equal(padKindOf(PRO), 'switch');
  assert.equal(padKindOf('8BitDo SN30 Pro (Vendor: 2dc8 Product: 6001)'), 'switch');
  assert.equal(padKindOf('8BitDo Ultimate Wireless (Vendor: 2dc8 Product: 3106)'), 'xbox');
  assert.equal(padKindOf(id('Steam Deck Controller', '28de', '1205')), 'xbox');
  assert.equal(padKindOf('Microsoft X-Box 360 pad 0'), 'xbox');
  assert.equal(padKindOf('Unknown', 'dualsense'), 'ps');
  assert.equal(padKindOf('Unknown'), 'generic');
  assert.equal(padName(id('Wireless Controller', '054c', '0ce6')), 'DualSense');
  assert.equal(padName(id('Wireless Controller', '054c', '09cc')), 'DualShock 4');
  assert.equal(padName(XBOX), 'Xbox');
  assert.equal(padName(PRO), 'Pro Controller');
});

test('yes is on the right of Nintendo pads, and each pad keeps its own rule', () => {
  assert.equal(confirmsRight('switch', 'auto'), true);
  assert.equal(confirmsRight('ps', 'auto'), false);
  assert.equal(confirmsRight('switch', 'bottom'), false);
  assert.equal(confirmsRight('xbox', 'right'), true);
  const r = createPads();
  assert.equal(r.read([pad([1], undefined, { id: PRO }), pad()], cfg()).mask, BIT.accept);
  assert.equal(r.read([pad([0], undefined, { id: PRO }), pad()], cfg()).mask, BIT.back);
  assert.equal(r.read([pad([], undefined, { id: PRO }), pad([0])], cfg()).mask, BIT.accept);
  assert.equal(r.read([pad([0, 1], undefined, { id: PRO })], cfg()).mask, BIT.accept | BIT.back);
  assert.equal(r.read([pad([1])], cfg({ confirm: 'right' })).mask, BIT.accept);
});

test('the dead zone is round and starts at zero', () => {
  assert.equal(past(0.15, 0.15), 0);
  assert.ok(past(0.16, 0.15) < 0.02);
  assert.equal(past(1.3, 0.15), 1);
  const r = createPads();
  r.read([pad()], cfg());
  assert.equal(r.read([pad([], [0, 0, 0, 0.14])], cfg()).sy, 0);
  assert.ok(r.read([pad([], [0, 0, 0, 0.2])], cfg()).sy > 0);
  assert.equal(r.read([pad([], [0, 0, 0, 0.2])], cfg({ dead: 25 })).sy, 0);
});

test('a stick near the threshold does not flicker', () => {
  assert.equal(arrows(0.5, 0, 0), 0);
  assert.equal(arrows(0.56, 0, 0), BIT.right);
  assert.equal(arrows(0.5, 0, BIT.right), BIT.right);
  assert.equal(arrows(0.39, 0, BIT.right), 0);
  assert.equal(arrows(-0.7, 0.68, 0), BIT.left, 'one direction at a time');
  assert.equal(arrows(-0.68, 0.7, BIT.left), BIT.left, 'and it stays');
  assert.equal(arrows(-0.45, 0.9, BIT.left), BIT.down, 'until the other one is clearly meant');
  assert.equal(arrows(0.9, 0, BIT.left), BIT.right);
  let fired = 0, was = 0;
  for (let i = 0; i < 100; i++) { const now = arrows(0, 0.55 + Math.sin(i) * 0.04, was); if (now & ~was) fired++; was = now; }
  assert.equal(fired, 1);
});

test('a stick that is pushed when the pad connects counts only after it has rested', () => {
  const r = createPads(), drift = pad([], [0.9, 0, 0, -0.8]);
  for (let i = 0; i < 50; i++) { const o = r.read([drift], cfg()); assert.equal(o.mask, 0); assert.equal(o.sy, 0); assert.equal(o.act, null); }
  assert.equal(r.read([drift, pad([13])], cfg()).mask, BIT.down, 'the buttons and the other pad still work');
  r.read([pad()], cfg());
  assert.equal(r.read([drift], cfg()).mask, BIT.right);
  // unplugged and plugged in again: from the start
  r.read([null], cfg());
  assert.equal(r.read([drift], cfg()).mask, 0);
});

test('several pads, plugged in and out', () => {
  const r = createPads(), b = pad([3], undefined, { index: 2 });
  const o = r.read([pad([12]), null, b], cfg());
  assert.equal(o.mask, BIT.up | 1 << 3);
  assert.equal(o.act, b);
  assert.equal(r.read([{ ...pad([12]), connected: false }, null, b], cfg()).mask, 1 << 3);
  assert.equal(r.read([], cfg()).mask, 0);
});

test('a button that was pressed for another window has to be let go first', () => {
  const r = createPads();
  r.block();
  assert.equal(r.read([pad([0])], cfg()).mask, 0);
  assert.equal(r.read([pad([0, 13])], cfg()).mask, BIT.down, 'a new one counts');
  assert.equal(r.read([pad()], cfg()).mask, 0);
  assert.equal(r.read([pad([0])], cfg()).mask, BIT.accept);
});

test('pads the browser has no mapping for', () => {
  assert.equal(hatBits(-1), BIT.up);
  assert.equal(hatBits(-1 + 2 / 7 * 2), BIT.right);
  assert.equal(hatBits(1), BIT.up | BIT.left);
  assert.equal(hatBits(1.2857), 0);
  assert.equal(hatBits(0), 0, 'before the first report');
  const o = {}, axes = [0, 0, 0.5, 0, 0, -0.7, 0, 0, 0, -1 + 2 / 7 * 4];
  readPad(pad([1, 4, 11], axes, { id: '8BitDo SN30 Pro (Vendor: 2dc8 Product: 6001)', mapping: '', count: 16 }), o);
  assert.equal(o.mask, 1 << 0 | 1 << 2 | 1 << 9 | BIT.down);
  assert.deepEqual([o.rx, o.ry], [0.5, -0.7]);
  readPad(pad([2], [0, 0], { id: 'Old pad', mapping: '', count: 10 }), o);
  assert.deepEqual([o.mask, o.ry], [4, 0]);
});

test('a held arrow gets faster', () => {
  assert.deepEqual([400, 1300, 3000].map((t) => repeatGap(t)), [95, 68, 48]);
  assert.deepEqual([400, 3000].map((t) => repeatGap(t, true)), [160, 110]);
});

test('a used pad is told of once in half a minute, and not without the focus', () => {
  let focus = true, n = 0;
  const used = pacer(30000, () => focus, () => { n++; });
  for (let i = 0; i < 100; i++) used(5 + i * 100);
  assert.equal(n, 1);
  used(30005);
  assert.equal(n, 2);
  focus = false; used(90000);
  assert.equal(n, 2);
  focus = true; used(90100);
  assert.equal(n, 3, 'the press after coming back counts at once');
});
