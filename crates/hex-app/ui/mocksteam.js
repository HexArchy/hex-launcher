// Mock of the Steam account switcher (see crates/hex-app/src/steamswitch.rs and hex-accounts/src/steamswitch.rs).
// Design-time: #...&nosteam (no accounts), #...&steamone (one account), #...&steam2 (two accounts),
// #...&steamlogin (Steam asks for the password after the restart), #...&steamfail (Steam does not exit in time),
// #...&shelves (Steam has favourites, hidden games and collections that Hex does not),
// #...&steamrun (a Steam game is running, the switch is refused), #...&steamoff (Steam is closed: no question before Hex is added to it).

const flag = (f) => location.hash.includes(f);   // read on every call: design-time routes change the hash after load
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
    `<text x="48" y="64" text-anchor="middle" font-family="Segoe UI, system-ui, sans-serif" font-weight="700" font-size="48" fill="#fff">${[...name][0].toUpperCase()}</text></svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

export function makeSteamCommands({ games, find, emit, library, collections, setCollections }) {
  let active = 0;                       // index into PEOPLE
  let inSteam = false;                  // Hex is an entry of the Steam library
  const entry = () => ({ available: !flag('nosteam') && !flag('deck'), installed: inSteam, running: !flag('steamoff') });
  let taken = null;                     // what the shelves of Steam brought, for the undo
  const shelf = (name, n, partly = false) => ({ name, games: n, partly });
  const shelves = () => (!flag('shelves') || taken ? null : { favorites: 3, hidden: 5, leftOut: 2, collections: [shelf('Co-op', 4), shelf('Roguelike', 6, true), shelf('На вечер', 2), shelf('RPG', 5), shelf('Demos', 1), shelf('Racing', 2), shelf('Strategy', 3), shelf('Later', 7)] });
  const gone = new Set();               // removed by steam_forget
  // indexes into PEOPLE that exist now: 1 with &steamone, 2 with &steam2, otherwise all 5
  const alive = () => PEOPLE.map((p, i) => i).filter((i) => !gone.has(i) && i < (flag('steamone') ? 1 : flag('steam2') ? 2 : PEOPLE.length));
  // installed Steam games are spread over the accounts; the first ones stay with the active account
  const steamInstalled = () => games.filter((g) => g.source === 'steam' && g.installed);
  const ownerIdx = (g) => { const a = alive(), k = [0, 0, 1, 0, 3, 2, 1][steamInstalled().indexOf(g) % 7]; return a.includes(k) ? k : a[k % a.length]; };
  const view = () => ({
    available: !flag('nosteam'), running: true, active: flag('nosteam') ? null : PEOPLE[active][0],
    accounts: flag('nosteam') ? [] : alive().map((i) => ({
      steamId: PEOPLE[i][0], accountName: PEOPLE[i][1], name: PEOPLE[i][2], remembered: REMEMBERED[i], active: i === active, avatar: avatar(PEOPLE[i][2], i),
      games: steamInstalled().filter((g) => ownerIdx(g) === i).length,
    })),
  });
  return {
    steam_entry_status: async () => entry(),
    steam_entry_set: async ({ on }) => {
      if (flag('steamrun')) throw 'game-running';
      await sleep(flag('steamoff') ? 60 : 1200);
      if (flag('steamfail')) throw 'shutdown-timeout';
      inSteam = !!on;
      return entry();
    },
    steam_shelves_preview: async () => shelves(),
    steam_shelves_take: async () => {
      const v = shelves(), of = (n, from = 0) => games.slice(from, from + n);
      if (!v) return { favorites: 0, hidden: 0, collections: 0, games: 0 };
      const old = games.map((g) => [g, { favorite: g.favorite, collections: [...g.collections] }]), colls = [...collections()];
      for (const g of of(v.favorites)) g.favorite = true;
      setCollections([...new Set([...colls, ...v.collections.map((c) => c.name)])]);
      v.collections.forEach((c, i) => { for (const g of of(c.games, i)) if (!g.collections.includes(c.name)) g.collections.push(c.name); });
      taken = { old, colls };
      emit('library-changed', library());
      return { favorites: v.favorites, hidden: v.hidden, collections: v.collections.length, games: 14 };
    },
    steam_shelves_undo: async () => {
      if (!taken) throw 'nothing to undo';
      for (const [g, v] of taken.old) Object.assign(g, v);
      setCollections(taken.colls);
      taken = null;
      emit('library-changed', library());
      return 14;
    },
    steam_accounts: async () => { await sleep(120); return view(); },
    steam_game_owner: async ({ id }) => {
      await sleep(80);
      const g = find(id) || (flag('smock') ? { id, source: 'steam', installed: true } : null);   // with &smock the real app's library is not the mock one
      if (flag('nosteam') || flag('steamone') || !g || g.source !== 'steam' || !g.installed) return null;
      const known = steamInstalled().indexOf(g) >= 0, a = alive();
      const i = known ? ownerIdx(g) : a[1 % a.length], p = PEOPLE[i];
      return { steamId: p[0], name: p[2], active: i === active, remembered: REMEMBERED[i] };
    },
    steam_switch: async ({ steamId, playId }) => {
      const i = alive().find((k) => PEOPLE[k][0] === steamId);
      if (i == null) throw 'unknown-account';
      if (flag('steamrun')) throw 'game-running';
      if (i === active) return { status: 'already', played: false };
      await sleep(1800);
      if (flag('steamfail')) throw 'shutdown-timeout';
      active = i;
      emit('steam-accounts-changed', view());
      if (flag('steamlogin') || !REMEMBERED[i]) return { status: 'login', played: false };
      let played = false;
      if (playId) { try { await mockPlay(playId); played = true; } catch { /* the game did not start */ } }
      return { status: 'switched', played };
    },
    steam_forget: async ({ steamId }) => {
      const i = alive().find((k) => PEOPLE[k][0] === steamId);
      if (i == null) throw 'unknown-account';
      if (flag('steamrun')) throw 'steam-running';
      if (i === active) throw 'active-account';
      await sleep(200);
      gone.add(i);
      emit('steam-accounts-changed', view());
    },
  };
}

let mockPlay = async () => {};
/** mock.js hands over its own `play`, so "switch and play" starts the game like a normal Play. */
export function setSteamPlay(fn) { mockPlay = fn; }
