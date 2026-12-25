// Mock of the folder scan (see crates/hex-app/src/folderscan.rs). Everything is made up; no folder is read.
// Design-time: #folders[/review] with &fsslow (a long search), &fsempty (nothing found), &fsgone (the drive went away), &fsfirst (no remembered folders), &fsemu (a portable emulator among them).
const H = location.hash;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// folder, title, programs, sure, why, arguments
const SAMPLE = [
  ['Hollow Knight', 'Hollow Knight', ['Hollow Knight.exe'], 'high', null],
  ['Hades II (v1.0) [GOG]', 'Hades II', ['Hades2.exe', 'x64Vk\\Hades2.exe'], 'high', null],
  ['Stardew_Valley_1.6.15', 'Stardew Valley', ['Stardew Valley.exe'], 'high', null],
  ['The Witcher 3 Wild Hunt', 'The Witcher 3: Wild Hunt', ['bin\\x64\\witcher3.exe', 'bin\\x64_dx12\\witcher3.exe', 'REDprelauncher.exe'], 'high', null],
  ['Disco Elysium', 'Disco Elysium', ['disco.exe'], 'high', null],
  ['Космические рейнджеры HD', 'Космические рейнджеры HD', ['Rangers.exe'], 'medium', 'name'],
  ['STALKER', 'S.T.A.L.K.E.R.: Shadow of Chernobyl', ['bin\\XR_3DA.exe'], 'medium', 'name'],
  ['Tyrian 2000', 'Tyrian 2000', ['DOSBOX\\dosbox.exe'], 'low', 'args', '-conf "dosbox_tyrian.conf" -c exit'],
  ['Two Doors', 'Two Doors', ['alpha.exe', 'omega.exe'], 'low', 'several'],
  ['Old Launcher Game', 'Old Launcher Game', ['Start_launcher.exe'], 'low', 'launcher'],
  ['Utilities', 'Utilities', ['cpuview.exe', 'gpuview.exe'], 'low', 'notGame'],
];

export function makeFolderCommands({ games, emit, library, NOW }) {
  const idle = () => ({ phase: 'idle', root: '', done: 0, total: 0, rows: [], skipped: { launcher: 0, added: 0, installer: 0, empty: 0, links: 0, unreadable: 0 }, capped: null, error: null, added: 0, emulators: 0 });
  let folders = H.includes('fsfirst') ? [] : [
    { path: 'D:\\Games', lastScan: NOW - 6 * 86400, missing: false, fresh: 3, emulators: 0 },
    { path: 'F:\\Old games', lastScan: NOW - 90 * 86400, missing: true, fresh: 0, emulators: 0 },
  ];
  let job = idle(), run = 0, ids = [], n = 0;
  const copy = () => structuredClone(job);
  const tick = () => emit('folder-scan', { phase: job.phase, done: job.done, total: job.total });

  async function scan(my) {
    const total = 42;
    for (let i = 0; i <= total; i++) {
      await sleep(H.includes('fsslow') ? 900 : 25);
      if (my !== run) return;
      job.done = i; job.total = total; tick();
    }
    const none = H.includes('fsempty') || H.includes('fsgone');
    job.rows = none ? [] : SAMPLE.map(([dir, title, programs, sure, why, args], id) => ({
      id, title, dir: job.root + '\\' + dir, programs: [...programs], pick: 0, args: args || '', sure, why, edited: false, before: false, on: sure !== 'low', emulator: false,
    }));
    if (!none && H.includes('fsemu')) job.rows.unshift({ id: 100, title: 'PCSX2', dir: job.root + '\\PCSX2', programs: ['pcsx2-qt.exe'], pick: 0, args: '', sure: 'high', why: null, edited: false, before: false, on: true, emulator: true });
    job.error = H.includes('fsgone') ? 'missing' : null;
    job.skipped = { launcher: 4, added: 2, installer: 1, empty: 3, links: 0, unreadable: 0 };
    job.phase = 'review'; tick();
  }

  // the page's own list of folders, for places without a system dialog (#linux&deck)
  const TREE_FILES = { '/home/deck/Downloads': ['quotes.hexaddon'] };
  const TREE = { '/home/deck': ['Desktop', 'Documents', 'Downloads', 'Games', 'Nextcloud'], '/home/deck/Games': ['Celeste', 'Hollow Knight'], '/run/media/deck/SD': ['Emulation', 'Games', 'steamapps'] };
  let answer = null, wantsFile = false;
  const ask = (title, folder) => new Promise((r) => { if (answer) answer(null); answer = r; wantsFile = !folder; emit('pick-path', { title, folder }); });

  return {
    path_list: async ({ dir }) => {
      const at = (p) => ({ name: p.split('/').pop() || p, path: p });
      if (!dir) return { path: null, parent: null, folders: [at('/home/deck'), at('/run/media/deck/SD'), at('/')], files: [] };
      return { path: dir, parent: dir.replace(/\/[^/]*$/, '') || null, folders: (TREE[dir] || []).map((n) => at(dir + '/' + n)), files: ((wantsFile && TREE_FILES[dir]) || []).map((n) => at(dir + '/' + n)) };
    },
    path_picked: async ({ path }) => { if (answer) answer(path); answer = null; },
    addons_pick: async ({ folder, title, own }) => (own || H.includes('deck') ? ask(title, folder) : folder ? 'D:\\Tools' : 'C:\\Users\\User\\Downloads\\quotes.hexaddon'),
    folder_list: async () => structuredClone(folders),
    folder_forget: async ({ path }) => { folders = folders.filter((f) => f.path !== path); },
    folder_pick: async ({ title, own }) => (own || H.includes('deck') ? ask(title, true) : 'D:\\Games'),
    folder_scan_start: async ({ path }) => {
      if (folders.some((f) => f.path === path && f.missing)) throw 'missing';
      job = { ...idle(), phase: 'scan', root: path };
      scan(++run);
      return copy();
    },
    folder_scan_state: async () => copy(),
    folder_scan_cancel: async () => { run++; job = idle(); },
    folder_scan_edit: async ({ id, title, program, path }) => {
      const r = job.rows.find((x) => x.id === id); if (!r) throw 'unknown row';
      if (title) r.title = title;
      if (path) { r.programs.push(path); r.pick = r.programs.length - 1; }
      if (program != null) r.pick = program;
      r.edited = true;
      return structuredClone(r);
    },
    folder_scan_add: async ({ ids: want }) => {
      const all = job.rows.filter((r) => want.includes(r.id)), rows = all.filter((r) => !r.emulator), emulators = all.length - rows.length;
      ids = rows.map((r) => {
        const id = 'custom:f' + (++n);
        games.push({ id, source: 'custom', title: r.title, installed: true, installDir: r.dir, sizeBytes: null, playtimeSecs: 0, lastPlayed: null, cover: null, hero: null, logo: null, icon: null,
          favorite: false, hidden: false, exeHint: r.programs[r.pick].split('\\').pop(), owned: true, status: null, collections: [], addedAt: NOW });
        return id;
      });
      folders = [{ path: job.root, lastScan: NOW, missing: false, fresh: 0, emulators }, ...folders.filter((f) => f.path !== job.root)];
      job = { ...job, phase: 'done', rows: [], added: ids.length, emulators };
      emit('library-changed', library());
      return { added: ids.length, existing: 0, emulators, failed: [] };
    },
    folder_scan_undo: async () => {
      const gone = ids.length;
      for (const id of ids) { const i = games.findIndex((g) => g.id === id); if (i >= 0) games.splice(i, 1); }
      ids = []; job.added = 0; job.emulators = 0;
      emit('library-changed', library());
      return gone;
    },
  };
}
