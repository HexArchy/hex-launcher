// Mock of the friends commands (see crates/hex-app/src/friends.rs; the merge mirrors hex-accounts/src/friends.rs).
// Design-time: #...&nofriends (switched off), #...&nofacc (nothing connected), #...&fempty (no friends),
// #...&ferr (Epic key expired, Xbox offline), #...&nosteam / &noepic / &noea / &noxbox (that account is not connected), #...&viakey (Steam not signed in, the Web API key sees the list), #...&floading (slow first answer), #...&fmany (200 more people), #...&fmock (use this mock inside the real app),
// #...&social (invitations are on), &joincard (a friend can be joined), &privgames (Steam hides the friend's games), &joingone (the session is over), &nowait (answers at once), &noclient (the apps of Epic Games and EA are not on this PC).

const H = location.hash;
const flag = (f) => H.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PLATFORMS = ['steam', 'xbox', 'epic', 'ea'];

// Generated avatars; the same name always gives the same picture.
const hashOf = (str) => { let x = 2166136261; for (const ch of String(str)) { x ^= ch.codePointAt(0); x = Math.imul(x, 16777619); } return x >>> 0; };
const rng = (seed) => () => { seed = (Math.imul(seed ^ (seed >>> 15), 2246822507) + 0x9e3779b9) >>> 0; return (seed >>> 8) / 16777216; };
const PAL = [[212, 78], [28, 72], [150, 58], [262, 62], [340, 66], [48, 80], [188, 70], [10, 70]];
function avatarFor(name) {
  const r = rng(hashOf(String(name).toLowerCase()));
  const [h0, s0] = PAL[Math.floor(r() * PAL.length)];
  const c = (dh, l) => `hsl(${(h0 + dh) % 360} ${s0}% ${l}%)`;
  const kind = Math.floor(r() * 4);
  let body = '';
  if (kind === 0) {   // portrait silhouette
    body = `<circle cx='92' cy='74' r='30' fill='${c(20, 86)}'/><path d='M32 184c4-44 28-66 60-66s56 22 60 66z' fill='${c(20, 86)}'/>`;
  } else if (kind === 1) {   // landscape: sun and hills
    body = `<circle cx='${60 + Math.floor(r() * 64)}' cy='60' r='22' fill='${c(40, 90)}'/><path d='M0 150c30-44 62-50 92-24 24-26 60-30 92 8v50H0z' fill='${c(-20, 26)}'/><path d='M0 172c34-26 70-26 104-4 28-14 54-12 80 2v14H0z' fill='${c(-35, 16)}'/>`;
  } else if (kind === 2) {   // symmetric pixel emblem
    const cell = 28, ox = 22;
    for (let y = 0; y < 5; y++) for (let x = 0; x < 3; x++) if (r() > 0.45) for (const xx of x === 2 ? [2] : [x, 4 - x]) body += `<rect x='${ox + xx * cell + 6}' y='${ox + y * cell + 6}' width='${cell}' height='${cell}' fill='${c(30, 88)}'/>`;
  } else {   // rings
    body = `<circle cx='92' cy='92' r='66' fill='none' stroke='${c(25, 80)}' stroke-width='12'/><circle cx='92' cy='92' r='40' fill='${c(-25, 30)}'/><circle cx='${70 + Math.floor(r() * 44)}' cy='${70 + Math.floor(r() * 44)}' r='16' fill='${c(40, 92)}'/>`;
  }
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 184 184'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='${c(0, 46)}'/><stop offset='1' stop-color='${c(-30, 18)}'/></linearGradient></defs><rect width='184' height='184' fill='url(#g)'/>${body}</svg>`;
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}

// Steam appids the backend finds by title for games of other platforms, so the tile gets real art.
const ART = { 'Halo Infinite': 1240440, 'Forza Horizon 5': 1551360, 'Apex Legends': 1172470 };

const G = (title, appid) => ({ title, appid: appid || null });
const ago = (h) => Math.floor(Date.now() / 1000 - h * 3600);
// [platform, id, name, state, game, { lastSeen, nick }]
const RAW = [
  ['steam', '76561198000000011', 'Артём', 'online', G('Dota 2', 570)],
  ['steam', '76561198000000012', 'Maria', 'online', G('Counter-Strike 2', 730)],
  ['steam', '76561198000000013', 'neon_fox', 'online', G("Baldur's Gate 3", 1086940)],
  ['steam', '76561198000000014', 'Kate', 'away', G('ELDEN RING', 1245620)],
  ['steam', '76561198000000015', 'Дима', 'online', null],
  ['steam', '76561198000000016', 'Sasha', 'away', null],
  ['steam', '76561198000000017', 'Ivan', 'offline', null, { lastSeen: ago(3) }],
  ['steam', '76561198000000018', 'Olga', 'offline', null, { lastSeen: ago(30) }],
  ['steam', '76561198000000019', 'Pavel', 'offline', null],
  ['xbox', '2535400000000021', 'Артём', 'online', G('Forza Horizon 5', null)],
  ['xbox', '2535400000000022', 'HaloFan', 'online', G('Halo Infinite', null)],
  ['xbox', '2535400000000023', 'Sasha', 'offline', null],
  ['xbox', '2535400000000024', 'Lena K', 'offline', null],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e01', 'Maria', 'unknown', null],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e02', 'Ded Moroz', 'unknown', null, { nick: 'Frosty' }],
  ['epic', 'e0a1b2c3d4e5f60718293a4b5c6d7e03', 'Kate', 'unknown', null],
  ['ea', '1000412907', 'Maria', 'online', null],
  ['ea', '1000412911', 'Vik_Storm', 'online', G('Apex Legends', null)],
  ['ea', '1000412915', 'Dmitry R', 'offline', null],
];

// &fmany: a list too long to walk through
if (flag('fmany')) for (let i = 0; i < 200; i++) RAW.push(['steam', String(76561198000001000n + BigInt(i)), `Player ${i + 1}`, i % 20 ? 'offline' : 'online', null, i % 20 ? { lastSeen: ago(i * 7) } : {}]);

const JOINABLE = { key: 'steam:76561198000000013', name: 'neon_fox', title: "Baldur's Gate 3", platform: 'steam', gameId: 'steam:1086940' };

const rank = { online: 3, away: 2, offline: 1, unknown: 0 };
const norm = (s) => s.toLowerCase().replace(/ё/g, 'е').split(/\s+/).filter(Boolean).join(' ');
const prio = (p) => { const i = PLATFORMS.indexOf(p); return i < 0 ? PLATFORMS.length : i; };
const CHAT = { steam: true };
const PROFILE = { steam: true, xbox: true, epic: true };

export function makeFriendsCommands({ emit, games = () => [] }) {
  const social = { on: flag('social'), announce: false, muted: [] };
  if (flag('joincard')) setTimeout(() => emit('social-joinable', JOINABLE), 1500);
  const cfg = { enabled: !flag('nofriends') && (flag('fmock') || flag('friends') || flag('fempty') || flag('ferr') || flag('floading') || flag('nofacc') || flag('fon')), off: [], links: [], apart: [] };
  const connected = { steam: !flag('nofacc') && !flag('nosteam') && !flag('viakey'), epic: !flag('nofacc') && !flag('noepic'), ea: !flag('nofacc') && !flag('noea'), xbox: !flag('nofacc') && !flag('noxbox') };
  const viaKey = () => flag('viakey') && !flag('nofacc') && !connected.steam;   // not signed in, but the Web API key sees the list
  const live = (p) => connected[p] || (p === 'steam' && viaKey());
  let xboxName = connected.xbox ? 'KnightX' : null;
  let busyXbox = false;
  const status = () => {
    const s = {};
    for (const p of PLATFORMS) if (live(p) && !cfg.off.includes(p)) s[p] = { state: 'ok', note: p === 'epic' ? 'noPresence' : p === 'steam' && viaKey() ? 'key' : null };
    if (flag('ferr')) { if (s.epic) s.epic = { state: 'expired', note: 'noPresence' }; if (s.xbox) s.xbox = { state: 'network', note: null }; }
    if (/&offline(?=&|$)/.test(location.hash)) for (const p of Object.values(s)) p.state = 'network';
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
      const called = (m) => [m.name, m.nick || ''].map(norm).filter((n) => [...n].length >= 2), mine = called(f);
      let gi = !cfg.apart.includes(key(f)) ? groups.findIndex((g) => g.some((m) => called(m).some((n) => mine.includes(n))) && g.every((m) => m.platform !== f.platform) && g.every((m) => !cfg.apart.includes(key(m)))) : -1;
      if (gi < 0) { groups.push([]); gi = groups.length - 1; }
      groups[gi].push(f); placed.set(key(f), gi);
    }
    const people = groups.filter((g) => g.length).map((g) => {
      g.sort((a, b) => prio(a.platform) - prio(b.platform) || (a.id < b.id ? -1 : 1));
      const shown = g.find((f) => f.game && f.state !== 'offline');
      return {
        key: key(g[0]), name: g[0].nick || g[0].name, avatar: g.find((f) => f.avatar)?.avatar || null,
        state: g.map((f) => f.state).sort((a, b) => rank[b] - rank[a])[0],
        game: shown ? shown.game : null, gamePlatform: shown ? shown.platform : null,
        lastSeen: shown || g.some((f) => ['online', 'away'].includes(f.state)) ? null : Math.max(0, ...g.map((f) => f.lastSeen || 0)) || null,
        accounts: g.map((f) => ({ platform: f.platform, id: f.id, name: f.name, canChat: !!CHAT[f.platform], canProfile: !!PROFILE[f.platform], canClient: !flag('noclient') && (f.platform === 'epic' || f.platform === 'ea') })),
        join: social.on && g.some((f) => `${f.platform}:${f.id}` === JOINABLE.key) ? JOINABLE.key : null,
      };
    });
    const tier = (p) => (p.game ? 0 : ['online', 'away'].includes(p.state) ? 1 : 2);
    return people.sort((a, b) => tier(a) - tier(b) || (a.game && b.game ? norm(a.game.title).localeCompare(norm(b.game.title)) : 0) || (b.lastSeen || 0) - (a.lastSeen || 0) || norm(a.name).localeCompare(norm(b.name)));
  }

  const friends = () => (flag('fempty') ? [] : RAW.filter(([p]) => live(p) && !cfg.off.includes(p)).map(([platform, id, name, state, game, more]) => {
    // a failing platform keeps its (stale) list
    let st = state, g = game;
    if (platform === 'steam' && flag('fempty')) { st = 'offline'; g = null; }
    return { platform, id, name, state: st, game: g && { ...g, appid: g.appid || ART[g.title] || null }, avatar: avatarFor(name), ...more };
  }));

  const view = () => {
    if (!cfg.enabled) return { enabled: false, social: false, muted: [], people: [], platforms: [], inGame: 0, online: 0, updatedAt: 0 };
    const all = friends();
    const people = merge(all);
    const st = status();
    return {
      enabled: true, social: social.on, muted: people.filter((p) => p.accounts.some((a) => social.muted.includes(`${a.platform}:${a.id}`))).map((p) => p.key), people,
      platforms: PLATFORMS.filter((p) => st[p]).map((p) => ({ platform: p, state: st[p].state, note: st[p].note, count: all.filter((f) => f.platform === p).length })),
      inGame: people.filter((p) => p.game).length, online: people.filter((p) => ['online', 'away'].includes(p.state)).length,
      updatedAt: Math.floor(Date.now() / 1000) - 95,
    };
  };
  const count = () => { const v = view(); return { enabled: v.enabled, inGame: v.inGame, online: v.online }; };
  const cfgView = () => ({
    enabled: cfg.enabled,
    platforms: PLATFORMS.map((p) => ({ platform: p, on: !cfg.off.includes(p), connected: live(p), name: p === 'xbox' ? xboxName : null, beta: p === 'ea', viaKey: p === 'steam' && viaKey() })),
    linked: cfg.links.length, xboxBusy: busyXbox, social: social.on, announce: social.announce, muted: social.muted.length,
  });
  const changed = () => emit('friends-changed', count());

  return {
    // mock.js sign-in (Steam, Epic, EA) connects the platform for friends too
    friends_mock_connect: ({ source, on }) => { if (source in connected) { connected[source] = !!on; changed(); } },
    friends_get: async () => { if (flag('floading')) await sleep(4000); else await sleep(250); return view(); },
    friends_count: () => count(),
    friends_get_config: () => cfgView(),
    friends_set_config: async ({ enabled, invites, platform, on }) => {
      if (enabled != null) { cfg.enabled = !!enabled; social.on = cfg.enabled && (!!invites || social.on); social.announce &&= social.on; }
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
      if (!(action === 'chat' ? CHAT : action === 'client' ? { epic: true, ea: true } : PROFILE)[platform]) throw 'no such link';
    },
    social_set: async ({ on, announce, unmute }) => {
      if (on != null) social.on = !!on;
      if (announce != null) social.announce = !!announce;
      social.announce &&= social.on;
      if (unmute) social.muted = [];
      changed(); return cfgView();
    },
    social_mute: async ({ key, on }) => {
      const p = view().people.find((x) => x.key === key || x.accounts.some((a) => `${a.platform}:${a.id}` === key)); if (!p) throw 'unknown person';
      const keys = p.accounts.map((a) => `${a.platform}:${a.id}`);
      social.muted = social.muted.filter((k) => !keys.includes(k)); if (on) social.muted.push(...keys);
      changed();
    },
    social_games: async ({ key }) => {
      if (!flag('nowait')) await sleep(400);
      const p = view().people.find((x) => x.key === key); if (!p || !social.on) throw 'off';
      const st = p.accounts.some((a) => a.platform === 'steam');
      const theirs = !st ? 'unknown' : flag('privgames') ? 'private' : 'shown';
      const rows = games().filter((g) => !g.hidden && g.owned !== false && !['custom', 'itch', 'hydra', 'thirdparty', 'emulators'].includes(g.source))
        .map((g) => ({ id: g.id, title: g.title, both: theirs === 'shown' && g.source === 'steam' && hashOf(g.id + key) % 3 === 0 }));
      return { theirs, rows: rows.sort((a, b) => b.both - a.both) };
    },
    // the verdicts take turns, so that every wording can be looked at: #...&verdict=<kind> fixes one
    social_check: async ({ key, id }) => {
      if (!flag('nowait')) await sleep(500);
      const p = view().people.find((x) => x.key === key), g = games().find((x) => x.id === id); if (!p || !g) throw 'unknown game';
      const a = p.accounts.find((x) => x.platform === g.source) || p.accounts[0], same = a.platform === g.source;
      const want = /[&#]verdict=(\w+)/.exec(H);
      const kind = want ? want[1] : same ? 'together' : ['together', 'unknown', 'limited', 'sameStore'][hashOf(id) % 4];
      const verdict = { kind, store: kind === 'sameStore' ? 'steam' : null, account: kind === 'together' && !same ? 'Epic Games' : null, note: kind === 'limited' ? 'Dedicated servers only.' : null };
      return { title: g.title, verdict, copy: g.id, mine: g.source, installed: g.installed, friend: a.platform, friendId: a.id, better: flag('better'), has: same && a.platform === 'steam' ? true : null,
        url: kind === 'unknown' ? null : 'https://www.pcgamingwiki.com/wiki/X', link: g.source === 'steam' ? 'https://store.steampowered.com/app/' + g.id.split(':')[1] : null };
    },
    social_session: async ({ id }) => { if (!flag('nowait')) await sleep(400); return flag('mysession') ? `steam://joinlobby/${id.split(':')[1]}/109775241000000001/76561198000000001` : null; },
    social_join: async () => { await sleep(900); if (flag('joingone')) throw 'gone'; },
    friends_xbox_sign_in: async () => {
      busyXbox = true; await sleep(flag('slowsign') ? 60000 : 1800); busyXbox = false;
      if (flag('signfail')) return cfgView();
      connected.xbox = true; xboxName = 'KnightX'; changed(); return cfgView();
    },
    friends_xbox_cancel: async () => { busyXbox = false; },
    friends_xbox_sign_out: async () => { connected.xbox = false; xboxName = null; changed(); return cfgView(); },
  };
}
