// Mock of the download commands (see crates/hex-app/src/downloads.rs). Design-time: #downloads shows every kind of row,
// &dlnone an empty screen, &dlbusy a download that cannot be paused now, &dlfull no drive with room, &dlquiet nothing at the start (installs still work), &dlclosed a move that needs the client closed.
const H = typeof location === 'undefined' ? '' : location.hash;
const GB = 1024 ** 3;

export function makeDownloadCommands({ find, emit, NOW }) {
  const act = (action, route) => ({ action, route });
  const OPEN = act('openClient', 'clientWindow');
  const item = (id, title, over) => ({ id, source: id.split(':')[0], title, kind: 'install', state: 'queued', wait: null, issue: null, bytesDone: null, bytesTotal: null, estimated: false,
    speedBps: null, etaSecs: null, folder: 'D:\\SteamLibrary', drive: 'D:', external: true, actions: [OPEN], startedAt: NOW - 600, finishedAt: null, ...over });
  const full = !H.includes('dlnone') && !H.includes('dlquiet') && /^#downloads/.test(H);
  let active = !full ? [] : [
    item('steam:271590', 'Grand Theft Auto V', { state: 'downloading', bytesDone: 31.4 * GB, bytesTotal: 105 * GB, estimated: true, speedBps: 24.6 * 1024 ** 2, etaSecs: 3060, actions: [...(H.includes('dlbusy') ? [] : [act('pause', 'clientStops')]), act('cancel', 'clientWindow'), OPEN] }),
    item('steam:1086940', "Baldur's Gate 3", { kind: 'update', state: 'paused', bytesDone: 2.1 * GB, bytesTotal: 6 * GB, drive: 'C:', actions: [act('resume', 'clientRestart'), OPEN] }),
    item('steam:1145360', 'Hades', { external: false, wait: 'gameRunning', bytesTotal: 15 * GB, actions: [act('cancel', 'quiet')] }),
    item('riot:valorant', 'VALORANT', { kind: 'update', wait: 'storeQueue', folder: null, drive: null, actions: [act('update', 'quiet'), OPEN] }),
  ];
  let recent = !full ? [] : [
    item('steam:1245620', 'ELDEN RING', { kind: 'move', state: 'failed', issue: 'noSpace', finishedAt: NOW - 300 }),
    item('epic:Sugar', 'Alan Wake 2', { state: 'done', bytesTotal: 90 * GB, drive: 'E:', actions: [], finishedAt: NOW - 4000 }),
  ];
  const view = () => ({ active: [...active], recent: [...recent], speedBps: active.reduce((n, d) => n + (d.speedBps || 0), 0) });
  const push = () => emit('downloads-changed', view());
  if (typeof setInterval !== 'undefined' && !H.includes('static')) setInterval(() => {
    const d = active.find((x) => x.state === 'downloading');
    if (!d) return;
    const bytesDone = Math.min(d.bytesTotal, d.bytesDone + d.speedBps * 2);
    active = active.map((x) => (x === d ? { ...d, bytesDone, etaSecs: Math.round((d.bytesTotal - bytesDone) / d.speedBps) } : x));
    push();
  }, 2000);

  const steam = (id) => id.startsWith('steam:');
  return {
    downloads_view: async () => view(),
    downloads_stores: async () => [
      { source: 'steam', level: 'startAndWatch', actions: [act('install', 'clientRestart'), act('update', 'clientRestart'), act('pause', 'clientStops'), act('resume', 'clientRestart'), act('move', 'clientRestart'), act('cancel', 'clientWindow'), OPEN], driveChoice: true, watches: true, showsProgress: true, showsSpeed: true, installed: true },
      { source: 'epic', level: 'startAndWatch', actions: [act('install', 'clientWindow'), act('move', 'clientClosed'), OPEN], driveChoice: false, watches: true, showsProgress: false, showsSpeed: false, installed: true },
      { source: 'riot', level: 'startAndWatch', actions: [act('update', 'quiet'), act('install', 'clientWindow'), OPEN], driveChoice: false, watches: true, showsProgress: false, showsSpeed: false, installed: true },
    ],
    downloads_plan: async ({ id, action, size }) => {
      const g = find(id);
      if (action === 'install' && !steam(id)) return { id, action, route: 'clientWindow', targets: [], preferred: 0, sizeBytes: null };
      const targets = [{ path: 'C:\\Program Files (x86)\\Steam', drive: 'C:', freeBytes: 41 * GB, isDefault: true }, { path: 'E:\\SteamLibrary', drive: 'E:', freeBytes: (H.includes('dlfull') ? 20 : 812) * GB, isDefault: false }];
      const need = (g && g.sizeBytes) || size || null;
      for (const x of targets) x.fits = need ? x.freeBytes >= need : null;
      const preferred = targets[0].fits !== false ? 0 : Math.max(0, targets.findIndex((x) => x.fits));
      return { id, action, route: H.includes('dlclosed') || !steam(id) ? 'clientClosed' : 'clientRestart', targets, preferred, sizeBytes: need };
    },
    downloads_request: async ({ id, action, target }) => {
      const g = find(id) || { title: id };
      if (action === 'cancel') {
        const own = active.some((d) => d.id === id && !d.external);
        if (own) { active = active.filter((d) => d.id !== id); push(); }
        return own ? 'quiet' : 'clientWindow';
      }
      if (action === 'openClient') return 'clientWindow';
      if (action === 'pause') {
        active = active.map((d) => (d.id === id ? { ...d, state: 'paused', speedBps: null, etaSecs: null, actions: [act('resume', 'quiet'), OPEN] } : d));
        push();
        return 'clientStops';
      }
      recent = recent.filter((d) => d.id !== id);
      active = [...active.filter((d) => d.id !== id), item(id, g.title, { kind: action === 'move' ? 'move' : action === 'update' ? 'update' : 'install', external: false, folder: target || null, drive: target ? target.slice(0, 2) : null, bytesTotal: g.sizeBytes || null, actions: [act('cancel', 'quiet')] })];
      push();
      return 'clientRestart';
    },
    downloads_clear: async () => { recent = []; push(); },
  };
}
