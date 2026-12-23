// Tells addons what happened (`contributes.events`, hex.events.on). Who may hear it and how much of it is decided in the backend
// (`addons_event`); this file only notices and delivers.
import { api, onLibraryChanged, onGameState, onBackendEvent } from './ipc.js';
import { state } from './state.js';
import { deliver } from './addons.js';

const wanted = (name) => state.addons.some((a) => a.enabled && a.hasEntry && (a.contributes.events || []).includes(name));

export async function emitAddonEvent(name, data) {
  if (!wanted(name)) return;
  try { for (const x of await api.addonsEvent(name, data)) deliver(x.addon, name, x.data); } catch (e) { console.warn('addon event', name, e && e.message); }
}

const ref = (id) => { const g = state.baseGames.find((x) => x.id === id); return g ? { id, title: g.title, source: g.source, installed: !!g.installed } : { id }; };

export function bindAddonEvents() {
  let known = null;   // library id -> installed
  const started = new Map();
  const library = (all) => {
    const games = all.filter((g) => !g.hidden);   // for addons a hidden game is not there, not even as a number
    const now = new Map(games.map((g) => [g.id, !!g.installed]));
    const was = known;
    known = now;
    if (!was) return;
    const added = [...now.keys()].filter((id) => !was.has(id)), removed = [...was.keys()].filter((id) => !now.has(id));
    // the backend sends the library for new art and play time too: only games that came, went or were (un)installed count
    if (!added.length && !removed.length && ![...now].some(([id, on]) => was.get(id) !== on)) return;
    emitAddonEvent('library.changed', { total: now.size, installed: [...now.values()].filter(Boolean).length, added, removed });
  };
  if (state.baseGames.length) library(state.baseGames);
  onLibraryChanged((p) => library(p.games));
  onGameState(({ id, state: st }) => {
    if (st === 'running' && !started.has(id)) { started.set(id, Date.now()); emitAddonEvent('game.started', { game: ref(id) }); }
    if (st === 'stopped' && started.has(id)) {
      const seconds = Math.round((Date.now() - started.get(id)) / 1000);
      started.delete(id);
      emitAddonEvent('game.stopped', { game: ref(id), seconds });
    }
  });
  // the built-in download service (DownloadsView): a change of state at once, progress at most every 2 s
  const last = new Map();
  let first = true;
  onBackendEvent('downloads-changed', (v) => {
    if (!v || !wanted('download.changed')) return;
    const all = [...(v.active || []), ...(v.recent || [])];
    for (const d of all) {
      const was = last.get(d.id), at = Date.now();
      if (was && was.state === d.state && (d.state !== 'downloading' || at - was.at < 2000)) continue;
      last.set(d.id, { state: d.state, at });
      if (!(first && ['done', 'failed'].includes(d.state))) emitAddonEvent('download.changed', d);   // the history is not news
    }
    first = false;
    for (const id of [...last.keys()]) if (!all.some((d) => d.id === id)) last.delete(id);
  });
}
