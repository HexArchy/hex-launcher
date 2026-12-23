// Mock of the save backup (see crates/hex-app/src/saves.rs).
// Design-time: #...&savesnone (nothing found), &saveslarge (asks first), &savesrun (the game is running), &savesfail (a file is in use).

const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const MB = 1024 ** 2;

export function makeSavesCommands({ find, NOW, emit }) {
  const games = new Map();
  let autoAll = false, keep = 5;
  const st = (id) => {
    if (!games.has(id)) {
      const g = find(id), name = ((g && g.title) || 'Game').replace(/[^\w ]/g, '');
      const none = flag('savesnone');
      games.set(id, {
        auto: null,
        places: none ? [] : [
          { key: `C:\\Users\\Player\\Saved Games\\${name}`, by: 'wiki', excluded: false, bytes: 34 * MB, files: 12, error: null },
          { key: `C:\\Users\\Player\\AppData\\Local\\${name}\\Saved\\SaveGames`, by: 'wiki', excluded: true, bytes: 210 * 1024, files: 3, error: null },
        ],
        backups: none ? [] : [
          { id: '3-auto', at: NOW - 3 * 3600, kind: 'auto', bytes: 34 * MB, files: 12 },
          { id: '2-safety', at: NOW - 27 * 3600, kind: 'safety', bytes: 33 * MB, files: 12 },
          { id: '1-manual', at: NOW - 9 * 86400, kind: 'manual', bytes: 28 * MB, files: 10 },
        ],
      });
    }
    return games.get(id);
  };
  const add = (s, kind) => s.backups.unshift({ id: `${Date.now()}-${kind}`, at: Math.floor(Date.now() / 1000), kind, bytes: 34 * MB, files: 12 });
  const place = (s, key) => { const p = s.places.find((x) => x.key === key); if (!p) throw 'unknown place'; return p; };

  return {
    saves_info: async ({ id }) => {
      await sleep(400);
      const s = st(id), steam = id.startsWith('steam:');
      return JSON.parse(JSON.stringify({
        places: s.places, expected: flag('savesnone') ? '%APPDATA%\\Game\\<user id>' : null, registry: flag('savesnone'), backups: s.backups,
        auto: s.auto ?? autoAll, autoAll, keep, cloud: steam ? { name: 'Steam', sure: true } : null, running: flag('savesrun'), lastError: null, busy: null, interrupted: false,
      }));
    },
    saves_backup: async ({ id, allowLarge }) => {
      await sleep(900);
      if (flag('savesfail')) throw 'locked';
      if (flag('saveslarge') && !allowLarge) return { status: 'large', bytes: 2300 * MB, files: 840 };
      add(st(id), 'manual'); emit('saves-changed', { id });
      return { status: 'done', bytes: 34 * MB, files: 12 };
    },
    saves_restore: async ({ id }) => {
      await sleep(900);
      if (flag('savesrun')) throw 'running';
      if (flag('savesfail')) throw 'locked';
      add(st(id), 'safety'); emit('saves-changed', { id });
      return true;
    },
    saves_delete: async ({ id, backup }) => { const s = st(id); s.backups = s.backups.filter((b) => b.id !== backup); },
    saves_set: async (a) => { if (a.id && a.auto != null) st(a.id).auto = a.auto; if (a.autoAll != null) autoAll = a.autoAll; if (a.keep) keep = a.keep; },
    saves_settings: async () => ({ autoAll }),
    saves_place: async ({ id, key, what }) => {
      const s = st(id), p = place(s, key);
      if (what === 'remove') s.places = s.places.filter((x) => x !== p);
      else if (what !== 'open') p.excluded = what === 'exclude';
    },
    saves_open_backups: async () => {},
    saves_pick_folder: async ({ id }) => {
      await sleep(300);
      const key = 'D:\\Games\\Saves\\' + id.replace(/\W/g, '_');
      if (!st(id).places.some((p) => p.key === key)) st(id).places.push({ key, by: 'user', excluded: false, bytes: 6 * MB, files: 4, error: null });
      return true;
    },
  };
}
