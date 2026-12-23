// Mock of the sync commands, see crates/hex-app/src/sync.rs. Design-time: #syncon (on, two PCs), #syncfail (the folder is gone), #syncwait (a file is still copying).
const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function makeSyncCommands({ emit, NOW }) {
  const on = flag('syncon') || flag('syncfail') || flag('syncwait');
  const here = { label: 'GAMING-PC', at: NOW - 60, here: true };
  const other = { label: 'LAPTOP', at: NOW - 5 * 3600, here: false };
  let s = {
    enabled: on, folder: on ? 'C:\\Users\\you\\OneDrive' : null, running: false, lastOk: on ? NOW - 60 : 0, error: flag('syncfail') ? 'noFolder' : null,
    devices: on ? [here, other] : [], waiting: flag('syncwait') ? 1 : 0, newer: 0, suggestions: ['C:\\Users\\you\\OneDrive', 'C:\\Users\\you\\Dropbox'],
  };
  const done = async (patch) => { await sleep(400); s = { ...s, lastOk: NOW, ...patch }; emit('sync-changed'); return { ...s }; };
  return {
    sync_status: async () => ({ ...s }),
    sync_choose: async ({ path }) => done({ enabled: true, folder: path || 'D:\\Sync', devices: [here], error: null }),
    sync_enable: async ({ on: want }) => done({ enabled: want }),
    sync_now: async () => done({}),
  };
}
