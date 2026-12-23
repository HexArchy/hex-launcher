// Developer mode for addons: watches the folders addons were loaded from and restarts what changed. Off by default; the folders, the
// checks and the log live in the backend (crates/hex-addons/src/dev.rs).
import { api } from './ipc.js';
import { state, set } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { loc, addonById, loadAddons, restart } from './addons.js';

const EVERY = 300;   // a look is names, sizes and times of a few files: saving feels instant and costs nothing
let timer = 0;

/** Restarts the sandboxes of what was reloaded, and says so. */
export async function applyReloads(list) {
  for (const r of list) {
    const a = addonById(r.id), n = a ? loc(a.name) : r.id;
    if (!r.ok) { toast(t('addon.dev.reloadFail', { n, e: String(r.error).slice(0, 140) }), 7000); continue; }
    restart(r.id);
    await loadAddons(r.id);
    toast(r.needsGrant.length ? t('addon.dev.reloadedPerms', { n }) : t('addon.dev.reloaded', { n }), r.needsGrant.length ? 6000 : 2500);
  }
}

async function poll() {
  timer = 0;
  if (!state.addonDev) return;
  // nothing to do while a game runs or the launcher is idle in the background
  if (!document.documentElement.classList.contains('quiet') && state.addons.some((a) => a.devPath)) {
    try { await applyReloads(await api.addonsDevPoll()); } catch (e) { console.warn('addon dev poll', e && e.message); }
  }
  watch();
}
function watch() { if (state.addonDev && !timer) timer = setTimeout(poll, EVERY); }

export async function setDevMode(on) {
  await api.addonsDevSet(on);
  set({ addonDev: on });
  for (const a of state.addons) restart(a.id);   // running code learns about the log only when it starts
  await loadAddons();
  watch();
}

export async function bootDev() {
  try { set({ addonDev: !!(await api.addonsDevGet()) }); } catch (e) { console.error(e); }
  watch();
}
