// User-level actions: call the backend, update optimistic state, report errors in Russian.
import { api, onGameState, onLibraryChanged, onComponentProgress } from './ipc.js';
import { state, set, setLibrary, gameById, currentSettings } from './state.js';
import { toast } from './parts/toast.js';
import { sourceApp } from './util.js';
import { t } from './i18n.js';

const quiet = (e) => /AlreadyRunning|already/i.test(String(e));

export async function play(id) {
  const g = gameById(id);
  if (!g) return;
  if (!g.installed) return install(id);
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
  try { await api.install(id); toast(t('toast.installOpen', { t: g.title })); }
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
  try { setLibrary(await api.refresh()); if (!silent) toast(t('toast.refreshed')); }
  catch (e) { console.error(e); toast(t('toast.refreshFail')); }
  finally { set({ refreshing: false }); }
}

/** Patch one or more settings and persist the full object. */
export async function patchSettings(patch) {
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
