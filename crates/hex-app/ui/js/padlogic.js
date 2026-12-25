// What the buttons and sticks of the game pads mean, without the browser in it: tests/js/padlogic.test.mjs drives every rule.
// Runs up to 60 times a second for as long as a pad is connected, so nothing is allocated per reading.

export const BIT = { accept: 1, back: 2, page: 1 << 6 | 1 << 7, up: 1 << 12, down: 1 << 13, left: 1 << 14, right: 1 << 15 };
const PRESS = 0.55, RELEASE = 0.4;   // the left stick as arrows: a stick held near one value would fire again and again with one threshold
const REST = 0.4;                    // a stick must have been this close to the middle once before it counts: it may lie on something
const DEAD = 15;

const vendor = (id) => (/vendor:\s*([0-9a-f]{4})/.exec(id) || /^([0-9a-f]{4})-[0-9a-f]{4}/.exec(id) || [])[1] || '';

/** 'ps' | 'xbox' | 'switch' | 'generic' from a Gamepad API id (Firefox: "054c-0ce6-...", Chromium: "... Vendor: 054c Product: 0ce6)") and a Rust HID kind hint. */
export function padKindOf(id, hid) {
  const s = String(id || '').toLowerCase(), vid = vendor(s);
  // the small 8BitDo pads have Nintendo's letters, "Ultimate" and "Lite SE" come with Xbox ones
  if (vid === '2dc8' || /8bitdo/.test(s)) return /sn30|sf30|zero|micro|lite(?! se)|\bpro\b/.test(s) ? 'switch' : 'xbox';
  if (vid === '054c' || /dualsense|dualshock|playstation|ps[345] controller|sony/.test(s)) return 'ps';
  // 28de: Steam Deck, Steam Controller and the pads Steam shows to others
  if (vid === '045e' || vid === '28de' || /xbox|x-box|xinput|microsoft|steam/.test(s)) return 'xbox';
  if (vid === '057e' || /nintendo|switch|joy-?con|pro controller/.test(s)) return 'switch';
  if (/^dual/.test(hid || '')) return 'ps';
  if (hid === 'xbox' || hid === 'switch') return hid;
  return 'generic';
}

/** The name to show, without the numbers around it. */
export function padName(id) {
  const s = String(id || '').replace(/\s*\((?:standard gamepad|vendor:|xinput)[^)]*\)?/gi, '').replace(/^[0-9a-f]{4}-[0-9a-f]{4}-/i, '').trim();
  if (/^xbox 360 controller/i.test(s) || /xinput/i.test(id || '') && !s) return 'Xbox';
  if (/^wireless controller$/i.test(s) && vendor(String(id).toLowerCase()) === '054c') return /product:\s*0(ce6|df2)/i.test(id) ? 'DualSense' : 'DualShock 4';
  return s;
}

/** Is "yes" the right button on this pad? `confirm` is the setting: auto | bottom | right. */
export const confirmsRight = (kind, confirm) => confirm === 'right' || (confirm !== 'bottom' && kind === 'switch');

/** A hat switch the browser gives as one axis: eight steps from -1, clockwise from up; anything else is "not pressed". */
export function hatBits(v) {
  const at = (v + 1) * 3.5, i = Math.round(at);
  if (!(i >= 0 && i <= 7) || Math.abs(at - i) > 0.1) return 0;
  return [BIT.up, BIT.up | BIT.right, BIT.right, BIT.down | BIT.right, BIT.down, BIT.down | BIT.left, BIT.left, BIT.up | BIT.left][i];
}

// 8BitDo in its "D" mode, which the browser hands over as it is: raw button -> place in the standard mapping
const D8 = { 0: 1, 1: 0, 3: 3, 4: 2, 6: 4, 7: 5, 8: 6, 9: 7, 10: 8, 11: 9, 13: 10, 14: 11 };

/** Buttons (by place, standard mapping) and sticks of one pad, into `out`: { mask, lx, ly, rx, ry, lt, rt }. */
export function readPad(p, out) {
  const bs = p.buttons, ax = p.axes, raw = p.mapping !== 'standard';
  const d8 = raw && (vendor(String(p.id).toLowerCase()) === '2dc8' || /8bitdo/i.test(p.id));
  out.mask = 0;
  for (let i = 0; i < bs.length; i++) {
    if (!bs[i].pressed) continue;
    const at = d8 ? D8[i] : i;
    if (at !== undefined && at < 17) out.mask |= 1 << at;
  }
  if (raw && ax.length > 9) out.mask |= hatBits(ax[9]);
  out.lx = ax[0] || 0; out.ly = ax[1] || 0; out.rx = ax[2] || 0; out.ry = (d8 && ax.length > 5 ? ax[5] : ax[3]) || 0;
  out.lt = trigger(bs, d8 ? 8 : 6); out.rt = trigger(bs, d8 ? 9 : 7);
  return out;
}
const trigger = (bs, i) => (bs[i] ? bs[i].value || (bs[i].pressed ? 1 : 0) : 0);

/** The share of a stick's way that counts: 0 inside the dead zone, 1 at the edge. `len` is its distance from the middle. */
export const past = (len, dead) => (len > dead ? (Math.min(1, len) - dead) / (1 - dead) : 0);

/** The left stick as arrows: one direction at a time, the stronger one, and a direction that is held stays until it is let go. */
export function arrows(x, y, was) {
  const ax = Math.abs(x), ay = Math.abs(y);
  const h = x < 0 ? BIT.left : BIT.right, v = y < 0 ? BIT.up : BIT.down;
  if (was & h && ax > RELEASE && ay < ax * 1.4) return h;
  if (was & v && ay > RELEASE && ax < ay * 1.4) return v;
  if (Math.max(ax, ay) < PRESS) return 0;
  return ax > ay ? h : v;
}

/** How long until a held button fires again: the longer it is held, the faster a long list goes by. */
export function repeatGap(heldMs, page) {
  if (page) return heldMs > 1600 ? 110 : 160;
  return heldMs > 2600 ? 48 : heldMs > 1200 ? 68 : 95;
}
export const FIRST_REPEAT = 380;

/** All pads together. `read(pads, cfg)` -> { mask, sy, act }: buttons in the meaning Hex gives them (bit 0 is always "yes"), the right stick's
 *  up and down, the pad that is in use. cfg: { dead (percent), confirm, kind(pad) }. */
export function createPads() {
  const known = [];   // by index: { id, restL, restR, nav }
  const tmp = { mask: 0, lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0 };
  const out = { mask: 0, sy: 0, act: null };
  let blocked = 0;
  return {
    read(pads, cfg) {
      const dead = Math.min(0.6, (cfg.dead || DEAD) / 100);
      out.mask = 0; out.sy = 0; out.act = null;
      for (let n = 0; n < pads.length; n++) {
        const p = pads[n];
        if (!p || !p.connected) { known[n] = null; continue; }
        let k = known[n];
        if (!k || k.id !== p.id) k = known[n] = { id: p.id, restL: false, restR: false, nav: 0 };
        readPad(p, tmp);
        const l = Math.hypot(tmp.lx, tmp.ly), r = Math.hypot(tmp.rx, tmp.ry);
        if (l < REST) k.restL = true;
        if (r < REST) k.restR = true;
        const fl = k.restL && l ? past(l, dead) / l : 0;
        k.nav = arrows(tmp.lx * fl, tmp.ly * fl, k.nav);
        const sy = k.restR && r ? tmp.ry * past(r, dead) / r : 0;
        let m = tmp.mask;
        if (m & 3 && confirmsRight(cfg.kind(p), cfg.confirm)) m = m & ~3 | (m & 1) << 1 | (m & 2) >> 1;
        m |= k.nav;
        out.mask |= m;
        if (Math.abs(sy) > Math.abs(out.sy)) out.sy = sy;
        if (m || Math.abs(sy) > 0.4) out.act = p;
      }
      blocked &= out.mask;
      out.mask &= ~blocked;
      return out;
    },
    /** What is pressed now was meant for another window: it counts again only after it was let go. */
    block() { blocked = -1; },
  };
}

/** Runs `tell` on the first call and then once in `ms` at most, however often it is called, and only while `may()`. */
export function pacer(ms, may, tell) {
  let at = -Infinity;
  return (now) => { if (now - at < ms || !may()) return; at = now; tell(); };
}
