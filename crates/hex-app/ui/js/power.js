// What the computer itself does: it runs from its battery, it woke up, a memory card came or went. Nothing of it is shown.
import { state, isOnboarded } from './state.js';
import { onBackendEvent } from './ipc.js';
import { refresh } from './actions.js';

let battery = false;
/** From the battery the page does the same things less often: css/base.css (html.battery), js/views/background.js, js/input.js. */
export const onBattery = () => battery;

function setBattery(on) {
  battery = !!on;
  document.documentElement.classList.toggle('battery', battery);
}

export function mountPower() {
  setBattery(state.env?.onBattery);
  onBackendEvent('power-source', setBattery);
  // the store has written its list by now; games on the card come and go with it
  onBackendEvent('drives-changed', () => { if (isOnboarded()) refresh({ silent: true }); });
}
