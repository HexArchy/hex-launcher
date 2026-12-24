// The connected game pads with their names and charge, put together from what the browser and the system know.
import { api } from './ipc.js';
import { t } from './i18n.js';
import { state, set } from './state.js';
import { percent } from './util.js';
import { padKindOf, padName } from './padlogic.js';

const NAMES = { dualsense: 'DualSense', dualshock4: 'DualShock 4', xbox: 'Xbox', switch: 'Switch' };
export const connected = () => [...(navigator.getGamepads?.() || [])].filter((p) => p && p.connected);

const charge = (p) => {
  const n = p.battery ?? p.percent;
  const text = n != null ? percent(n) : p.level ? t('ctl.level.' + p.level) : '';
  return text && p.charging ? text + ' · ' + t('set.g.charging') : text;
};

let light = false, mouse = false;   // as last asked
/** One of the pads has a light Hex can change. */
export const lightBarPad = () => light;
/** A pad can be the mouse on this system (Wayland does not let a program do that). */
export const padMouseUsable = () => mouse;

/** [{ name, charge }], and `sony`: one of them has a light Hex can change. */
export async function readPads() {
  const ask = (f) => f().catch((e) => { console.error(e); return null; });
  const [hid, couch, mac] = await Promise.all([ask(api.hapticStatus), ask(api.couchStatus), ask(api.macPads)]);
  const sony = (hid || []).some((p) => p.kind === 'dualsense' || p.kind === 'dualshock4');
  light = sony;
  const known = mac && mac.length ? mac : (couch && couch.pads) || [];
  const list = known.map((p) => ({ name: p.name, charge: charge(p) }));
  for (const p of hid || []) { const name = NAMES[p.kind] || p.kind; if (!list.some((x) => x.name.includes(name))) list.push({ name, charge: '' }); }
  if (!list.length) for (const p of connected()) list.push({ name: padName(p.id) || t('set.cat.gamepad'), charge: '' });
  return { list, sony };
}

/** There is a pad, as far as is known: `pads` is the last answer of readPads(), or null before the first one. */
export const anyPad = (pads) => (pads ? pads.list : connected()).length > 0;

/** The entry that belongs to this pad of the browser: by its maker, or the only one there is. */
export function entryOf(list, pad) {
  const kind = padKindOf(pad.id), fits = { ps: /dual/i, xbox: /xbox/i, switch: /switch|pro controller/i }[kind];
  const own = fits ? list.filter((x) => fits.test(x.name)) : [];
  return own.length === 1 ? own[0] : !fits && list.length === 1 ? list[0] : null;
}

/** Would the pad work as a mouse in a store's window right now? Kept in `state.padMouse`. */
export async function askPadMouse() {
  const v = await api.padMouseView().catch(() => null);
  const ready = !!(v && v.ready);
  mouse = !!(v && v.usable);
  if (state.padMouse !== ready) set({ padMouse: ready });
  return v;
}
