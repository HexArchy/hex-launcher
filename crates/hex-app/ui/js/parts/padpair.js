// "Connect a controller" (Settings > Controller): which kind it is, what to hold on it, and the system's own Bluetooth page. Hex pairs
// nothing itself. While the card is up, a pad that the browser starts to see is the new one: the card goes and says so.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { onMac } from '../state.js';
import { padName } from '../padlogic.js';
import { holdCard } from './prompt.js';
import { openMenu } from './menu.js';
import { pills } from './glyphs.js';
import { toast } from './toast.js';

// the buttons to hold, by the names their makers give them
const KINDS = [['dualsense', 'DualSense', ['Create', 'PS']], ['dualshock4', 'DualShock 4', ['SHARE', 'PS']], ['xbox', 'Xbox', ['Pair']], ['switch', 'Switch Pro', ['SYNC']], ['8bitdo', null, ['Pair']]];

/** `anchor`: the row the list hangs on. */
export function choosePad(anchor) {
  openMenu(anchor, KINDS.map((k) => ({ label: k[1] || t('pp.' + k[0]), run: () => pairCard(k) })), { title: t('pp.which') });
}

export function pairCard([kind, name, caps]) {
  let card = null;
  const end = () => { window.removeEventListener('gamepadconnected', came); card.close(); };
  const came = (e) => { end(); const n = padName(e.gamepad && e.gamepad.id); toast(n ? t('pp.came', { name: n }) : t('pp.cameAny'), 5000); };
  const open = () => api.bluetoothOpen().catch((e) => { console.error(e); toast(t('pp.fail'), 5000); });
  const how = t('pp.how.' + kind + (kind === '8bitdo' && onMac() ? 'Mac' : ''));
  card = holdCard({ title: name || t('pp.' + kind), byItself: false, buttons: [[t('pp.open'), open], [t('launch.close'), end]], back: end });
  card.add(h('div', { class: 'pp-caps', role: 'img', 'aria-label': caps.join(' + ') }, pills(caps)));
  card.add(h('p', { class: 'pp-how' }, how));
  card.add(h('p', null, t('pp.then')));
  window.addEventListener('gamepadconnected', came);
}
