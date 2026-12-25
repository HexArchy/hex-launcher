// Demo backend of Downloads and Disk space. Nothing is downloaded or removed: a download is a timer over the demo library and
// the disks are made up (os.js). The rows and the words are the launcher's own (js/downloads.js, js/views/storage.js).
import { DISKS } from './os.js';
import { say } from './say.js';

const GB = 1024 ** 3;
const TICK = 500;

export function makeDisks({ games, find, emit, changed, NOW, ru }) {
  const mine = (i) => games.filter((g) => g.installed && g.source !== 'custom' && g.disk === i);
  const freeOf = (i) => Math.max(0, (DISKS[i].total - DISKS[i].other) * GB - mine(i).reduce((a, g) => a + (g.sizeBytes || 0), 0));
  const label = (d) => d.label[ru() ? 'ru' : 'en'];
  const nameOf = (d) => (d.name === '/' ? (ru() ? 'Системный диск' : 'System drive') : d.name);
  const pathOf = (i, g) => DISKS[i].folder + (DISKS[i].folder.includes('\\') ? '\\' : '/') + g.title.replace(/[^\w' .-]/g, '');

  // ---- downloads
  let active = [], recent = [], timer = 0;
  const cancel = { action: 'cancel', route: 'quiet' };
  const row = (d) => ({
    id: d.id, source: d.source, title: d.title, kind: d.kind, state: d.state, wait: null, issue: null, bytesDone: d.state === 'queued' ? null : Math.round(d.size * d.part), bytesTotal: d.size, estimated: false,
    speedBps: null, etaSecs: d.state === 'downloading' ? Math.ceil((1 - d.part) * d.secs) : null, folder: DISKS[d.disk].folder, drive: nameOf(DISKS[d.disk]), external: false,
    actions: ['done', 'failed'].includes(d.state) ? [] : [cancel], startedAt: d.startedAt, finishedAt: d.finishedAt || null,
  });
  const view = () => ({ active: active.map(row), recent: recent.map(row), speedBps: 0 });
  const push = () => emit('downloads-changed', view());

  function finish(d) {
    active = active.filter((x) => x !== d);
    Object.assign(d, { state: 'done', part: 1, finishedAt: Math.floor(Date.now() / 1000) });
    recent = [d, ...recent.filter((x) => x.id !== d.id)].slice(0, 20);
    const g = find(d.id);
    if (g) Object.assign(g, { installed: true, sizeBytes: d.size, disk: d.disk, installDir: pathOf(d.disk, g) });
    changed();
    emit('download-done', { id: d.id, title: d.title, kind: d.kind, more: 0 });
  }
  function tick() {
    timer = 0;
    const d = active[0];
    if (!d) return;
    if (d.state === 'queued') d.state = 'downloading';
    d.part += TICK / 1000 / d.secs;
    if (d.part >= 1) { if (d.state === 'downloading') { d.part = 1; d.state = 'installing'; d.until = Date.now() + 1800; } else if (Date.now() >= d.until) finish(d); else d.part = 1; }
    push();
    run();
  }
  function run() { if (!timer && active.length) timer = setTimeout(tick, TICK); }
  function start(g, kind, disk, part = 0, secs = 0) {
    active = active.filter((d) => d.id !== g.id);
    const size = kind === 'move' ? g.sizeBytes : g.wantBytes;
    active.push({ id: g.id, source: g.source, title: g.title, kind, state: 'queued', part, size, disk, secs: secs || Math.max(20, Math.min(45, size / GB)), startedAt: Math.floor(Date.now() / 1000) });
    push(); run();
  }
  // one is under way when the visitor comes, so the screen is not empty
  const first = games.find((g) => g.appid === 367520 && !g.installed);
  if (first) start(first, 'install', 0, 0.34, 150);

  const targetsFor = (g, action) => DISKS.map((d, i) => ({ i, path: d.folder, drive: nameOf(d), freeBytes: freeOf(i), isDefault: i === 0 })).filter((x) => action !== 'move' || x.i !== g.disk);
  const act = (action) => ({ action, route: 'quiet' });

  // ---- disk space
  const removing = new Set();
  function remove(g) {
    removing.add(g.id);
    say('remove');
    setTimeout(() => {
      removing.delete(g.id);
      Object.assign(g, { installed: false, wantBytes: g.sizeBytes || g.wantBytes, sizeBytes: null, installDir: null });
      changed();
      emit('storage-changed', { state: 'idle', done: 0, total: 0 });
    }, 2600);
  }

  return {
    downloads_view: async () => view(),
    downloads_stores: async () => [...new Set(games.map((g) => g.source))].filter((s) => s !== 'custom').map((source) => ({
      source, level: 'startAndWatch', actions: [act('install'), act('move'), cancel], driveChoice: true, watches: true, showsProgress: true, showsSpeed: false, installed: true })),
    downloads_plan: async ({ id, action }) => {
      const g = find(id);
      if (!g || g.source === 'custom') return { id, action, route: 'clientWindow', targets: [], sizeBytes: null };
      return { id, action, route: 'quiet', targets: targetsFor(g, action).map(({ path, drive, freeBytes, isDefault }) => ({ path, drive, freeBytes, isDefault })), sizeBytes: g.sizeBytes || g.wantBytes };
    },
    downloads_request: async ({ id, action, target }) => {
      if (action === 'cancel') { active = active.filter((d) => d.id !== id); push(); return 'quiet'; }
      const g = find(id);
      if (!g) throw 'unknown game';
      start(g, action === 'move' ? 'move' : 'install', Math.max(0, DISKS.findIndex((d) => d.folder === target)));
      say('download');
      return 'quiet';
    },
    // the demo stores have no updates of their own waiting
    downloads_update_all: async () => ({ queued: 0, failed: 0 }),
    downloads_clear: async () => { recent = []; push(); },
    get_store_size: async ({ id }) => { const g = find(id); return g && !g.installed ? g.wantBytes || null : null; },

    storage_overview: async () => ({
      drives: DISKS.map((d, i) => {
        const list = mine(i), bytes = list.reduce((a, g) => a + (g.sizeBytes || 0), 0);
        return { id: d.id, name: d.name, label: label(d), kind: 'fixed', ready: true, total: d.total * GB, free: freeOf(i), games: bytes, count: list.length };
      }),
      games: games.filter((g) => g.installed && g.source !== 'custom' && !g.system).map((g) => ({
        id: g.id, title: g.title, source: g.source, drive: DISKS[g.disk].id, sizeBytes: g.sizeBytes, partial: false, pending: false, lastPlayed: g.lastPlayed, playtimeSecs: g.playtimeSecs, sharedWith: null,
        remove: g.source === 'steam' ? 'direct' : 'launcher', removing: removing.has(g.id),
      })).sort((a, b) => b.sizeBytes - a.sizeBytes),
      measure: { state: 'idle', done: 0, total: 0 },
    }),
    storage_measure: async () => {},
    storage_cancel: async () => {},
    storage_remove: async ({ id }) => { const g = find(id); if (!g || !g.installed) throw 'game is not installed'; remove(g); return 'direct'; },
    game_uninstall: async ({ id }) => { const g = find(id); if (!g || !g.installed) throw 'game is not installed'; remove(g); },
    storage_room: async ({ need }) => {
      if (freeOf(0) >= need) return null;
      const i = DISKS.findIndex((d, k) => k && freeOf(k) >= need);
      return { short: { name: nameOf(DISKS[0]), free: freeOf(0) }, fits: i > 0 ? { name: nameOf(DISKS[i]), free: freeOf(i) } : null };
    },
    pathOf,
  };
}
