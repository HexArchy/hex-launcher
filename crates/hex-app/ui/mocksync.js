// Mock of the sync commands, see crates/hex-app/src/sync.rs. Design-time: #syncon (on, two PCs), #syncfail (the folder is gone), #syncwait (a file is
// still copying, another only in the cloud), #syncnew (the other PC has a newer Hex), #syncnone (no cloud folder here), #syncused (another PC was first), #synclocked (a password is set), #syncask (this PC does not know it yet: "hex hex hex"), #syncgone (it was taken off elsewhere); #macos and #linux have their own folders.
const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const FOLDERS = {
  win: [['oneDrive', 'OneDrive', 'C:\\Users\\you\\OneDrive'], ['iCloud', 'iCloud Drive', 'C:\\Users\\you\\iCloudDrive'], ['dropbox', 'Dropbox', 'C:\\Users\\you\\Dropbox']],
  macos: [['iCloud', 'iCloud Drive', '/Users/you/Library/Mobile Documents/com~apple~CloudDocs'], ['oneDrive', 'OneDrive', '/Users/you/Library/CloudStorage/OneDrive-Personal']],
  linux: [['syncthing', 'Syncthing: Games', '/home/you/Sync'], ['nextcloud', 'Nextcloud', '/home/you/Nextcloud'], ['network', 'nas', '/mnt/nas']],
};

export const mockOs = () => (flag('macos') ? 'macos' : flag('linux') ? 'linux' : 'win');
export const mockOffers = () => FOLDERS[mockOs()].map(([kind, name, path], i) => ({ kind, name, path, inUse: flag('syncused') && i === 0 }));

export function makeSyncCommands({ emit, NOW }) {
  const on = flag('syncon') || flag('syncfail') || flag('syncwait') || flag('syncnew') || ['synclocked', 'syncask', 'syncgone'].some(flag);
  const os = mockOs();
  const here = { label: 'GAMING-PC', at: NOW - 60, here: true };
  const other = { label: 'LAPTOP', at: NOW - 5 * 3600, here: false };
  const none = flag('syncnone');
  const suggestions = none ? [] : mockOffers();
  let s = {
    enabled: on, folder: on ? FOLDERS[os][0][2] : null, backups: false, running: false, lastOk: on ? NOW - (flag('syncfail') ? 5 * 3600 : 120) : 0, error: flag('syncfail') ? 'noFolder' : flag('syncask') ? 'askPassword' : flag('syncgone') ? 'passwordGone' : null,
    protected: flag('synclocked') || flag('syncgone'), askAgain: false, open: 0,
    devices: on ? [here, other] : [], waiting: flag('syncwait') ? 1 : 0, away: flag('syncwait') ? 1 : 0, newer: flag('syncnew') ? 1 : 0, suggestions,
    turnOn: none && os !== 'linux' ? { win: 'OneDrive', macos: 'iCloud Drive' }[os] : null, noCloud: os === 'linux',
  };
  const done = async (patch) => { await sleep(400); s = { ...s, lastOk: NOW, ...patch }; emit('sync-changed'); return { ...s }; };
  return {
    sync_status: async () => ({ ...s }),
    sync_choose: async ({ path }) => done({ enabled: true, protected: false, folder: path || (os === 'win' ? 'D:\\Sync' : '/data/sync'), devices: [here], error: null }),
    sync_enable: async ({ on: want }) => done({ enabled: want }),
    sync_backups: async ({ on: want }) => done({ backups: want }),
    sync_protect: async () => done({ protected: true, error: null }),
    sync_unlock: async ({ password }) => { await sleep(300); if (password !== 'hex hex hex') throw 'wrongPassword'; return done({ protected: true, error: null }); },
    sync_unprotect: async () => done({ protected: false, error: null }),
    sync_now: async () => done({}),
  };
}
