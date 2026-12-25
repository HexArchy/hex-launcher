// Mock of the download commands (see crates/hex-app/src/downloads.rs). Design-time: #downloads shows every kind of row,
// &dlnone an empty screen, &dlbusy a download that cannot be paused now, &dlfull no drive with room, &dlquiet nothing at the start (installs still work), &dlclosed a move that needs the client closed,
// &dlall three updates Steam has put off (one of them until a time of day), so "Update all" is there,
// &itch itch.io with butler: Hex does everything itself (mock.js adds the account card and a game that is not installed).
const H = typeof location === 'undefined' ? '' : location.hash;
const GB = 1024 ** 3, round = (n) => (n == null ? n : Math.round(n));

const ITCH = H.includes('itch');

export function makeDownloadCommands({ find, emit, NOW, library }) {
  const act = (action, route) => ({ action, route });
  const OPEN = act('openClient', 'clientWindow');
  const item = (id, title, over) => ({ id, source: id.split(':')[0], title, kind: 'install', state: 'queued', wait: null, issue: null, bytesDone: null, bytesTotal: null, estimated: false,
    speedBps: null, etaSecs: null, folder: 'D:\\SteamLibrary', drive: 'D:', external: true, actions: [OPEN], startedAt: NOW - 600, finishedAt: null, ...over });
  const whole = (d) => ({ ...d, bytesDone: round(d.bytesDone), bytesTotal: round(d.bytesTotal), speedBps: round(d.speedBps) });   // bytes are whole numbers
  const full = !H.includes('dlnone') && !H.includes('dlquiet') && /^#downloads/.test(H);
  let active = !full ? [] : [
    item('steam:271590', 'Grand Theft Auto V', { state: 'downloading', bytesDone: 31.4 * GB, bytesTotal: 105 * GB, estimated: true, speedBps: 24.6 * 1024 ** 2, etaSecs: 3060, actions: [...(H.includes('dlbusy') ? [] : [act('pause', 'clientStops')]), act('cancel', 'clientWindow'), OPEN] }),
    item('steam:1086940', "Baldur's Gate 3", { kind: 'update', state: 'paused', bytesDone: 2.1 * GB, bytesTotal: 6 * GB, drive: 'C:', actions: [act('resume', 'clientRestart'), OPEN] }),
    ...(ITCH ? [item('itch:1002', 'Paper Harbor', { state: 'downloading', external: false, folder: 'D:\\Games\\itch.io', bytesDone: 210 * 1024 ** 2, bytesTotal: 640 * 1024 ** 2, speedBps: 8.2 * 1024 ** 2, etaSecs: 52, actions: [act('pause', 'quiet'), act('cancel', 'quiet')] })] : []),
    item('steam:1145360', 'Hades', { external: false, wait: 'gameRunning', bytesTotal: 15 * GB, actions: [act('cancel', 'quiet')] }),
    item('riot:valorant', 'VALORANT', { kind: 'update', wait: 'storeQueue', folder: null, drive: null, actions: [act('update', 'quiet'), OPEN] }),
  ];
  if (full && H.includes('dlall')) active.push(
    item('steam:1091500', 'Cyberpunk 2077', { kind: 'update', wait: 'storeQueue', bytesTotal: 3.4 * GB, dueAt: Math.ceil(Date.now() / 6e4) * 60 + 5 * 3600, actions: [act('update', 'clientRestart'), OPEN] }),
    item('steam:413150', 'Stardew Valley', { kind: 'update', wait: 'storeQueue', bytesTotal: 0.2 * GB, actions: [act('update', 'clientRestart'), OPEN] }),
    item('steam:730', 'Counter-Strike 2', { kind: 'update', wait: 'noConnection', bytesTotal: 1.1 * GB, actions: [act('update', 'clientRestart'), OPEN] }));
  // &updwait, &updnow, &updbare: Baldur's Gate 3 has to be updated first, is being updated, or needs an update of unknown size
  const upd = /upd(wait|now|bare)/.exec(H);
  if (upd) active.push(item('steam:1086940', "Baldur's Gate 3", { kind: 'update', ...{ wait: { wait: 'storeQueue', bytesTotal: 4.2 * GB }, bare: { wait: 'storeQueue' }, now: { state: 'downloading', bytesDone: 2.1 * GB, bytesTotal: 6 * GB, speedBps: 5.5 * 1024 ** 2, etaSecs: 740 } }[upd[1]] }));
  let recent = !full ? [] : [
    item('steam:1245620', 'ELDEN RING', { kind: 'move', state: 'failed', issue: 'noSpace', finishedAt: NOW - 300 }),
    item('epic:Sugar', 'Alan Wake 2', { state: 'done', bytesTotal: 90 * GB, drive: 'E:', actions: [], finishedAt: NOW - 4000 }),
  ];
  const view = () => ({ active: active.map(whole), recent: recent.map(whole), speedBps: round(active.reduce((n, d) => n + (d.speedBps || 0), 0)) });
  const push = () => emit('downloads-changed', view());
  if (typeof setInterval !== 'undefined' && !H.includes('static')) setInterval(() => {
    const d = active.find((x) => x.state === 'downloading');
    if (!d) return;
    const bytesDone = Math.min(d.bytesTotal, d.bytesDone + d.speedBps * 2);
    if (bytesDone >= d.bytesTotal) { finish(d); return; }
    active = active.map((x) => (x === d ? { ...d, bytesDone, etaSecs: Math.round((d.bytesTotal - bytesDone) / d.speedBps) } : x));
    push();
  }, 2000);
  // what was asked for in Hex starts after a moment and is done in about ten seconds; &dlfails: it runs out of room halfway
  const begin = (id) => setTimeout(() => {
    active = active.map((d) => { if (d.id !== id || d.state !== 'queued') return d; const total = d.bytesTotal || 18 * GB; return { ...d, state: 'downloading', bytesDone: 0, bytesTotal: total, speedBps: total / 10, etaSecs: 10, actions: [act('pause', 'clientStops'), act('cancel', 'quiet'), OPEN] }; });
    push();
    if (H.includes('dlfails')) setTimeout(() => finish(active.find((d) => d.id === id), 'noSpace'), 4000);
  }, 1500);
  const finish = (d, issue = null) => {
    if (!d) return;
    active = active.filter((x) => x !== d);
    recent = [{ ...d, state: issue ? 'failed' : 'done', issue, speedBps: null, etaSecs: null, actions: [], finishedAt: Math.floor(Date.now() / 1000) }, ...recent];
    const g = !issue && find(d.id);
    if (g) { if (d.kind === 'install') { g.installed = true; g.installedAt = Math.floor(Date.now() / 1000); g.installDir = `${d.folder || 'D:\\Games'}\\${g.title}`; g.sizeBytes = round(d.bytesTotal); } emit('library-changed', library()); }
    push();
    if (!issue) emit('download-done', { id: d.id, title: d.title, kind: d.kind, more: 0 });
  };

  const steam = (id) => id.startsWith('steam:');
  return {
    downloads_view: async () => view(),
    downloads_stores: async () => [
      ...(ITCH ? [{ source: 'itch', level: 'full', actions: ['install', 'update', 'pause', 'resume', 'cancel'].map((a) => act(a, 'quiet')), driveChoice: true, watches: true, showsProgress: true, showsSpeed: true, installed: false }] : []),
      { source: 'steam', level: 'startAndWatch', actions: [act('install', 'clientRestart'), act('update', 'clientRestart'), act('pause', 'clientStops'), act('resume', 'clientRestart'), act('move', 'clientRestart'), act('cancel', 'clientWindow'), OPEN], driveChoice: true, watches: true, showsProgress: true, showsSpeed: true, installed: true },
      { source: 'epic', level: 'startAndWatch', actions: [act('install', 'clientWindow'), act('move', 'clientClosed'), OPEN], driveChoice: false, watches: true, showsProgress: false, showsSpeed: false, installed: true },
      { source: 'riot', level: 'startAndWatch', actions: [act('update', 'quiet'), act('install', 'clientWindow'), OPEN], driveChoice: false, watches: true, showsProgress: false, showsSpeed: false, installed: true },
    ],
    itch_games: async () => (ITCH ? ['itch:1001'] : []),
    downloads_plan: async ({ id, action, size, variant }) => {
      const g = find(id);
      if (ITCH && id.startsWith('itch:')) {
        const variants = [{ id: '11', name: 'Paper Harbor 1.4 (Windows)', sizeBytes: 640 * 1024 ** 2 }, { id: '12', name: 'Paper Harbor demo', sizeBytes: 90 * 1024 ** 2 }];
        const targets = [['C:', 'C:\\Users\\Player\\Games\\itch.io', 41], ['D:', 'D:\\Games\\itch.io', 812]].map(([drive, path, gb], i) => ({ path, drive, freeBytes: gb * GB, isDefault: !i, fits: true }));
        return { id, action, route: 'quiet', targets, preferred: 1, sizeBytes: (variants.find((v) => v.id === variant) || variants[0]).sizeBytes, variants };
      }
      if (action === 'install' && !steam(id)) return { id, action, route: 'clientWindow', targets: [], preferred: 0, sizeBytes: null, variants: [] };
      const targets = [{ path: 'C:\\Program Files (x86)\\Steam', drive: 'C:', freeBytes: 41 * GB, isDefault: true }, { path: 'E:\\SteamLibrary', drive: 'E:', freeBytes: (H.includes('dlfull') ? 20 : 812) * GB, isDefault: false }];
      const need = (g && g.sizeBytes) || size || null;
      for (const x of targets) x.fits = need ? x.freeBytes >= need : null;
      const preferred = targets.reduce((a, x, i) => (x.freeBytes > targets[a].freeBytes ? i : a), 0);
      return { id, action, route: H.includes('dlclosed') || !steam(id) ? 'clientClosed' : 'clientRestart', targets, preferred, sizeBytes: need, variants: [] };
    },
    downloads_request: async ({ id, action, target }) => {
      const g = find(id) || { title: id };
      if (ITCH && id.startsWith('itch:') && (action === 'pause' || action === 'resume')) {
        const on = action === 'resume';
        active = active.map((d) => (d.id === id ? { ...d, state: on ? 'downloading' : 'paused', speedBps: on ? 8.2 * 1024 ** 2 : null, etaSecs: null, actions: [act(on ? 'pause' : 'resume', 'quiet'), act('cancel', 'quiet')] } : d));
        push();
        return 'quiet';
      }
      if (action === 'cancel') {
        const own = active.some((d) => d.id === id && !d.external);
        if (own) { active = active.filter((d) => d.id !== id); push(); }
        return own ? 'quiet' : 'clientWindow';
      }
      if (action === 'openClient') return 'clientWindow';
      if (action === 'resume' && active.some((d) => d.id === id && d.bytesDone != null)) {
        active = active.map((d) => (d.id === id ? { ...d, state: 'downloading', speedBps: d.bytesTotal / 10, actions: [act('pause', 'clientStops'), OPEN] } : d));
        push();
        return 'clientRestart';
      }
      if (action === 'pause') {
        active = active.map((d) => (d.id === id ? { ...d, state: 'paused', speedBps: null, etaSecs: null, actions: [act('resume', 'quiet'), OPEN] } : d));
        push();
        return 'clientStops';
      }
      recent = recent.filter((d) => d.id !== id);
      active = [...active.filter((d) => d.id !== id), item(id, g.title, { kind: action === 'move' ? 'move' : action === 'update' ? 'update' : 'install', external: false, folder: target || null, drive: target ? target.slice(0, 2) : null, bytesTotal: g.sizeBytes || null, actions: [act('cancel', 'quiet')] })];
      push();
      if (!H.includes('static')) begin(id);
      return 'clientRestart';
    },
    downloads_update_all: async ({ ids }) => {
      active = active.map((d) => (ids.includes(d.id) ? { ...d, external: false, wait: 'otherDownload', dueAt: undefined, actions: [act('cancel', 'quiet')] } : d));
      push();
      return { queued: ids.length, failed: 0 };
    },
    downloads_clear: async () => { recent = []; push(); },
  };
}
