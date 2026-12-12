// User-level actions: call the backend, update optimistic state, report errors in Russian.
import { api, onGameState, onLibraryChanged, onComponentProgress, onPrepareProgress, onAccountChanged } from './ipc.js';
import { unitPx } from './scale.js';
import { state, set, setLibrary, gameById, currentSettings } from './state.js';
import { toast } from './parts/toast.js';
import { openMenu, openSub } from './parts/menu.js';
import { sourceApp, sourceName } from './util.js';
import { t } from './i18n.js';
import { askText } from './parts/ask.js';
import { steamPlayGate } from './steam.js';

const quiet = (e) => /AlreadyRunning|already/i.test(String(e));

export async function play(id) {
  const g = gameById(id);
  if (!g) return;
  if (!g.installed) return install(id);
  if (state.running[id]) return;
  if (!(await steamPlayGate(g))) return;   // a game of another Steam account: offer to switch first
  if (state.running[id]) return;
  set({ running: { ...state.running, [id]: 'launching' } });
  try {
    await api.play(id);
  } catch (e) {
    const r = { ...state.running }; delete r[id]; set({ running: r });
    if (!quiet(e)) { console.error(e); toast(t('toast.playFail', { t: g.title })); }
  }
}

export async function install(id) {
  const g = gameById(id);
  if (!g) return;
  try { const kind = await api.install(id); toast(t(kind === 'launcher' ? 'toast.installLauncher' : 'toast.installOpen', { t: g.title })); }
  catch (e) { console.error(e); toast(t('toast.installFail', { t: g.title })); }
}

export async function openLauncher(source) {
  try { await api.openLauncher(source); }
  catch (e) { console.error(e); toast(t('toast.launcherFail', { app: sourceApp(source) })); }
}

export async function openFolder(id) {
  try { await api.openFolder(id); }
  catch (e) { console.error(e); toast(t('toast.folderFail')); }
}

export async function toggleFavorite(id) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setFavorite(id, !g.favorite); }
  catch (e) { console.error(e); toast(t('toast.favFail')); }
}

export async function setHidden(id, hidden) {
  const g = gameById(id);
  if (!g) return;
  try {
    await api.setHidden(id, hidden);
    toast(t(hidden ? 'toast.hidden' : 'toast.unhidden', { t: g.title }));
  } catch (e) { console.error(e); toast(t('toast.hideFail')); }
}

export async function refresh({ silent = false } = {}) {
  if (state.refreshing) return;
  set({ refreshing: true });
  try { setLibrary(await api.refresh()); if (!silent) toast(t('toast.refreshed')); return true; }
  catch (e) { console.error(e); if (!silent) toast(t('toast.refreshFail')); return false; }
  finally { set({ refreshing: false }); }
}

/** Patch one or more settings and persist the full object. */
export async function patchSettings(patch) {
  if ('onboarded' in patch) { const { onboarded, ...rest } = patch; patch = { ...rest, setupDone: onboarded }; }
  try { state.settings = await api.setSettings(currentSettings(patch)); set({ settings: { ...state.settings } }); }
  catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

export async function loadComponents() {
  try { const list = await api.getComponents(); set({ components: Object.fromEntries(list.map((c) => [c.id, c])) }); } catch (e) { console.error(e); }
}

export async function installComponent(id) {
  try { const c = await api.installComponent(id); set({ components: { ...state.components, [id]: c } }); }
  catch (e) { console.error(e); toast(t('toast.compFail')); }
}

export async function removeComponent(id) {
  try { const c = await api.removeComponent(id); set({ components: { ...state.components, [id]: c } }); await patchSettings({ aiUpscale: false }); }
  catch (e) { console.error(e); }
}

export function bindBackendEvents() {
  onLibraryChanged((p) => setLibrary(p));
  onPrepareProgress((p) => set({ prepare: p }));
  onAccountChanged((a) => putAccount(a));
  onComponentProgress((c) => {
    const was = state.components[c.id];
    set({ components: { ...state.components, [c.id]: c } });
    // a download the user started just finished: switch the enhancement on
    if (c.state === 'ready' && was && was.state === 'downloading' && !state.settings.aiUpscale) patchSettings({ aiUpscale: true });
  });
  onGameState(({ id, state: st }) => {
    const r = { ...state.running };
    if (st === 'stopped') delete r[id]; else r[id] = st;
    set({ running: r });
  });
}

/** Stop a running component download (falls back to remove_component, which also stops it). */
export async function cancelComponent(id) {
  try { const c = await api.cancelComponent(id); set({ components: { ...state.components, [id]: c } }); }
  catch { try { const c = await api.removeComponent(id); set({ components: { ...state.components, [id]: c } }); } catch (e) { console.error(e); } }
}

/** Show or hide one launcher everywhere (home tabs, library, search). */
export async function setLauncherEnabled(source, on) {
  const off = new Set(state.settings.disabledSources || []);
  if (on) off.delete(source); else off.add(source);
  if (!on && state.launcher === source) set({ launcher: null });
  await patchSettings({ disabledSources: [...off] });
}

/** Windows autostart is a setting; the backend writes the per-user Run entry. */
export async function setAutostart(on) {
  await patchSettings({ autostart: !!on });
  if (on && !state.settings.autostart) toast(t('toast.autostartFail'));   // the backend reports the real state
}

// ---- store accounts (sign-in happens in the backend's own window on the store's site; the UI only shows state)

function putAccount(a) {
  if (!a || !a.source) return;
  const has = state.accounts.some((x) => x.source === a.source);
  set({ accounts: has ? state.accounts.map((x) => (x.source === a.source ? a : x)) : [...state.accounts, a] });
}

export async function loadAccounts() {
  try { set({ accounts: (await api.getAccounts()) || [] }); } catch (e) { console.error(e); }
}

/** Opens the store's login window and resolves when it is closed (signed in, cancelled or failed). */
export async function accountSignIn(source) {
  const cur = state.accounts.find((a) => a.source === source);
  if (cur) putAccount({ ...cur, state: 'signingIn', error: null });
  try {
    const a = await api.signIn(source);
    putAccount(a);
    if (a && a.state === 'signedIn' && !(cur && cur.state === 'signedIn')) toast(t('toast.signedIn', { name: sourceName(source) }));
  } catch (e) { console.error(e); if (cur) putAccount(cur); toast(t('toast.accFail')); }
}
export async function accountCancel() { try { await api.cancelSignIn(); } catch (e) { console.error(e); } }
export async function accountSignOut(source) {
  try { putAccount(await api.signOut(source)); toast(t('toast.signedOut', { name: sourceName(source) })); }
  catch (e) { console.error(e); toast(t('toast.accFail')); }
}
export async function accountSync(source) {
  try { putAccount(await api.syncAccount(source)); } catch (e) { console.error(e); toast(t('toast.accFail')); }
}
export async function openDownload(source) {
  try { await api.openStoreDownload(source); } catch (e) { console.error(e); toast(t('toast.downloadFail')); }
}

// ---- quit a running game: polite close first, then (after 5 s and only on the user's say-so) force

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quitting = new Set();

export async function quitGame(id) {
  const g = gameById(id);
  if (!g || quitting.has(id) || !state.running[id]) return;
  quitting.add(id);
  try {
    let n;
    try { n = await api.quitGame(id, false); } catch (e) { console.error(e); toast(t('toast.quitFail')); return; }
    let ask = false;
    if (!n) {   // no visible window to ask: processes may still be there (background / windowless game)
      let procs = 0;
      try { procs = await api.gameProcessCount(id); } catch { /* treat as none */ }
      if (!procs) { toast(t('toast.quitNothing')); return; }
      ask = true;
    }
    for (let i = 0; i < 10 && !ask; i++) {     // 5 s
      await sleep(500);
      let left = 1;
      try { left = await api.gameProcessCount(id); } catch { /* keep waiting */ }
      if (!left || !state.running[id]) return;
    }
    openMenu(null, [
      { label: t('quit.force'), run: () => forceQuit(id) },
      { label: t('quit.wait'), run: () => {} },
    ], { at: { x: innerWidth / 2 - 260 * unitPx(), y: innerHeight * 0.4 }, title: t('quit.ask') });
  } finally { quitting.delete(id); }
}

async function forceQuit(id) {
  try {
    await api.quitGame(id, true);
    await sleep(1500);
    if (state.running[id] && (await api.gameProcessCount(id).catch(() => 1)) > 0) toast(t('toast.quitStill'));
  } catch (e) { console.error(e); toast(t('toast.quitFail')); }
}

// ---- play status and collections

export async function setStatus(id, status) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setStatus(id, status); toast(status ? t('toast.status', { t: g.title, s: t('st.' + status) }) : t('toast.statusOff', { t: g.title })); }
  catch (e) { console.error(e); toast(t('toast.collFail')); }
}

export async function toggleCollection(id, name, on) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setInCollection(id, name, on); toast(t(on ? 'toast.collAdd' : 'toast.collDel', { t: g.title, c: name })); }
  catch (e) { console.error(e); toast(t('toast.collFail')); }
}

/** Ask for a name, create the collection and (when `id` is given) put that game into it. */
export async function newCollection(id) {
  const raw = await askText({ title: t('coll.newTitle'), hint: t('coll.newHint'), placeholder: t('coll.placeholder'), okLabel: t('coll.create'), maxLength: 40 });
  if (!raw) return;
  try {
    const name = await api.createCollection(raw);
    if (id) await api.setInCollection(id, name, true);
    toast(t('toast.collNew', { c: name }));
  } catch (e) { console.error(e); toast(t('toast.collFail')); }
}

export async function removeCollection(name) {
  try { await api.deleteCollection(name); toast(t('toast.collRemoved', { c: name })); }
  catch (e) { console.error(e); toast(t('toast.collFail')); }
}

// ---- launch options, verify files, uninstall (through the game's launcher)

const MANAGED = ['steam', 'gog'];   // launchers with a link for it (backend: launchopts.rs manage_uri)
export const canManage = (g) => !!g.installed && MANAGED.includes(g.source);

export async function launchOptionsMenu(id) {
  const g = gameById(id);
  if (!g) return;
  let info;
  try { info = await api.getLaunchOptions(id); } catch (e) { console.error(e); toast(t('lo.loadFail')); return; }
  showLaunchMenu(g, info);
}

function showLaunchMenu(g, info) {
  const items = [
    { label: t('lo.args', { v: info.args ? (info.args.length > 40 ? info.args.slice(0, 40) + '…' : info.args) : t('lo.none') }), run: () => editArgs(g, info) },
    { label: t('lo.exe', { v: info.exe || t('lo.auto') }), run: () => pickExe(g, info) },
  ];
  if (info.args || info.exe) items.push({ label: t('lo.reset'), run: () => saveLaunch(g, { ...info, args: '', exe: null }) });
  openSub(items, t('menu.launch') + ': ' + g.title);
}

async function editArgs(g, info) {
  const hint = t('lo.argsHint') + (info.exe || info.argsDirect ? '' : '  ' + t('lo.argsHintUri'));
  const v = await askText({ title: t('lo.argsTitle'), hint, placeholder: '-windowed', okLabel: t('lo.save'), maxLength: 1000, value: info.args });
  if (v == null) return showLaunchMenu(g, info);
  saveLaunch(g, { ...info, args: v });
}

function pickExe(g, info) {
  if (!info.exes.length) { toast(t('lo.noExes')); return showLaunchMenu(g, info); }
  openSub([{ label: t('lo.auto'), check: !info.exe, run: () => saveLaunch(g, { ...info, exe: null }) },
    ...info.exes.map((x) => ({ label: x, check: info.exe === x, run: () => saveLaunch(g, { ...info, exe: x }) }))], t('lo.exeTitle'));
}

async function saveLaunch(g, next) {
  try { await api.setLaunchOptions(g.id, next.args, next.exe); toast(t('lo.saved')); showLaunchMenu(g, next); }
  catch (e) { console.error(e); toast(t('lo.fail')); }
}

export async function verifyGame(id) {
  const g = gameById(id);
  if (!g) return;
  try { await api.gameVerify(id); toast(g.source === 'steam' ? t('verify.steam', { t: g.title }) : t('verify.page', { t: g.title, app: sourceApp(g.source) })); }
  catch (e) { console.error(e); toast(t('verify.fail')); }
}

export function uninstallGame(id) {
  const g = gameById(id);
  if (!g) return;
  openSub([{ label: t('uninstall.do'), run: () => doUninstall(g) }, { label: t('ask.cancel'), run: () => {} }], t('uninstall.ask', { t: g.title }));
}

async function doUninstall(g) {
  try { await api.gameUninstall(g.id); toast(g.source === 'steam' ? t('uninstall.steam', { t: g.title }) : t('uninstall.page', { t: g.title, app: sourceApp(g.source) })); }
  catch (e) { console.error(e); toast(t('uninstall.fail')); }
}
