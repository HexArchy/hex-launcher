// Single entry point to the backend. Uses Tauri when window.__TAURI__ exists, otherwise mock.js.
// The shapes are the contract from docs/ARCHITECTURE.md. Do not call invoke() directly elsewhere.

export const isTauri = typeof window !== 'undefined' && !!window.__TAURI__;

let backend;
async function getBackend() {
  if (backend) return backend;
  if (isTauri) {
    backend = {
      invoke: (cmd, args) => window.__TAURI__.core.invoke(cmd, args),
      listen: (ev, fn) => window.__TAURI__.event.listen(ev, fn),
    };
  } else {
    const m = await import('./mock.js');
    backend = { invoke: m.mockInvoke, listen: m.mockListen };
  }
  return backend;
}

const call = async (cmd, args) => (await getBackend()).invoke(cmd, args);

export const api = {
  getLibrary: () => call('get_library'),
  refresh: () => call('refresh'),
  play: (id) => call('play', { id }),
  install: (id) => call('install', { id }),
  openLauncher: (source) => call('open_launcher', { source }),
  openFolder: (id) => call('open_folder', { id }),
  setFavorite: (id, favorite) => call('set_favorite', { id, favorite }),
  setHidden: (id, hidden) => call('set_hidden', { id, hidden }),
  getSettings: () => call('get_settings'),
  setSettings: (settings) => call('set_settings', { settings }),
  windowMinimize: () => call('window_minimize'),
  windowToggleMaximize: () => call('window_toggle_maximize'),
  windowClose: () => call('window_close'),
  windowIsMaximized: () => call('window_is_maximized'),
  windowSetFullscreen: (fullscreen) => call('window_set_fullscreen', { fullscreen }),
  getComponents: () => call('get_components'),
  installComponent: (id) => call('install_component', { id }),
  removeComponent: (id) => call('remove_component', { id }),
};

/** Subscribe to `library-changed` (payload: LibraryPayload). Returns Promise<unlisten>. */
export async function onLibraryChanged(fn) {
  return (await getBackend()).listen('library-changed', (e) => fn(e.payload));
}
/** Subscribe to `game-state` (payload: {id, state}). Returns Promise<unlisten>. */
export async function onGameState(fn) {
  return (await getBackend()).listen('game-state', (e) => fn(e.payload));
}

/**
 * Turn a Game image field into a usable <img src>. Real values are absolute file paths served by the
 * `heximg` protocol (Windows: http://heximg.localhost/<encoded path>); data:/http(s): pass through.
 */
export function imgUrl(path) {
  if (!path) return null;
  if (/^(data:|blob:|https?:|file:)/i.test(path)) return path;
  return 'http://heximg.localhost/' + encodeURIComponent(path);
}

/** Subscribe to `component-progress` (payload: ComponentInfo). Returns Promise<unlisten>. */
export async function onComponentProgress(fn) {
  return (await getBackend()).listen('component-progress', (e) => fn(e.payload));
}
