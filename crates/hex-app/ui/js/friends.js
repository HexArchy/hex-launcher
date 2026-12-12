// Friends: state + actions shared by the panel (views/friends.js), the wizard step and the Settings page.
// The data is the merged list of the accounts the user signed in with; there is no chat anywhere (only deep links that open the platform's own client).
import { api, onFriendsChanged } from './ipc.js';
import { state, set } from './state.js';
import { toast } from './parts/toast.js';
import { t } from './i18n.js';
import { normalize } from './util.js';

export const FRIEND_PLATFORMS = ['steam', 'xbox', 'epic'];
const NAMES = { steam: 'Steam', xbox: 'Xbox', epic: 'Epic Games' };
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

let xboxBusy = false;
export const isXboxBusy = () => xboxBusy;
/** The sign-in window of Microsoft opens in the backend; resolves when it is closed. */
export async function xboxSignIn() {
  if (xboxBusy) return;
  xboxBusy = true;
  set({ friendsCfg: state.friendsCfg ? { ...state.friendsCfg, xboxBusy: true } : state.friendsCfg });
  try {
    const was = state.friendsCfg && state.friendsCfg.platforms.find((p) => p.platform === 'xbox');
    const c = await api.friendsXboxSignIn();
    set({ friendsCfg: c });
    const now = c.platforms.find((p) => p.platform === 'xbox');
    if (now && now.connected && !(was && was.connected)) { toast(t('toast.signedIn', { name: 'Xbox' })); await setFriendsCfg({ platform: 'xbox', on: true }); }
  } catch (e) { console.error(e); toast(t('toast.accFail')); await loadFriendsCfg(); }
  xboxBusy = false;
  await loadFriendsCount();
}
export async function xboxCancel() { try { await api.friendsXboxCancel(); } catch (e) { console.error(e); } }
export async function xboxSignOut() {
  try { set({ friendsCfg: await api.friendsXboxSignOut() }); toast(t('toast.signedOut', { name: 'Xbox' })); await loadFriendsCount(); }
  catch (e) { console.error(e); toast(t('toast.accFail')); }
}

export function bindFriendsEvents() {
  onFriendsChanged((c) => { if (c) set({ friends: c }); });
  loadFriendsCount();
}

export const openFriends = () => set({ overlay: 'friends' });

const key = (s) => normalize(String(s || '')).replace(/[™®©]/g, '').replace(/[^\p{L}\p{N}]+/gu, '');

/** The library game a friend is playing, when the user owns it: by Steam appid, else by title. */
export function ownedGameFor(fg) {
  if (!fg) return null;
  const live = state.games.filter((g) => g.owned !== false && !(state.settings.disabledSources || []).includes(g.source));
  if (fg.appid) { const g = live.find((x) => x.id === 'steam:' + fg.appid); if (g) return g; }
  const k = key(fg.title);
  return k ? live.find((g) => key(g.title) === k) || null : null;
}

/** Picture candidates for a friend's game, best first: the library's own art, then the Steam header when the appid is known. */
export function gameArtSources(fg, imgUrl) {
  const out = [];
  const g = ownedGameFor(fg);
  if (g) {
    const hp = g.hero || (g.heroes && g.heroes[0] && g.heroes[0].path);
    if (hp) out.push(imgUrl(hp));
    if (g.cover) out.push(imgUrl(g.cover));
  }
  if (fg && fg.appid) out.push(`https://cdn.akamai.steamstatic.com/steam/apps/${fg.appid}/header.jpg`);
  return out.filter(Boolean);
}
