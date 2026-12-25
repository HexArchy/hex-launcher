// Mock of playing from another PC, see crates/hex-app/src/stream and vibepollo.rs. Design-time flags:
// #sm Moonlight with one PC (it offers Hex and some games); #smtwo a second one that says nothing about its games; #smnone installed but paired with
// nothing; #smsteam no Moonlight, but a synced PC with Steam games; #smsleep the PC sleeps and wakes after 4 s; #smlate it never does; #smsilent nobody
// knows how to wake it; #smfail Moonlight is gone when the game starts; #smsync another PC shares the folder.
// #gfn the GeForce NOW app is installed, with shortcuts to a few games; #gfngone it is gone when it should open.
// The host program here: #novp none, #vpsun Sunshine, #vpon Hex is on its list, #vpgames two games too, #vpown its list is in another file, #vpfail, #vpdecline.
const flag = (f) => new RegExp('[&#]' + f + '(?=&|$)').test(location.hash);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function makeStreamCommands({ games, emit }) {
  const ids = (...titles) => games.filter((g) => titles.includes(g.title)).map((g) => g.id);
  const main = {
    id: '0A1B2C3D-1111-2222-3333-444455556666', name: 'GAMING-PC', paired: !flag('smnone'), hex: true, desktop: true, games: ids('ELDEN RING', 'Hades', 'Control'), known: true,
    has: ids('ELDEN RING', 'Hades', 'Control', 'Grand Theft Auto V', 'Cyberpunk 2077'), steam: false, wake: !flag('smsilent'), mac: null,
  };
  const second = { ...main, id: '99999999-1111-2222-3333-444455556666', name: 'Living Room', hex: false, games: [], known: false, has: [], wake: false };
  const steam = { ...main, id: 'sync:ab12', paired: false, hex: false, desktop: false, games: [], has: ids('Hades', 'Grand Theft Auto V'), steam: true, wake: false };
  const client = ['sm', 'smtwo', 'smnone', 'smsleep', 'smlate', 'smsilent', 'smfail'].some(flag);
  const view = {
    client, pcs: client ? (flag('smtwo') ? [main, second] : [main]) : flag('smsteam') ? [steam] : [],
    sync: flag('syncon') || flag('smsync') || flag('smsteam'), tell: false, others: flag('smsync') || flag('smsteam'),
    cloud: flag('gfn') || flag('gfngone') ? { games: ids('ELDEN RING', 'Hades', 'Alan Wake 2'), shortcuts: true } : null,
  };
  const host = { found: !flag('novp'), name: flag('vpsun') ? 'Sunshine' : 'Vibepollo', installed: flag('vpon') || flag('vpgames'), games: flag('vpgames') ? ids('ELDEN RING', 'Cyberpunk 2077') : [], ownList: flag('vpown') };
  const change = async (patch) => {
    await sleep(700);
    if (flag('vpfail')) throw 'failed';
    if (flag('vpdecline')) throw 'declined';
    Object.assign(host, patch);
    return { status: { ...host, games: [...host.games] }, elevated: !flag('vpuser') };
  };
  let waiting = null;
  return {
    stream_view: async () => structuredClone(view),
    stream_reach: async () => { await sleep(flag('smsleep') || flag('smlate') || flag('smsilent') ? 1500 : 60); return flag('smsilent') ? 'silent' : flag('smsleep') || flag('smlate') ? 'asleep' : 'up'; },
    stream_wake: () => new Promise((r) => { waiting = r; setTimeout(() => r(flag('smlate') ? 'late' : 'up'), 4000); }),
    stream_wake_stop: async () => { if (waiting) waiting('stopped'); },
    stream_start: async ({ how, id }) => {
      if (flag('smfail')) throw 'noMoonlight';
      if (!id || how === 'steam') return;
      emit('game-state', { id, state: 'launching' });
      setTimeout(() => { emit('stage', { id, phase: 'game', reason: '' }); emit('game-state', { id, state: 'running' }); }, 2500);
      setTimeout(() => { emit('stage', { id, phase: 'back', reason: 'exit' }); emit('game-state', { id, state: 'stopped' }); }, 9000);
    },
    stream_open: async () => {},
    stream_site: async () => {},
    cloud_start: async ({ id }) => { await sleep(100); if (flag('gfngone') || !view.cloud) throw 'noCloud'; return view.cloud.games.includes(id); },
    bluetooth_open: async () => {},
    autostart_open: async () => {},
    stream_set_mac: async ({ pc, mac }) => {
      if (mac && !/^([0-9a-f]{2}[:.\- ]?){5}[0-9a-f]{2}$/i.test(mac.trim())) throw 'badMac';
      view.pcs = view.pcs.map((p) => (p.id === pc ? { ...p, mac: mac || null, wake: !!mac || p.wake } : p));
      return structuredClone(view);
    },
    stream_tell: async ({ on }) => { await sleep(300); view.tell = on; },
    stream_host_games: ({ ids: want }) => change({ games: want }),
    vibepollo_status: async () => ({ ...host, games: [...host.games] }),
    vibepollo_add: () => change({ installed: true }),
    vibepollo_remove: () => change({ installed: false, games: [] }),
  };
}
