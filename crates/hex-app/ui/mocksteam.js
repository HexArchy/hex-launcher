// Mock of the Steam account switcher (same names / shapes as crates/hex-app/src/steamswitch.rs + hex-accounts/src/steamswitch.rs).
// Design-time flags in the hash: #...&nosteam (no Steam accounts on this PC), #...&steamone (one account: nothing to switch),
// #...&steamlogin (Steam asks for the password itself after the restart), #...&steamfail (Steam does not exit in time),
// #...&steamrun (a Steam game is running: the switch is refused).

const flag = (f) => location.hash.includes(f);   // read when asked: a design-time route sets the hash after the page loaded
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const PEOPLE = [
  ['76561198000000001', 'hexplayer', 'Рыцарь'], ['76561198000000002', 'night_owl', 'Night Owl'], ['76561198000000003', 'coop_mate', 'Coop Mate'],
  ['76561198000000004', 'kid_acc', 'Маша'], ['76561198000000005', 'old_main', 'Old Main'],
];
const REMEMBERED = [true, true, true, true, false];

// a plain grey disc with the initial: the real app sends Steam's own avatar as a data: URL
function avatar(name, i) {
  const g = ['#6d747f', '#8a8f98', '#575d68', '#9aa0a8', '#4a4f59'][i % 5];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect width="96" height="96" fill="${g}"/>` +
    `<text x="48" y="64" text-anchor="middle" font-family="Segoe UI" font-weight="700" font-size="48" fill="#fff">${[...name][0].toUpperCase()}</text></svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

export function makeSteamCommands({ games, find, emit }) {
  let active = 0;
  const people = () => (flag('steamone') ? PEOPLE.slice(0, 1) : PEOPLE);
  const view = () => ({
    available: !flag('nosteam'), running: true, active: flag('nosteam') ? null : people()[active][0],
    accounts: flag('nosteam') ? [] : people().map(([steamId, accountName, name], i) => ({
      steamId, accountName, name, remembered: REMEMBERED[i], active: i === active, avatar: avatar(name, i),
    })),
  });
  // installed Steam games are spread over the accounts: the 3rd and 5th belong to others (the first ones stay with the active account)
  const steamInstalled = () => games.filter((g) => g.source === 'steam' && g.installed);
  const ownerIdx = (g) => [0, 0, 1, 0, 3, 2, 1][steamInstalled().indexOf(g) % 7];
  return {
    steam_accounts: async () => { await sleep(120); return view(); },
    steam_game_owner: async ({ id }) => {
      await sleep(80);
      const g = find(id) || (flag('smock') ? { id, source: 'steam', installed: true } : null);   // inside the real app (&smock) the library is not the mock one
      if (flag('nosteam') || flag('steamone') || !g || g.source !== 'steam' || !g.installed) return null;
      const known = steamInstalled().indexOf(g) >= 0;
      const i = known ? ownerIdx(g) : 1 + ([...id].reduce((s, c) => s + c.charCodeAt(0), 0) % 4), p = PEOPLE[i];
      return { steamId: p[0], name: p[2], active: i === active, remembered: REMEMBERED[i] };
    },
    steam_switch: async ({ steamId, playId }) => {
      const i = people().findIndex((p) => p[0] === steamId);
      if (i < 0) throw 'unknown-account';
      if (flag('steamrun')) throw 'game-running';
      if (i === active) return { status: 'already', played: false };
      await sleep(1800);
      if (flag('steamfail')) throw 'shutdown-timeout';
      active = i;
      emit('steam-accounts-changed', view());
      if (flag('steamlogin') || !REMEMBERED[i]) return { status: 'login', played: false };
      let played = false;
      if (playId) { try { await commands_play(playId); played = true; } catch (e) { played = false; } }
      return { status: 'switched', played };
    },
  };
  async function commands_play(id) { return mockPlay(id); }
}

let mockPlay = async () => {};
/** mock.js hands over its own `play`, so "switch and play" starts the game like a normal Play. */
export function setSteamPlay(fn) { mockPlay = fn; }
