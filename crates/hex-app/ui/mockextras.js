// Mock of the game-page extras (same names / shapes as crates/hex-app/src/{launchopts,stats,extras}.rs).
// Design-time flags in the hash: #...&extras (achievements / friends set up), #...&hltb (HowLongToBeat on), #...&nopcgw, #...&noshots,
// #...&nostats (empty play log), #...&nolaunchinfo.

const H = location.hash;
const flag = (f) => H.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const DAY = 86400;

const pad2 = (n) => String(n).padStart(2, '0');
const ymd = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;

export function makeExtraCommands({ games, find, NOW, mockShot, emit }) {
  const cfg = { enabled: flag('extras'), hasKey: flag('extras'), profile: '', hltb: flag('hltb') };
  const opts = {};   // id -> { args, exe }
  const called = [];

  // ---- a deterministic play log over the last ~14 months, from the mock library's play times
  function sessions() {
    if (flag('nostats')) return [];
    const out = [];
    const played = games.filter((g) => g.playtimeSecs > 0).slice(0, 14);
    let seed = 7;
    const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
    for (let d = 0; d < 430; d++) {
      if (rnd() < 0.42 && d > 1) continue;
      const n = 1 + (rnd() < 0.3 ? 1 : 0);
      for (let k = 0; k < n; k++) {
        const g = played[Math.floor(rnd() * rnd() * played.length)];
        const secs = Math.round((20 + rnd() * (rnd() < 0.15 ? 260 : 110)) * 60);
        out.push({ id: g.id, title: g.title, start: NOW - d * DAY - Math.round(rnd() * 14 * 3600) - 1800, secs });
      }
    }
    return out;
  }
  const LOG = sessions();

  const group = (rows, n) => {
    const by = new Map();
    for (const r of rows) {
      const k = r.title.trim().toLowerCase();
      const e = by.get(k) || { id: r.id, title: r.title, secs: 0, sessions: 0 };
      e.secs += r.secs; e.sessions += 1; by.set(k, e);
    }
    return [...by.values()].sort((a, b) => b.secs - a.secs || a.title.localeCompare(b.title)).slice(0, n);
  };
  const period = (rows) => ({ secs: rows.reduce((a, r) => a + r.secs, 0), sessions: rows.length, games: new Set(rows.map((r) => r.title.toLowerCase())).size });
  const dayKey = (ts) => { const d = new Date(ts * 1000); return Math.floor((d.getTime() - d.getTimezoneOffset() * 60000) / 86400000); };

  function stats(year) {
    const today = dayKey(NOW);
    const within = (n) => LOG.filter((r) => { const d = dayKey(r.start); return d <= today && d > today - n; });
    const days = [];
    for (let i = 29; i >= 0; i--) {
      const dn = today - i;
      days.push({ date: ymd(new Date(dn * 86400000 + new Date().getTimezoneOffset() * 60000)), secs: LOG.filter((r) => dayKey(r.start) === dn).reduce((a, r) => a + r.secs, 0) });
    }
    const y = year || new Date(NOW * 1000).getFullYear();
    const mine = LOG.filter((r) => new Date(r.start * 1000).getFullYear() === y);
    const byMonth = Array(12).fill(0);
    const wd = Array(7).fill(0);
    const act = new Set();
    for (const r of mine) { const dt = new Date(r.start * 1000); byMonth[dt.getMonth()] += r.secs; wd[(dt.getDay() + 6) % 7] += r.secs; act.add(dayKey(r.start)); }
    let streak = 0, best = 0, prev = null;
    for (const d of [...act].sort((a, b) => a - b)) { streak = prev === d - 1 ? streak + 1 : 1; best = Math.max(best, streak); prev = d; }
    const longest = [...mine].sort((a, b) => b.secs - a.secs)[0] || null;
    const mx = Math.max(...wd);
    return {
      totalSecs: LOG.reduce((a, r) => a + r.secs, 0), totalSessions: LOG.length,
      today: period(within(1)), week: period(within(7)), month: period(within(30)),
      days, top: group(within(30), 8),
      recent: [...LOG].sort((a, b) => b.start - a.start).slice(0, 8),
      year: { year: y, secs: mine.reduce((a, r) => a + r.secs, 0), sessions: mine.length, games: new Set(mine.map((r) => r.title.toLowerCase())).size, activeDays: act.size,
        longestStreak: best, longestSession: longest, busiestWeekday: mx > 0 ? wd.indexOf(mx) : null, byMonth, top: group(mine, 5) },
      years: [...new Set(LOG.map((r) => new Date(r.start * 1000).getFullYear()))].sort((a, b) => b - a),
    };
  }

  const STEAMISH = (id) => /^steam:\d+$/.test(id);

  return {
    get_launch_options: async ({ id }) => {
      const g = find(id);
      if (!g || flag('nolaunchinfo')) throw 'unknown game';
      const o = opts[id] || { args: '', exe: null };
      const exes = g.installDir ? [g.title.replace(/[^\w]/g, '') + '.exe', 'bin/' + g.title.replace(/[^\w]/g, '') + '64.exe', 'Launcher/start.exe'] : [];
      return { args: o.args, exe: o.exe, exes, argsDirect: g.source === 'steam', canVerify: g.installed && ['steam', 'gog'].includes(g.source),
        canUninstall: g.installed && ['steam', 'gog'].includes(g.source), manageOpensPage: g.source !== 'steam' };
    },
    set_launch_options: async ({ id, args, exe }) => {
      if (!find(id)) throw 'unknown game';
      if (/[\r\n]/.test(args) || args.length > 1000) throw 'bad arguments';
      opts[id] = { args: args.trim(), exe: exe || null };
      called.push(['set_launch_options', id]);
    },
    game_verify: async ({ id }) => { const g = find(id); if (!g || !g.installed || !['steam', 'gog'].includes(g.source)) throw 'this launcher has no such link'; called.push(['verify', id]); },
    game_uninstall: async ({ id }) => { const g = find(id); if (!g || !g.installed || !['steam', 'gog'].includes(g.source)) throw 'this launcher has no such link'; called.push(['uninstall', id]); },
    get_stats: async ({ year }) => { await sleep(150); return stats(year); },

    get_pcgw: async ({ id }) => {
      await sleep(700);
      if (flag('nopcgw') || !(STEAMISH(id) || (find(id) && find(id).source === 'steam'))) return null;
      const t = (find(id) || { title: 'Game' }).title.replace(/[^\w ]/g, '').replace(/ /g, '');
      return { title: t, url: 'https://www.pcgamingwiki.com/wiki/' + t, saves: ['%APPDATA%\\' + t + '\\<user id>', '%USERPROFILE%\\Documents\\' + t + '\\Saves'],
        cloud: ['Steam'], hdr: 'true', ultrawide: 'hackable', controller: 'full' };
    },
    get_local_screenshots: async ({ id }) => {
      await sleep(300);
      const g = find(id);
      if (flag('noshots') || !g || g.source !== 'steam' || !g.installed) return [];
      const i = Math.max(0, games.indexOf(g));
      return [0, 1, 2, 3, 4, 5, 6].map((n) => ({ path: mockShot(i + 3, n + 20), takenAt: NOW - n * 3 * DAY }));
    },
    get_hltb: async ({ id, title }) => {
      await sleep(600);
      if (!cfg.hltb) return null;
      const g = find(id);
      const name = g ? g.title : title;
      if (!name) return null;
      const n = 8 + (name.length * 7) % 40;
      return { name, main: n, plus: Math.round(n * 1.6 * 2) / 2, full: Math.round(n * 2.7 * 2) / 2 };
    },
    get_achievements: async ({ id }) => {
      await sleep(500);
      if (!cfg.enabled || !(STEAMISH(id) || (find(id) && find(id).source === 'steam'))) return null;
      const items = [['Первые шаги', 'Завершите обучение', 1], ['Коллекционер', 'Соберите 50 предметов', 1], ['Неудержимый', 'Победите босса без урона', 1], ['Исследователь', 'Откройте все области карты', 1],
        ['Мастер', 'Завершите игру на высокой сложности', 0], ['Легенда', 'Получите все достижения', 0], ['Скоростной забег', 'Пройдите игру за 3 часа', 0]];
      return { unlocked: 4, total: 31, items: items.map(([name, desc, u], k) => ({ name, desc, unlocked: !!u, at: u ? NOW - (k + 1) * 9 * DAY : null })) };
    },
    get_friends: async ({ id }) => {
      await sleep(500);
      if (!cfg.enabled || !cfg.hasKey || !(STEAMISH(id) || (find(id) && find(id).source === 'steam'))) return null;
      const g = find(id);
      return { total: 38, online: 9, playing: [{ name: 'Артём', game: g ? g.title : 'Эта игра', sameGame: true, avatar: null }, { name: 'Maria', game: 'Counter-Strike 2', sameGame: false, avatar: null }, { name: 'neon_fox', game: "Baldur's Gate 3", sameGame: false, avatar: null }] };
    },
    get_extras_settings: async () => ({ ...cfg }),
    set_extras_settings: async ({ enabled, key, profile, hltb }) => {
      if (key != null) { if (key && !/^[0-9a-fA-F]{32}$/.test(key.trim())) throw 'that is not a Steam Web API key'; cfg.hasKey = !!key.trim(); }
      if (profile != null) cfg.profile = profile.trim();
      if (enabled != null) cfg.enabled = !!enabled;
      if (hltb != null) cfg.hltb = !!hltb;
      return { ...cfg };
    },
    _extrasCalls: () => called,
  };
}
