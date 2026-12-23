// Practice store: every part of a store backend, with downloads that are only simulated. Nothing is written to the disk.
// A real one keeps the same handlers and asks its own service instead of a clock.

const GB = 1e9;
const GAMES = [
  { id: 'lantern', title: 'Lantern Keeper', sizeBytes: 2 * GB, version: '1.4' },
  { id: 'orbit', title: 'Slow Orbit', sizeBytes: 6 * GB, version: '2.0' },
  { id: 'harbour', title: 'Harbour Lights', sizeBytes: 1 * GB, version: '1.1' },
];
const SPEED = 120e6;   // bytes per second

// What survives a restart of the add-on: { [game]: { version, drive } }.
let installed = await hex.storage.get('installed', { harbour: { version: '1.0', drive: null } });
const jobs = new Map();   // game id -> { kind, state, done, total, at, finish }

const find = (id) => {
  const g = GAMES.find((x) => x.id === id);
  if (!g) throw new Error('No such game');   // the user sees this text
  return g;
};
const save = () => hex.storage.set('installed', installed);

/** Moves a job forward by the time that has passed. */
async function advance(job) {
  const now = Date.now();
  if (job.state === 'downloading') {
    job.done = Math.min(job.total, job.done + (SPEED * (now - job.at)) / 1000);
    if (job.done >= job.total) {
      job.state = 'done';
      job.finish();
      await save();
      hex.refresh().catch(() => {});   // the library changed: ask for store.library again
    }
  }
  job.at = now;
}

function begin(id, kind, total, finish) {
  jobs.set(id, { kind, state: 'downloading', done: 0, total, at: Date.now(), finish });
}

hex.on('store.library', async () => GAMES.map((g) => ({
  ...g,
  installed: !!installed[g.id],
  version: installed[g.id] ? installed[g.id].version : g.version,
  updateAvailable: !!installed[g.id] && installed[g.id].version !== g.version,
})));

// Answer at once; how it goes is told by store.downloads.
hex.on('store.install', async ({ game, target }) => {
  const g = find(game);
  begin(game, 'install', g.sizeBytes, () => { installed[game] = { version: g.version, drive: target ? target.drive : null }; });
});

hex.on('store.update', async ({ game }) => {
  const g = find(game);
  begin(game, 'update', g.sizeBytes / 10, () => { installed[game] = { ...installed[game], version: g.version }; });
});

hex.on('store.move', async ({ game, target }) => {
  begin(game, 'move', find(game).sizeBytes / 4, () => { installed[game] = { ...installed[game], drive: target.drive }; });
});

hex.on('store.pause', async ({ game }) => {
  const job = jobs.get(game);
  if (!job) return;
  await advance(job);
  if (job.state === 'downloading') job.state = 'paused';
});

hex.on('store.resume', async ({ game }) => {
  const job = jobs.get(game);
  if (job && job.state === 'paused') Object.assign(job, { state: 'downloading', at: Date.now() });
});

hex.on('store.cancel', async ({ game }) => { jobs.delete(game); });

hex.on('store.uninstall', async ({ game }) => {
  delete installed[game];
  jobs.delete(game);
  await save();
  return { toast: find(game).title + ' removed' };
});

hex.on('store.launch', async ({ game }) => ({ toast: find(game).title + ' would start now' }));

hex.on('store.downloads', async () => {
  for (const job of jobs.values()) await advance(job);
  return [...jobs].map(([game, j]) => ({
    game,
    title: find(game).title,
    kind: j.kind,
    state: j.state,
    bytesDone: Math.round(j.done),
    bytesTotal: j.total,
    speedBps: j.state === 'downloading' ? SPEED : 0,
  }));
});
