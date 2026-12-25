// Inviting a friend to a game and joining them: actions shared by the friends panel, the card and Settings. Hex never sends anything:
// it prepares a text, copies it and opens the platform's own chat.
import { api } from './ipc.js';
import { state, set, gameById, pageFromOverlay } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { play, quitForNext } from './actions.js';
import { openMenu } from './parts/menu.js';
import { isOutside } from './copies.js';
import { sourceName } from './util.js';

export const storeName = (p) => sourceName(p);

export async function setSocial(patch) {
  try { set({ friendsCfg: await api.socialSet(patch) }); return true; }
  catch (e) { console.error(e); toast(t('toast.saveFail')); return false; }
}

const JOIN_ERR = { gone: 'soc.e.gone', busy: 'soc.e.busy', 'not installed': 'soc.e.install', 'no copy': 'soc.e.install', network: 'soc.e.steam', rate: 'soc.e.steam', error: 'soc.e.steam', expired: 'soc.e.expired' };
export const joinError = (e) => t(JOIN_ERR[String(e && e.message ? e.message : e)] || 'soc.e.any');

/** Starts the friend's game in their session, with the launch screen and play time of a normal start. `gameId`: the Steam copy. */
export async function joinFriend(key, gameId) {
  const tile = gameById(gameId);
  const join = async () => { try { await api.socialJoin(key); } catch (e) { console.error(e); throw Object.assign(new Error('join'), { said: joinError(e) }); } };
  if (!tile) { toast(t('soc.e.install')); return; }
  if (state.running[tile.id]) { join().catch((e) => toast(e.said)); return; }   // the game runs already: Steam hands the session to it
  const c = tile.id === gameId ? tile : (tile.copies || []).find((x) => x.id === gameId);
  if (!c || !c.installed) { pageFromOverlay(tile.id); toast(t('soc.e.install'), 5000); return; }
  const others = Object.keys(state.running), other = others.length === 1 && state.running[others[0]] === 'running' && !isOutside(others[0]) && gameById(others[0]);
  if (other) { askClose(other, () => joinFriend(key, gameId)); return; }
  if (others.length) { toast(t('soc.e.busy')); return; }
  await playFromPanel(tile, tile.id === gameId ? null : { ...tile, id: c.id, source: c.source, installed: true, away: !!c.away }, join);
}

/** One game at a time: the running one is closed first, as by "Quit game", if the player says so. */
function askClose(other, next) {
  openMenu(null, [{ label: t('ask.cancel'), run: () => {} }, { label: t('soc.closeDo'), run: async () => {
    toast(t('play.closing'));
    if (await quitForNext(other.id)) next();
  } }], { title: t('soc.closeAsk', { t: other.title }), full: true });
}

/** Starts a game from the panel. play() may ask first (the account of Steam, newer saves): the panel stays until all is answered, so that "Cancel" leads back to it. */
export const playFromPanel = (tile, copy, start) => play(tile.id, null, copy, () => { if (state.overlay) set({ friendsFrom: null, overlay: null }); return start(); });

/** The invitation the user will send. No word about the friend. */
export function inviteText(c, session = null) {
  const a = storeName(c.mine), b = storeName(c.friend), v = c.verdict, out = [];
  if (v.kind === 'sameStore') out.push(t('soc.m.store', { g: c.title, p: storeName(v.store) }));
  else if (c.mine === c.friend) out.push(t('soc.m.same', { g: c.title, a }));
  else if (v.kind === 'together') out.push(t('soc.m.cross', { g: c.title, a, b }));
  else out.push(t('soc.m.plain', { g: c.title, a }));
  if (v.account) out.push(t('soc.m.account', { a: v.account }));
  if (session) out.push(t('soc.m.join', { l: session }));
  else if (c.link && (c.friend === c.mine || (v.kind === 'sameStore' && v.store === c.mine))) out.push(c.link);
  return out.join(' ');
}

export async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; }
  catch (e) { console.error(e); toast(t('soc.copyFail')); return false; }
}
