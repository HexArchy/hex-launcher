// The displays Hex may go full screen on (src/fullscreen.rs). `offered`: there is something to choose. The last answer is kept for the pages.
import { api } from './ipc.js';
import { isChild } from './state.js';

let choice = { offered: false, screens: [] };
export const fullScreenChoice = () => choice;
export async function askDisplays() {
  if (isChild()) return;
  try { choice = await api.fullScreenDisplays() || choice; } catch (e) { console.error(e); }
}
