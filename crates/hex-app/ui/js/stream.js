// Playing from another PC: which PCs offer a game, for the "..." menu of a game and Settings. The words and the launch itself are in
// parts/streamplay.js, loaded when somebody uses it. Nothing here shows for a user without Moonlight, a host program or a second PC.
import { api, onSyncChanged } from './ipc.js';
import { state, set, subscribe, isReady } from './state.js';
import { t } from './i18n.js';

const START_DELAY = 5000;   // after the first screens and their pictures

/** state.streaming: `{ view, host }`, the answers of stream_view and vibepollo_status, or null before the first one. */
export async function loadStream() {
  try {
    const [view, host] = await Promise.all([api.streamView(), api.vibepolloStatus().catch(() => null)]);
    set({ streaming: { view, host } });
    return true;
  } catch (e) { console.error(e); return false; }
}
export const setStreamView = (view) => set({ streaming: { ...state.streaming, view } });
export const setStreamHost = (host) => set({ streaming: { ...state.streaming, host } });

/** Whether Settings has a page about it. */
export function streamUsed() {
  const s = state.streaming;
  return !!s && (s.view.client || s.view.others || !!(s.host && s.host.found));
}

/** How a game can be played from a PC: 'game' (by its name), 'hex', 'desktop', 'steam', or null. */
export function routeOf(pc, g) {
  if (pc.steam) return pc.has.includes(g.id) ? 'steam' : null;
  if (!pc.paired) return null;
  if (pc.games.includes(g.id)) return 'game';
  // a PC that does not say what it has: worth a try only for a game that is not here
  if (pc.known ? !pc.has.includes(g.id) : isReady(g)) return null;
  return pc.hex ? 'hex' : pc.desktop ? 'desktop' : null;
}

export const offersOf = (g) => ((state.streaming && state.streaming.view.pcs) || []).map((pc) => ({ pc, how: routeOf(pc, g) })).filter((o) => o.how);

/** The row of a game's menu, or null. `sub(list, title)` opens a second list. */
export function streamItem(g, sub) {
  const list = offersOf(g);
  if (!list.length) return null;
  const start = ({ pc, how }) => import('./parts/streamplay.js').then((m) => m.playFrom(g, pc, how));
  const row = (o) => ({ label: t('sm.from.' + o.how, { pc: o.pc.name }), run: () => start(o) });
  return list.length === 1 ? row(list[0]) : { label: t('sm.fromAny'), run: () => sub(list.map(row), t('sm.fromAny')) };
}

export function bindStream() {
  let timer = 0;
  const again = (ms) => { clearTimeout(timer); timer = setTimeout(loadStream, ms); };
  again(START_DELAY);
  onSyncChanged(() => { if (state.streaming) again(1500); });
  // a game was installed or found: the lists are made of tiles
  subscribe((keys) => { if (keys.has('libVer') && state.streaming && state.streaming.view.pcs.length) again(2000); });
}
