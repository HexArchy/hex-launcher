// Friends: state + actions shared by the panel (views/friends.js), the wizard step and the Settings page.
// The data is the merged list of the accounts the user signed in with; there is no chat anywhere (only deep links that open the platform's own client).
import { api, onFriendsChanged } from './ipc.js';
import { state, set } from './state.js';
import { toast } from './parts/toast.js';
import { t } from './i18n.js';
import { normalize } from './util.js';
import { accountSignIn } from './actions.js';
import { askText } from './parts/ask.js';

export const FRIEND_PLATFORMS = ['steam', 'xbox', 'epic', 'ea'];
const NAMES = { steam: 'Steam', xbox: 'Xbox', epic: 'Epic Games', ea: 'EA' };
export const platformName = (p) => NAMES[p] || p;

/** The two numbers of the top-bar icon (no list, no network: the backend answers from its cache). */
export async function loadFriendsCount() {
  try { set({ friends: (await api.friendsCount()) || { enabled: false, inGame: 0, online: 0 } }); } catch (e) { console.error(e); }
}

export async function loadFriendsCfg() {
  try { set({ friendsCfg: await api.friendsGetConfig() }); } catch (e) { console.error(e); }
}

/** { enabled } or { platform, on }. Switching something off removes its friends from the disk (backend). */
export async function setFriendsCfg(patch) {
  try { set({ friendsCfg: await api.friendsSetConfig(patch) }); await loadFriendsCount(); }
  catch (e) { console.error(e); toast(t('toast.saveFail')); }
}


/** First sign-in (nothing was connected before): the master "show friends" switch comes on by itself. */
async function autoEnable(wasAny) {
  const c = state.friendsCfg;
  if (!wasAny && c && !c.enabled && c.platforms.some((p) => p.connected)) await setFriendsCfg({ enabled: true });
}
const anyConnected = () => !!(state.friendsCfg && state.friendsCfg.platforms.some((p) => p.connected));

/** The optional Steam Web API key: it reads friends of hidden profiles without a Steam sign-in. Stored by the backend only. */
export async function loadSteamKey() {
  try { const x = await api.getExtrasSettings(); set({ steamKeySet: !!(x && x.hasKey) }); } catch (e) { console.error(e); }
}
export async function askSteamKey() {
  const v = await askText({ title: t('set.x.keyAsk'), hint: t('set.x.keyAskHint'), okLabel: t('lo.save'), maxLength: 32 });
  if (!v) return;
  const was = anyConnected();
  try { const x = await api.setExtrasSettings({ key: v }); set({ steamKeySet: !!(x && x.hasKey) }); }
  catch (e) { console.error('extras settings rejected'); toast(t('set.x.keyBad')); return; }
  await loadFriendsCfg();
  await autoEnable(was);
  await loadFriendsCount();
}
export async function clearSteamKey() {
  try { const x = await api.setExtrasSettings({ key: '' }); set({ steamKeySet: !!(x && x.hasKey) }); }
  catch (e) { console.error(e); toast(t('toast.saveFail')); return; }
  await loadFriendsCfg(); await loadFriendsCount();
}
export const openSteamKeyHelp = () => api.shopOpenExternal('https://steamcommunity.com/dev/apikey').catch((e) => { console.error(e); toast(t('store.openFail')); });
let xboxBusy = false;
export const isXboxBusy = () => xboxBusy;
/** The sign-in window of Microsoft opens in the backend; resolves when it is closed. */
export async function xboxSignIn() {
  if (xboxBusy) return;
  xboxBusy = true;
  set({ friendsCfg: state.friendsCfg ? { ...state.friendsCfg, xboxBusy: true } : state.friendsCfg });
  try {
    const was = state.friendsCfg && state.friendsCfg.platforms.find((p) => p.platform === 'xbox');
    const wasAny = anyConnected();
    const c = await api.friendsXboxSignIn();
    set({ friendsCfg: c });
    const now = c.platforms.find((p) => p.platform === 'xbox');
    if (now && now.connected && !(was && was.connected)) { toast(t('toast.signedIn', { name: 'Xbox' })); await setFriendsCfg({ platform: 'xbox', on: true }); await autoEnable(wasAny); }
  } catch (e) { console.error(e); toast(t('toast.accFail')); await loadFriendsCfg(); }
  xboxBusy = false;
  await loadFriendsCount();
}
/** The platform's normal sign-in: Xbox has its own window; Steam, Epic and EA use the same store sign-in as the Accounts page. */
export async function friendSignIn(platform) {
  if (platform === 'xbox') return xboxSignIn();
  const wasAny = anyConnected();
  await accountSignIn(platform);
  await loadFriendsCfg();
  const now = state.friendsCfg && state.friendsCfg.platforms.find((p) => p.platform === platform);
  if (now && now.connected) { await setFriendsCfg({ platform, on: true }); await autoEnable(wasAny); }   // just signed in: its friends are read at once
  await loadFriendsCount();
}
export async function xboxCancel() { try { await api.friendsXboxCancel(); } catch (e) { console.error(e); } }
export async function xboxSignOut() {
  try { set({ friendsCfg: await api.friendsXboxSignOut() }); toast(t('toast.signedOut', { name: 'Xbox' })); await loadFriendsCount(); }
  catch (e) { console.error(e); toast(t('toast.accFail')); }
}

export function bindFriendsEvents() {
  onFriendsChanged((c) => { if (c) set({ friends: c }); if (state.friendsCfg) loadFriendsCfg(); });   // also tells when the Web API key was found to see the list
  loadFriendsCount();
}

export const openFriends = () => set({ overlay: 'friends' });

const key = (s) => normalize(String(s || '')).replace(/[™®©]/g, '').replace(/[^\p{L}\p{N}]+/gu, '');

/** The library game a friend is playing, when the user owns it: by Steam appid, else by title. */
// id and normalised-title indexes of the live library, rebuilt only when the game list or the disabled sources change
let idx = { games: null, off: null, byId: null, byTitle: null };
function libIndex() {
  const off = state.settings.disabledSources || [];
  if (idx.games !== state.games || idx.off !== off) {
    const byId = new Map(), byTitle = new Map();
    for (const g of state.games) {
      if (g.owned === false || off.includes(g.source)) continue;
      byId.set(g.id, g);
      const k = key(g.title);
      if (k && !byTitle.has(k)) byTitle.set(k, g);
    }
    idx = { games: state.games, off, byId, byTitle };
  }
  return idx;
}
export function ownedGameFor(fg) {
  if (!fg) return null;
  const { byId, byTitle } = libIndex();
  if (fg.appid) { const g = byId.get('steam:' + fg.appid); if (g) return g; }
  const k = key(fg.title);
  return k ? byTitle.get(k) || null : null;
}

/** Picture candidates for a friend's game, best first. The tile is wide (about 2.1 : 1) and always filled:
 *  the Steam header (logo and subject already framed for that shape; the appid is known or was found by title), then the library's
 *  own hero or cover for a game the user owns (an unmatched title gets no guessed picture). Nothing loads: the caller shows the platform mark. */
export function gameArtSources(fg, imgUrl) {
  const out = [];
  if (fg && fg.appid) {
    out.push(`https://cdn.akamai.steamstatic.com/steam/apps/${fg.appid}/header.jpg`);
    out.push(`https://cdn.akamai.steamstatic.com/steam/apps/${fg.appid}/library_hero.jpg`);   // cropped to the tile by cover
  }
  const g = ownedGameFor(fg);
  if (g) {
    const hp = g.hero || (g.heroes && g.heroes[0] && g.heroes[0].path);
    if (hp) out.push(imgUrl(hp));
    if (g.cover) out.push(imgUrl(g.cover));
  }
  return out.filter(Boolean);
}
