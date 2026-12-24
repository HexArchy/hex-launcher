// Playing from another PC: which PCs offer a game, for the "..." menu of a game and Settings. The words and the launch itself are in
// parts/streamplay.js, loaded when somebody uses it. Nothing here shows for a user without Moonlight, a host program, a second PC or the
// GeForce NOW app.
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

/** Stores whose games GeForce NOW can hold. Whether it has this one only the service knows. */
const CLOUD_STORES = new Set(['steam', 'epic', 'gog', 'ubisoft', 'xbox', 'battlenet', 'ea']);
const cloud = () => (state.streaming && state.streaming.view.cloud) || null;

/** How GeForce NOW stands in a game's menu: 'play' (the user has a shortcut to it there), 'open' (only the app, for a game that is not
 * installed here), or null. */
export function cloudOf(g) {
  const c = cloud();
  if (!c) return null;
  if (c.games.includes(g.id)) return 'play';
  return CLOUD_STORES.has(g.source) && !isReady(g) ? 'open' : null;
}

/** The sentence of "will it run here", with GeForce NOW named when this PC is too weak and the app is here. `id`: a tile, or null in the store. */
export function withCloud(text, fit, id = null) {
  const v = fit.verdict, no = !!v && v.level === 'no' && ['graphics', 'processor', 'memory', 'videoMemory'].includes(v.parts[0]);
  const c = no && cloud();
  return c ? t(id && c.games.includes(id) ? 'gfn.fitHas' : 'gfn.fit', { fit: text }) : text;
}

/** The row of a game's menu, or null. `sub(list, title)` opens a second list. */
export function streamItem(g, sub) {
  const list = offersOf(g), far = cloudOf(g);
  const sky = far && { label: t('gfn.' + far), desc: t('gfn.' + far + 'Hint'), run: () => import('./parts/streamplay.js').then((m) => m.playCloud(g)) };
  if (!list.length) return sky;
  const start = ({ pc, how }) => import('./parts/streamplay.js').then((m) => m.playFrom(g, pc, how));
  const row = (o) => ({ label: t('sm.from.' + o.how, { pc: o.pc.name }), run: () => start(o) });
  if (list.length === 1 && !sky) return row(list[0]);
  const label = t(sky ? 'gfn.any' : 'sm.fromAny');
  return { label, run: () => sub([...list.map(row), ...(sky ? [sky] : [])], label) };
}

export function bindStream() {
  let timer = 0;
  const again = (ms) => { clearTimeout(timer); timer = setTimeout(loadStream, ms); };
  again(START_DELAY);
  onSyncChanged(() => { if (state.streaming) again(1500); });
  // a game was installed or found: the lists are made of tiles
  subscribe((keys) => { if (keys.has('libVer') && state.streaming && state.streaming.view.pcs.length) again(2000); });
}
