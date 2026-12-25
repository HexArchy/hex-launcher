// Steam account switcher (UI side). The backend (hex-accounts/steamswitch.rs) reads the accounts Steam remembers and restarts
// Steam with another one. No password is handled here: if Steam needs one it shows its own window. Text goes in via textContent only.
import { h, focusedButton } from './dom.js';
import { api, onSteamAccountsChanged } from './ipc.js';
import { state, set, gameById, feature, isChild } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { openMenu } from './parts/menu.js';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let loading = null;

/** The accounts on this PC (cached in state; asks once, `force` asks again). */
export function loadSteamAccounts(force = false) {
  if (loading && !force) return loading;
  loading = api.steamAccounts().then((v) => { set({ steamAcc: v || { available: false, accounts: [] } }); return state.steamAcc; })
    .catch((e) => { console.error(e); set({ steamAcc: { available: false, accounts: [] } }); return state.steamAcc; })
    .finally(() => { setTimeout(() => { loading = null; }, steamList().length ? 4000 : 300); });
  return loading;
}

/** Who is signed in right now, without the pictures and numbers (they stay as they were): what Play waits for. */
async function lookAtAccounts() {
  const v = await api.steamAccounts(true).catch(() => null);
  if (!v) return;
  const old = new Map(steamList().map((a) => [a.steamId, a]));
  // the numbers come from the full list, so an account that is new here needs it
  if ((v.accounts || []).some((a) => !old.has(a.steamId))) { loadSteamAccounts(true); }
  set({ steamAcc: { ...v, accounts: (v.accounts || []).map((a) => { const o = old.get(a.steamId); return o ? { ...a, avatar: o.avatar, games: o.games } : a; }) } });
}

export const steamList = () => (state.steamAcc && state.steamAcc.available ? state.steamAcc.accounts : []);
export const steamActive = () => steamList().find((a) => a.active) || null;
/** Switching makes sense with at least two accounts, and only where Steam may be restarted (not in Steam Deck's Game Mode). */
export const canSwitchSteam = () => steamList().length > 1 && feature('steamSwitch');

export function bindSteamEvents() {
  onSteamAccountsChanged((v) => { if (v) { forgetOwners(); set({ steamAcc: v, steamVer: state.steamVer + 1 }); } });
}

/** A round avatar that fills its circle; without a picture the first letter. */
export function avatarEl(a, cls = '') {
  const box = h('span', { class: 'swav' + (cls ? ' ' + cls : '') });
  if (a.avatar) { const im = h('img', { src: a.avatar, alt: '', draggable: 'false' }); im.addEventListener('error', () => im.remove()); box.append(im); }
  box.append(h('b', null, [...(a.name || '?')][0].toUpperCase()));
  return box;
}

const ERR = { 'shutdown-timeout': 'sw.err.timeout', 'shutdown-failed': 'sw.err.timeout', 'game-running': 'sw.err.game', 'busy': 'sw.err.busy', 'start-failed': 'sw.err.start', 'no-steam': 'sw.err.nosteam' };
const errText = (e) => t(ERR[String(e)] || 'sw.err.other');

/**
 * Switch Steam to `acc`; with `play` (a game id) that game starts once the account is signed in.
 * Resolves true when the switch went through (and the game, if asked, was started).
 */
export async function switchSteam(acc, { play } = {}) {
  if (state.steamBusy) { toast(t('sw.err.busy')); return false; }
  if (!acc || acc.active) { toast(t('sw.already', { name: acc ? acc.name : '' })); return false; }
  set({ steamBusy: true });
  const tile = play && (gameById(play) || { id: play }).id;   // the launch state lives under the tile, `play` may be another copy of it
  if (play) set({ running: { ...state.running, [tile]: 'launching' } });
  toast(t('sw.switching', { name: acc.name }));
  let ok = false;
  try {
    const r = await api.steamSwitch(acc.steamId, play || null);
    if (r.status === 'login') toast(t('sw.login', { name: acc.name }));
    else { toast(play && r.played ? t('sw.donePlay', { name: acc.name }) : t('sw.done', { name: acc.name })); ok = true; }
    if (play && !r.played && state.running[tile] === 'launching') { const rn = { ...state.running }; delete rn[tile]; set({ running: rn }); }
  } catch (e) {
    console.error(e);
    toast(errText(e));
    if (play && state.running[tile] === 'launching') { const rn = { ...state.running }; delete rn[tile]; set({ running: rn }); }
  }
  set({ steamBusy: false });
  loadSteamAccounts(true);
  return ok;
}

/** Menu items "<name>" with a mark on the signed-in one; an account without a stored login says Steam will ask for the password itself. */
export function steamAccountItems({ play } = {}) {
  return steamList().map((a) => ({
    label: a.name + (a.remembered ? '' : '  ·  ' + t('sw.needsPw')), check: !!a.active,
    run: () => (a.active ? toast(t('sw.already', { name: a.name })) : switchSteam(a, { play })),
  }));
}

/** The account-chooser menu of a Steam game ("…" menu and Settings). */
export function openSteamAccountMenu(anchor) {
  if (!canSwitchSteam()) { toast(t('sw.only')); return; }
  openMenu(anchor, steamAccountItems(), { title: t('sw.title') });
}

// ---- owner of an installed game (appmanifest LastOwner)
const owners = new Map();   // game id -> Promise<owner | null>
export function ownerOf(id) {
  if (!owners.has(id)) {
    const p = api.steamGameOwner(id).catch(() => null);
    owners.set(id, p);
    setTimeout(() => { if (owners.get(id) === p) owners.delete(id); }, 10000);
  }
  return owners.get(id);
}
const READY_MS = 3000;   // after the sign-in Steam needs a moment before it takes a start (as in steamswitch.rs)
export const forgetOwners = () => owners.clear();

/**
 * Before Play on a Steam game: when another account owns it, ask "switch and play?". Resolves true to go on with the plain launch
 * (the game is not another account's, or the user chose to play here), false when the switch took over or the user cancelled.
 * `own`: the game has a start of its own (joining a friend), which the switch would not know: it only changes the account, and true follows.
 */
export async function steamPlayGate(g, still = () => true, own = false) {
  const pressedAt = performance.now();
  if (g.source !== 'steam' || !g.installed || isChild()) return true;
  if (state.steamBusy) { toast(t('sw.err.busy')); return false; }
  // fresh: the user may have switched inside Steam itself. Both at once, and a slow disk does not hold the game back.
  const late = sleep(1500).then(() => null), owner = canSwitchSteam() ? ownerOf(g.id) : null;
  await Promise.race([lookAtAccounts(), late]);
  if (!canSwitchSteam()) return true;
  const o = await Promise.race([owner || ownerOf(g.id), late]);
  if (!o || (steamActive() && steamActive().steamId === o.steamId)) return true;
  const acc = steamList().find((a) => a.steamId === o.steamId);
  if (!acc) return true;
  if (!still()) return false;   // given up meanwhile
  const me = steamActive();
  const choice = await new Promise((resolve) => {
    openMenu(focusedButton(), [
      { label: t('ask.cancel'), run: () => resolve('cancel') },
      { label: t('sw.as', { name: o.name }), run: () => resolve('switch') },
      { label: me ? t('sw.as', { name: me.name }) : t('sw.askHere'), run: () => resolve('here') },
    ], { title: t('sw.ask', { name: o.name }), index: 1, pressedAt, onclose: () => setTimeout(() => resolve('cancel'), 0) });
  });
  if (choice === 'here') return true;
  if (choice !== 'switch') return false;
  if (!own) { await switchSteam(acc, { play: g.id }); return false; }
  if (!await switchSteam(acc)) return false;
  await sleep(READY_MS);
  return true;
}

const FORGET_ERR = { 'steam-running': 'sw.forget.running', 'active-account': 'sw.forget.active' };
/** Remove a saved Steam sign-in from this PC (Steam must be closed, and it is never the active account). */
export async function forgetSteam(acc) {
  try { await api.steamForget(acc.steamId); toast(t('sw.forgot', { name: acc.name })); loadSteamAccounts(true); return true; }
  catch (e) { console.error(e); toast(t(FORGET_ERR[String(e)] || 'sw.err.other')); return false; }
}
