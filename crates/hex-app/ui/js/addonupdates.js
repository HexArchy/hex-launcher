// Updates of add-ons and the catalogue. The backend decides everything that matters (whose package it is, whether it is newer, what is due):
// crates/hex-addons/src/updates.rs. Here: when to look, what the user is asked, and the first start of a new version, which decides whether it stays.
import { api, isTauri } from './ipc.js';
import { state, set } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { openMenu } from './parts/menu.js';
import { loc, addonById, loadAddons, firstStart } from './addons.js';

const FIRST_LOOK = 90000, EVERY = 3600000;   // the backend asks for each add-on once a day, for the stop list sooner when it was not to be had; the hourly tick only finds out what is due
let timer = 0;

/** What waits, whether Hex looks by itself, whether there is a catalogue. */
export async function loadUpdates() {
  try { set({ addonUpdates: await api.addonsUpdates(), addonVer: state.addonVer + 1 }); } catch (e) { console.error(e); }
}

export const readyFor = (id) => state.addonUpdates.ready.find((r) => r.id === id) || null;
/** Is there anything to look for: an update, or with a catalogue whether an add-on has to be stopped. */
export const watched = () => (state.addonUpdates.catalog ? state.addons.filter((a) => !a.devPath) : updatable());
/** The add-ons a look can ask about: signed ones that say where, or all signed ones when there is a catalogue. */
export const updatable = () => state.addons.filter((a) => a.fingerprint && !a.devPath && (a.updateHost || state.addonUpdates.catalog));

async function tick() {
  timer = setTimeout(tick, EVERY);
  // nothing while a game runs or the launcher is idle
  if (!state.addonUpdates.on || !watched().some((a) => a.enabled) || document.documentElement.classList.contains('quiet')) return;
  try { await looked(await api.addonsLook(false)); } catch (e) { console.warn('addon updates', e); }
}
export function bootUpdates() { if (isTauri && !timer) timer = setTimeout(tick, FIRST_LOOK); }

/** What a look brought. Stopped add-ons lose their sandboxes with the new list; addons.js says which and why. */
const looked = (r) => (r.stopped.length ? loadAddons() : r.asked ? loadUpdates() : null);

/** The user asks. Says how it went: found, nothing new, or what kept Hex from finding out. */
export async function lookNow() {
  const r = await api.addonsLook(true);
  await (r.stopped.length ? loadAddons() : loadUpdates());
  if (r.stopped.length) return;   // that was said already, and matters more
  const names = (kind) => r.problems.filter((p) => p.kind === kind).map((p) => { const a = addonById(p.id); return a ? loc(a.name) : p.id; }).join(', ');
  const refused = names('refused'), offline = names('offline');
  if (refused) toast(t('adu.refused', { n: refused }), 9000);
  else if (offline) toast(t('adu.offline', { n: offline }), 6000);
  else if (!state.addonUpdates.ready.length) toast(t('adu.none'));
}

export async function setLooks(on) { await api.addonsSetLooks(on); await loadUpdates(); }

/** Installs what waits. False: it did not start, and the version before is back. */
async function take(r, grant) {
  await api.addonsUpdate(r.id, r.asks.map((p) => p.name), grant);
  return firstStart(r.id);
}
const said = (r, ok) => toast(t(ok ? 'addon.updated' : 'adu.back', { n: loc(r.name), v: ok ? r.to : r.from }), ok ? 4000 : 9000);
const failed = (r, e) => { console.error(e); toast(t('adu.fail', { n: loc(r.name) }), 7000); };

/** One update. What it newly asks for is said first; without a yes to that it can still be taken, and works with what it had. */
export function update(r, permLabel) {
  const go = async (grant) => {
    try { said(r, await take(r, grant)); } catch (e) { failed(r, e); await loadAddons(r.id); }
  };
  if (!r.asks.length) return go(false);
  const alone = (p) => p.key === 'override' || p.name === 'launch.exe';   // these keep their own switches on the add-on's page
  const can = r.asks.filter((p) => !alone(p));
  openMenu(null, [
    { label: t('ask.cancel'), run: () => {} },
    ...(can.length ? [{ label: t('adu.allow'), run: () => go(true) }] : []),
    { label: t(can.length ? 'adu.without' : 'adu.do'), run: () => go(false) },
  ], { full: true, title: t('adu.asks', { n: loc(r.name), v: r.to }) + '\n\n' + r.asks.map((p) => '· ' + permLabel(p)).join('\n') + (r.asks.some(alone) ? '\n\n' + t('adu.alone') : '') });
}

/** Everything that asks for nothing new, one after another. */
export async function updateAll() {
  const list = state.addonUpdates.ready.filter((r) => !r.asks.length);
  let done = 0;
  for (const r of list) {
    try { if (await take(r, false)) done++; else said(r, false); } catch (e) { failed(r, e); await loadAddons(r.id); }
  }
  if (done) toast(t('adu.allDone', { n: done }), 4000);
}

/** Runs an install and asks what it needs asked: another author's add-on under a known id, or an older version. `run(older, other)`. Null: the user said no. */
export async function withYes(run) {
  let older = false, other = false, pressedAt = performance.now();
  for (;;) {
    try { return await run(older, other); }
    catch (e) {
      const [ask, what, id, have] = String((e && e.message) || e).split(':');
      if (ask !== 'ask' || (what === 'older' ? older : other)) throw e;
      const n = loc((addonById(id) || {}).name) || id;
      const yes = await new Promise((resolve) => {
        openMenu(null, [{ label: t('ask.cancel'), run: () => resolve(false) }, { label: t(what === 'older' ? 'adu.olderDo' : 'adu.otherDo'), run: () => resolve(true) }],
          { pressedAt, full: true, title: what === 'older' ? t('adu.older', { n, v: have }) : t('adu.other', { n }), onclose: () => setTimeout(resolve, 0, false) });
      });
      if (!yes) return null;
      pressedAt = performance.now();
      if (what === 'older') older = true; else other = true;
    }
  }
}
