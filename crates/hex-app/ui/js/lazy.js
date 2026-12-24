// Screens that are not needed at the start: the module is loaded and the view mounted the first time the screen opens.
// Once the first screen is up, preload.js fetches the modules while the app is idle, so that opening one does not wait for a file.
import { state, set, subscribe, mountLate } from './state.js';

const loaders = [], soon = [];

/** Stands in for a mounted view. `key` ('overlay' or 'screen') of the state is `name` while the view is open. `early`: one step from Home, so
 *  it is mounted right behind the first picture (`mountSoon`) and its first opening is as quick as every other. */
export function lazyView(key, name, load, mount, { early = false } = {}) {
  let view = null, loading = null, queue = [];
  const open = () => state[key] === name;
  const get = () => loading || (loading = load().then((m) => {
    view = mountLate(() => m[mount](document.getElementById(name)), open() ? key : null);
    const keys = queue;
    queue = [];
    if (open()) for (const [cmd, args] of keys) view[cmd](...args);   // pressed while the file was loading
  }).catch((e) => {
    console.error(e);
    loading = null; queue = [];
    if (open()) set({ [key]: key === 'screen' ? 'home' : null });   // a screen that can not load must not trap the user
  }));
  if (early) soon.push(get); else loaders.push(load);
  subscribe((keys) => { if (!view && keys.has(key) && open()) get(); });
  const later = (method) => (...args) => {
    if (view) return view[method](...args);
    if (open()) queue.push([method, args]);
    return true;
  };
  // about the wheel and swipes: a page that is still loading has nothing to move
  const now = (method) => (...args) => !!view && view[method](...args);
  return { cycle: later('cycle'), wheel: now('wheel'), atTop: now('atTop'), atBottom: now('atBottom'), inDetails: now('inDetails'), leaveInfo: now('leaveInfo'), here: () => !!view && (view.here ? view.here() : {}), prepare: now('prepare'), open: (...args) => get().then(() => view && view.open(...args)), command: later('command'), cycleSub: later('cycleSub'), ready: () => (view || !open() ? null : get()) };
}

/** Runs `fn` once the first picture is on the screen. A hidden window draws no frames, hence the timer. */
export function afterPicture(fn) {
  let done = false;
  const go = () => { if (!done) { done = true; setTimeout(fn, 0); } };
  requestAnimationFrame(() => requestAnimationFrame(go));
  setTimeout(go, 2000);
}
/** Mounts the early views one after the other, with room for a key press in between. */
export async function mountSoon() {
  for (const get of soon.splice(0)) { await get(); await new Promise((r) => setTimeout(r, 0)); }
}

/** Fetches the modules one at a time; `idle` runs a function when the app has nothing to do. */
export function warmScreens(idle) {
  const next = () => { const load = loaders.shift(); if (load) idle(() => load().catch(() => {}).then(next)); };
  next();
}
