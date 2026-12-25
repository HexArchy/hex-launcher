// Mock of the disk space screen (crates/hex-app/src/storage.rs). A 1 TB game disk that is nearly full, a system disk and an unplugged USB disk.
// Design-time: #storage&dskempty (no games), &dskfail (no answer), &dskpaused (a game runs), &room (too little space on every game page).
const GB = 1024 ** 3, DAY = 86400;

export function makeStorageCommands({ games, find, emit, library, NOW }) {
  const flag = (k) => location.hash.includes('&' + k);
  const USB = new Set(['ea:itt']);
  const ON_C = new Set(['epic', 'custom']);
  const AGO = { 'steam:1174180': 560, 'steam:2358720': 205, 'epic:Sugar': 410 };
  const MEASURED = { 'gog:1207658924': 51.3, 'hydra:steam:367520': 9.1, 'hydra:steam:1145360': 15.2, 'custom:c1': 0.9 };
  const MODS = { 'steam:1245620': 6.2 };   // GB of mods outside of the game's folder
  const measured = new Map(), removing = new Set();
  let measure = { state: 'idle', done: 0, total: 0 }, run = 0;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

  const driveOf = (g) => (USB.has(g.id) ? 'F:\\' : ON_C.has(g.source) ? 'C:\\' : 'D:\\');
  const hexItch = (g) => flag('itch') && g.source === 'itch';
  const rows = () => games.filter((g) => g.installed && g.source !== 'thirdparty' && !(g.system && g.sizeBytes < 1e8) && !flag('dskempty')).map((g) => {
    const own = g.id in MEASURED;
    return {
      id: g.id, title: g.title, source: g.source, drive: driveOf(g), sizeBytes: own ? measured.get(g.id) ?? null : Math.round(g.sizeBytes + (MODS[g.id] || 0) * GB), modsBytes: g.id in MODS ? Math.round(MODS[g.id] * GB) : null, partial: false, pending: own && !measured.has(g.id),
      lastPlayed: g.id in AGO ? NOW - AGO[g.id] * DAY : g.lastPlayed, playtimeSecs: g.playtimeSecs, sharedWith: null,
      remove: driveOf(g) === 'F:\\' || g.source === 'custom' || g.system ? 'none' : hexItch(g) ? 'hex' : ['steam', 'epic', 'ubisoft', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'humble'].includes(g.source) ? 'direct' : ['legacy', 'riot', 'battlenet', 'ea'].includes(g.source) ? 'setup' : g.source === 'gog' ? 'page' : 'launcher', removing: removing.has(g.id),
    };
  }).sort((a, b) => (b.sizeBytes ?? -1) - (a.sizeBytes ?? -1) || a.title.localeCompare(b.title));

  function overview() {
    const list = rows();
    const drive = (id, name, label, kind, total, other, ready = true) => {
      const mine = list.filter((g) => g.drive === id), bytes = mine.reduce((a, g) => a + (g.sizeBytes || 0), 0);
      const used = other * GB + games.filter((g) => g.installed && driveOf(g) === id).reduce((a, g) => a + (g.sizeBytes || 0), 0);
      return { id, name, label, kind, ready, total: ready ? total * GB : 0, free: ready ? Math.max(4 * GB, total * GB - used) : 0, games: bytes, count: mine.length };
    };
    const usb = drive('F:\\', 'F:', '', 'removable', 0, 0, false);
    return { drives: [drive('D:\\', 'D:', 'Games', 'fixed', games.some((g) => g.system) ? 1300 : 1210, 60), drive('C:\\', 'C:', 'Windows', 'fixed', 476, 188), ...(usb.count ? [usb] : [])], games: list, small: games.some((g) => g.system) ? [{ drive: 'D:\\', count: 412, bytes: Math.round(1.7 * GB) }] : [], measure: { ...measure } };
  }

  return {
    storage_overview: async () => { await wait(flag('static') ? 0 : 120); if (flag('dskfail')) throw 'drives could not be read'; return overview(); },
    storage_measure: async ({ force }) => {
      if (measure.state !== 'idle') return;
      const todo = games.filter((g) => g.installed && g.id in MEASURED && (force || !measured.has(g.id)));
      if (!todo.length) return;
      const my = ++run;
      measure = { state: flag('dskpaused') ? 'paused' : 'running', done: 0, total: todo.length };
      emit('storage-changed', { ...measure });
      if (flag('dskpaused')) return;
      (async () => {
        for (const g of todo) {
          await wait(1300);
          if (my !== run) return;
          measured.set(g.id, Math.round(MEASURED[g.id] * GB));
          measure = { ...measure, done: measure.done + 1 };
          emit('storage-changed', { ...measure });
        }
        measure = { state: 'idle', done: 0, total: 0 };
        emit('storage-changed', { ...measure });
      })();
    },
    storage_cancel: async () => { run++; if (measure.state === 'idle') return; measure = { state: 'idle', done: 0, total: 0 }; emit('storage-changed', { ...measure }); },
    storage_remove: async ({ id }) => {
      const g = find(id);
      if (!g || !g.installed) throw 'game is not installed';
      removing.add(id);
      setTimeout(() => { removing.delete(id); g.installed = false; g.sizeBytes = null; g.installDir = null; emit('library-changed', library()); }, 4000);
      return hexItch(g) ? 'hex' : ['steam', 'epic', 'ubisoft', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'humble'].includes(g.source) ? 'direct' : ['legacy', 'riot', 'battlenet', 'ea'].includes(g.source) ? 'setup' : g.source === 'gog' ? 'page' : 'launcher';
    },
    storage_room: async ({ need }) => {
      if (!flag('room')) return null;
      return { short: { name: 'D:', free: Math.round(Math.min(11.4 * GB, need / 2)) }, fits: need < 60 * GB ? { name: 'C:', free: 201 * GB } : null };
    },
  };
}
