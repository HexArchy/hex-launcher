// Mock of the friends commands (same names / shapes as crates/hex-app/src/friends.rs, merge as in hex-accounts/src/friends.rs).
// Design-time flags in the hash: #...&nofriends (switched off), #...&nofacc (nothing connected), #...&fempty (no friends),
// #...&ferr (Epic key expired, Xbox offline), #...&floading (slow first answer), #...&fmock (use this mock inside the real app).

const H = location.hash;
const flag = (f) => H.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PLATFORMS = ['steam', 'xbox', 'epic'];

const G = (title, appid) => ({ title, appid: appid || null });
// [platform, id, name, state, game]
const RAW = [
  ['steam', '76561198000000011', 'Артём', 'online', G('Dota 2', 570)],
  ['steam', '76561198000000012', 'Maria', 'online', G('Counter-Strike 2', 730)],
  ['steam', '76561198000000013', 'neon_fox', 'online', G("Baldur's Gate 3", 1086940)],
  ['steam', '76561198000000014', 'Kate', 'away', G('ELDEN RING', 1245620)],
  ['steam', '76561198000000015', 'Дима', 'online', null],
  ['steam', '76561198000000016', 'Sasha', 'away', null],
  ['steam', '76561198000000017', 'Ivan', 'offline', null],
  ['steam', '76561198000000018', 'Olga', 'offline', null],
  ['steam', '76561198000000019', 'Pavel', 'offline', null],
  ['xbox', '2535400000000021', 'Артём', 'online', G('Forza Horizon 5', null)],
  ['xbox', '2535400000000022', 'HaloFan', 'online', G('Halo Infinite', null)],
  ['xbox', '2535400000000023', 'Sasha', 'offline', null],
  ['xbox', '2535400000000024', 'Lena K', 'offline', null],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e01', 'Maria', 'unknown', null],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e02', 'Ded Moroz', 'unknown', null],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e03', 'Kate', 'unknown', null],
];

const rank = { online: 3, away: 2, offline: 1, unknown: 0 };
const norm = (s) => s.toLowerCase().replace(/ё/g, 'е').split(/\s+/).filter(Boolean).join(' ');
const prio = (p) => { const i = PLATFORMS.indexOf(p); return i < 0 ? PLATFORMS.length : i; };
const CHAT = { steam: true };
const PROFILE = { steam: true, xbox: true, epic: true };

export function makeFriendsCommands({ emit }) {
  const cfg = { enabled: !flag('nofriends') && (flag('fmock') || flag('friends') || flag('fempty') || flag('ferr') || flag('floading') || flag('nofacc') || flag('fon')), off: [], links: [], apart: [] };
  const connected = { steam: !flag('nofacc'), epic: !flag('nofacc'), xbox: !flag('nofacc') && !flag('noxbox') };
  let xboxName = connected.xbox ? 'KnightX' : null;
  let busyXbox = false;
  const status = () => {
    const s = {};
    for (const p of PLATFORMS) if (connected[p] && !cfg.off.includes(p)) s[p] = { state: 'ok', note: p === 'epic' ? 'noPresence' : null };
    if (flag('ferr')) { if (s.epic) s.epic = { state: 'expired', note: 'noPresence' }; if (s.xbox) s.xbox = { state: 'network', note: null }; }
    return s;
  };

  function merge(friends) {
    const key = (f) => `${f.platform}:${f.id}`;
    const byKey = new Map(friends.map((f) => [key(f), f]));
    const groups = []; const placed = new Map();
    for (const link of cfg.links) {
      const m = link.map((k) => byKey.get(k)).filter((f) => f && !placed.has(key(f)));
      if (m.length > 1) { m.forEach((f) => placed.set(key(f), groups.length)); groups.push(m); }
    }
    const rest = friends.filter((f) => !placed.has(key(f))).sort((a, b) => prio(a.platform) - prio(b.platform) || (a.id < b.id ? -1 : 1));
    for (const f of rest) {
      const n = norm(f.name);
      const free = [...n].length >= 2 && !cfg.apart.includes(key(f));
      let gi = free ? groups.findIndex((g) => g.some((m) => norm(m.name) === n) && g.every((m) => m.platform !== f.platform) && g.every((m) => !cfg.apart.includes(key(m)))) : -1;
      if (gi < 0) { groups.push([]); gi = groups.length - 1; }
      groups[gi].push(f); placed.set(key(f), gi);
    }
    const people = groups.filter((g) => g.length).map((g) => {
      g.sort((a, b) => prio(a.platform) - prio(b.platform) || (a.id < b.id ? -1 : 1));
      const shown = g.find((f) => f.game && f.state !== 'offline');
      return {
        key: key(g[0]), name: g[0].name, avatar: g.find((f) => f.avatar)?.avatar || null,
        state: g.map((f) => f.state).sort((a, b) => rank[b] - rank[a])[0],
        game: shown ? shown.game : null, gamePlatform: shown ? shown.platform : null,
        accounts: g.map((f) => ({ platform: f.platform, id: f.id, name: f.name, canChat: !!CHAT[f.platform], canProfile: !!PROFILE[f.platform] })),
      };
    });
    const tier = (p) => (p.game ? 0 : ['online', 'away'].includes(p.state) ? 1 : 2);
    return people.sort((a, b) => tier(a) - tier(b) || (a.game && b.game ? norm(a.game.title).localeCompare(norm(b.game.title)) : 0) || norm(a.name).localeCompare(norm(b.name)));
  }

  const friends = () => (flag('fempty') ? [] : RAW.filter(([p]) => connected[p] && !cfg.off.includes(p)).map(([platform, id, name, state, game]) => {
    // with a failing platform the list stays (stale); its state shows in the lines
    let st = state, g = game;
    if (platform === 'steam' && flag('fempty')) { st = 'offline'; g = null; }
    return { platform, id, name, state: st, game: g, avatar: platform === 'xbox' ? null : null };
  }));

  const view = () => {
    if (!cfg.enabled) return { enabled: false, people: [], platforms: [], inGame: 0, online: 0, updatedAt: 0 };
    const all = friends();
    const people = merge(all);
    const st = status();
    return {
      enabled: true, people,
      platforms: PLATFORMS.filter((p) => st[p]).map((p) => ({ platform: p, state: st[p].state, note: st[p].note, count: all.filter((f) => f.platform === p).length })),
      inGame: people.filter((p) => p.game).length, online: people.filter((p) => ['online', 'away'].includes(p.state)).length,
      updatedAt: Math.floor(Date.now() / 1000) - 95,
    };
  };
  const count = () => { const v = view(); return { enabled: v.enabled, inGame: v.inGame, online: v.online }; };
  const cfgView = () => ({
    enabled: cfg.enabled,
    platforms: PLATFORMS.map((p) => ({ platform: p, on: !cfg.off.includes(p), connected: connected[p], name: p === 'xbox' ? xboxName : null })),
    linked: cfg.links.length, xboxBusy: busyXbox, eaSoon: false,
  });
  const changed = () => emit('friends-changed', count());

  return {
    friends_get: async () => { if (flag('floading')) await sleep(4000); else await sleep(250); return view(); },
    friends_count: () => count(),
    friends_get_config: () => cfgView(),
    friends_set_config: async ({ enabled, platform, on }) => {
      if (enabled != null) cfg.enabled = !!enabled;
      if (platform != null && on != null) { if (!PLATFORMS.includes(platform)) throw 'unknown platform'; cfg.off = cfg.off.filter((x) => x !== platform); if (!on) cfg.off.push(platform); }
      changed(); return cfgView();
    },
    friends_link: async ({ key, other }) => {
      const p = view().people; const a = p.find((x) => x.key === key), b = p.find((x) => x.key === other);
      if (!a || !b) throw 'unknown person';
      const keys = [...a.accounts, ...b.accounts].map((x) => `${x.platform}:${x.id}`);
      const joined = new Set(keys);
      cfg.links = cfg.links.filter((g) => { if (g.some((k) => joined.has(k))) { g.forEach((k) => joined.add(k)); return false; } return true; });
      cfg.links.push([...joined]); cfg.apart = cfg.apart.filter((k) => !joined.has(k)); changed();
    },
    friends_unlink: async ({ key }) => {
      const a = view().people.find((x) => x.key === key); if (!a) throw 'unknown person';
      const keys = a.accounts.map((x) => `${x.platform}:${x.id}`);
      cfg.links = cfg.links.map((g) => g.filter((k) => !keys.includes(k))).filter((g) => g.length > 1);
      keys.forEach((k) => { if (!cfg.apart.includes(k)) cfg.apart.push(k); }); changed();
    },
    friends_open: async ({ platform, id, action }) => {
      const f = RAW.find((r) => r[0] === platform && r[1] === id); if (!f) throw 'unknown friend';
      if (!(action === 'chat' ? CHAT : PROFILE)[platform]) throw 'no such link';
    },
    friends_xbox_sign_in: async () => {
      busyXbox = true; await sleep(flag('slowsign') ? 60000 : 1800); busyXbox = false;
      if (flag('signfail')) return cfgView();
      connected.xbox = true; xboxName = 'KnightX'; changed(); return cfgView();
    },
    friends_xbox_cancel: async () => { busyXbox = false; },
    friends_xbox_sign_out: async () => { connected.xbox = false; xboxName = null; changed(); return cfgView(); },
  };
}
