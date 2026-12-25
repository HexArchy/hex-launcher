// No network (src/online.rs watches it): `state.offline`, and what is to be done once when it is back. Unknown counts as "there is one".
import { api, onBackendEvent } from './ipc.js';
import { state, set, subscribe } from './state.js';

let backAt = 0;
/** `fn` runs each time the network comes back. Screens fill in what they are missing and leave the focus where it is. */
export const onNetworkBack = (fn) => subscribe((keys) => { if ((keys.has('offline') || keys.has('answersAt')) && !state.offline) fn(); });

/** The stores answer again, and the PC never saw its network go: the line behind the router was down, a hotel waited for its sign-in. The same as a
 *  network that is back, unless it has just come back. */
export function answersAgain(now = Date.now()) {
  if (!state.offline && now - backAt > 60000) { backAt = now; set({ answersAt: now }); }
}

export function bindOffline() {
  const say = (gone) => { if (!!gone !== state.offline) { if (!gone) backAt = Date.now(); set({ offline: !!gone }); } };
  onBackendEvent('network-gone', (gone) => { if (gone || state.offline) say(gone); else answersAgain(); });   // "not gone" though it never was: the internet behind it is back
  api.networkGone().then(say).catch((e) => console.error(e));
}
