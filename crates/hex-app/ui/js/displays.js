// The displays Hex may go full screen on (src/fullscreen.rs). `offered`: there is something to choose. The last answer is kept for the pages.
import { api } from './ipc.js';
import { isChild, state } from './state.js';

let choice = { offered: false, screens: [], together: false };
export const fullScreenChoice = () => choice;
/** Games open where Hex is, not on the main display (src/samescreen.rs). */
export const sameScreen = () => choice.together && state.settings.sameScreen !== false;
export async function askDisplays() {
  if (isChild()) return;
  try { choice = await api.fullScreenDisplays() || choice; } catch (e) { console.error(e); }
}
