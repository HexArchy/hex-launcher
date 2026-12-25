// The real settings on the mocks: mounted once for a test file, opened page by page.
import { app } from './dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();   // what the pages repeat does not keep the test running
const ui = '../../../crates/hex-app/ui/';

export async function settings(hash) {
  location.hash = hash;
  const { api } = await import(ui + 'js/ipc.js');
  const { state, set } = await import(ui + 'js/state.js');
  const { learn } = await import(ui + 'js/settingsindex.js');
  const { mountSettings } = await import(ui + 'js/views/settings.js');
  const wait = (ms) => new Promise((r) => setTimeout(r, ms)), root = document.createElement('div');
  // what the pages have asked and not been told yet: on a busy PC the mocks take longer to load than a page is given to stand
  const asked = new Set();
  for (const [name, ask] of Object.entries(api)) {
    if (typeof ask === 'function') api[name] = (...a) => { const p = ask.apply(api, a); if (p && p.finally) { asked.add(p); p.finally(() => asked.delete(p)).catch(() => {}); } return p; };
  }
  const told = async () => { for (const end = performance.now() + 10000; asked.size && performance.now() < end;) await wait(5); await wait(0); };
  Object.getPrototypeOf(app).animate = () => ({});
  app.append(root);
  Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), family: await api.familyState(), shopSettings: await api.shopGetSettings().catch(() => null) });
  await learn();
  await (await import(ui + 'js/stream.js')).loadStream();
  await (await import(ui + 'js/friends.js')).loadFriendsCfg();
  const view = mountSettings(root), rows = () => root.querySelectorAll('.st-row');
  /** Opens a page as a link does; `key`: the row it points at. */
  async function open(page, key = null) {
    set({ overlay: null }); await wait(5);
    set({ overlay: 'settings', ...(key ? { overlayAt: { page, key } } : { settingsPage: page }) }); await wait(250); await told();
  }
  const keys = () => rows().map((r) => r.dataset.key);
  const focused = () => { const r = rows().find((x) => x.classList.contains('on')); return r ? r.dataset.key : null; };
  return { api, state, set, wait, view, root, rows, open, keys, focused, title: () => root.querySelector('.st-title').textContent };
}
