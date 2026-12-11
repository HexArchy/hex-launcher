// User-level actions: call the backend, update optimistic state, report errors in Russian.
import { api, onGameState, onLibraryChanged } from './ipc.js';
import { state, set, setLibrary, gameById, currentSettings } from './state.js';
import { toast } from './parts/toast.js';
import { SOURCE_APP } from './util.js';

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
    if (!quiet(e)) { console.error(e); toast(`Не удалось запустить «${g.title}»`); }
  }
}

export async function install(id) {
  const g = gameById(id);
  if (!g) return;
  try { await api.install(id); toast(`Открываю установку «${g.title}»`); }
  catch (e) { console.error(e); toast(`Не удалось открыть установку «${g.title}»`); }
}

export async function openLauncher(source) {
  try { await api.openLauncher(source); }
  catch (e) { console.error(e); toast(`Не удалось открыть ${SOURCE_APP[source] || 'лаунчер'}`); }
}

export async function openFolder(id) {
  try { await api.openFolder(id); }
  catch (e) { console.error(e); toast('Папка игры недоступна'); }
}

export async function toggleFavorite(id) {
  const g = gameById(id);
  if (!g) return;
  try { await api.setFavorite(id, !g.favorite); }
  catch (e) { console.error(e); toast('Не удалось изменить избранное'); }
}

export async function setHidden(id, hidden) {
  const g = gameById(id);
  if (!g) return;
  try {
    await api.setHidden(id, hidden);
    toast(hidden ? `«${g.title}» скрыта из библиотеки` : `«${g.title}» снова видна`);
  } catch (e) { console.error(e); toast('Не удалось изменить видимость'); }
}

export async function refresh() {
  if (state.refreshing) return;
  set({ refreshing: true });
  try { setLibrary(await api.refresh()); toast('Библиотека обновлена'); }
  catch (e) { console.error(e); toast('Не удалось обновить библиотеку'); }
  finally { set({ refreshing: false }); }
}

/** Patch one or more settings and persist the full object. */
export async function patchSettings(patch) {
  try { state.settings = await api.setSettings(currentSettings(patch)); set({ settings: { ...state.settings } }); }
  catch (e) { console.error(e); toast('Не удалось сохранить настройки'); }
}

export function bindBackendEvents() {
  onLibraryChanged((p) => setLibrary(p));
  onGameState(({ id, state: st }) => {
    const r = { ...state.running };
    if (st === 'stopped') delete r[id]; else r[id] = st;
    set({ running: r });
  });
}
