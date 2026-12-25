// Mock of the backup commands, see crates/hex-app/src/backup.rs. Design-time: #nobackups, #badbackup (the file is damaged), #oldbackup (made by 0.4.9), #pinbackup (the newest is from a profile whose PIN is 1234).
const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function makeBackupCommands({ NOW, getSettings, setSettings }) {
  const D = 86400;
  let list = flag('nobackups') ? [] : [
    { name: 'hex-backup-20261210-190500.json', at: NOW - 2 * D, size: 184000, auto: false, shared: false },
    { name: 'hex-backup-auto-20261204-101500.json', at: NOW - 8 * D, size: 171000, auto: true, shared: false },
    { name: 'hex-backup-20261101-120000.json', at: NOW - 41 * D, size: 9400, auto: false, shared: false },
  ];
  const add = (auto) => {
    const name = `hex-backup-${auto ? 'auto-' : ''}20261212-${100000 + list.length}.json`;
    list = [{ name, at: NOW, size: 186000, auto, shared: false }, ...list];
    return name;
  };
  let given = false;
  const check = (b, pin) => {
    if (!flag('pinbackup') || given || b !== list[0]) return;
    if (!pin) throw 'family:pin:p1';
    if (pin !== '1234') throw 'family:wrong:0';
    given = true;
  };
  const none = { games: 0, gamesLosing: 0, collectionsAdded: 0, collectionsRemoved: 0, customAdded: 0, customRemoved: 0, own: [] };
  const own = [
    { title: 'Old Racer', program: 'D:\\Games\\Old Racer\\racer.exe', args: ['-windowed', '--profile', 'My Profile'] },
    { title: 'Quest', program: 'C:\\Users\\Player\\AppData\\Local\\Programs\\Quest Collection\\bin\\win64\\release\\quest-launcher.exe', args: ['--config=C:\\Users\\Player\\Documents\\Quest\\settings.json', '--no-intro'] },
  ];
  return {
    backup_create: async () => { await sleep(300); return add(false); },
    backup_list: async () => list.map((b) => ({ ...b })),
    backup_open_folder: async () => {},
    backup_preview: async ({ name, pin }) => {
      const b = list.find((x) => x.name === name);
      await sleep(150);
      if (!b) throw 'unreadable';
      if (flag('badbackup')) throw 'damaged';
      check(b, pin);
      if (flag('oldbackup') || b.size < 20000) return { at: b.at, lock: null, version: '0.4.9', profile: '', parts: ['settings', 'wishlist', 'options'], library: null, skipped: 0, looks: 0, looksMissing: 0, wishlist: 6, options: 2, unknown: 0, merge: none, replace: none, wishlistRemoved: 1, sync: false };
      return {
        at: b.at, lock: null, version: '0.5.0', profile: '', parts: ['library', 'settings', 'wishlist', 'options'],
        library: { games: 48, favorites: 7, statuses: 21, collections: 4, playSecs: 1296000, custom: 3, customMissing: 1 },
        skipped: 0, looks: 2, looksMissing: 0, wishlist: 9, options: 3, unknown: 0,
        merge: { ...none, games: 12, collectionsAdded: 1, customAdded: 1, own: own.slice(0, 1) },
        replace: { ...none, games: 14, gamesLosing: 5, collectionsAdded: 1, collectionsRemoved: 1, customAdded: 1, own },
        wishlistRemoved: 2, sync: flag('syncon'),
      };
    },
    backup_restore: async ({ name, parts }) => {
      if (!list.some((b) => b.name === name)) throw 'unreadable';
      await sleep(500);
      const safety = add(true);
      if (parts.includes('settings')) setSettings({ theme: 'graphite', accent: 'grey' });
      return { settings: getSettings(), safety };
    },
  };
}
