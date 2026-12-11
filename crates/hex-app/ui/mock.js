// Mock backend used when window.__TAURI__ is absent (plain browser / design work).
// Mirrors the IPC contract in docs/ARCHITECTURE.md exactly: same command names, same JSON shapes.
// 30 fake games, deterministic. cover/hero are inline SVG data URIs for some games and null for
// others, so the UI must handle both (null => generated gradient tile).

const NOW = Math.floor(Date.now() / 1000);
const H = 3600, D = 86400;

const SOURCE_NAMES = {
  steam: 'Steam', epic: 'Epic', ea: 'EA', riot: 'Riot', gog: 'GOG',
  ubisoft: 'Ubisoft', battlenet: 'Battle.net', custom: 'Свои',
};
// Launcher-bar order (matches Source::ALL in hex-core).
const ORDER = ['steam', 'epic', 'ea', 'riot', 'gog', 'battlenet', 'ubisoft', 'custom'];
// Launchers "installed" on the mock PC.
const LAUNCHER_INSTALLED = { steam: true, epic: true, ea: true, riot: true, gog: true, battlenet: true, ubisoft: false, custom: true };

const PALETTES = [
  ['#5b7c99', '#16202b'], ['#8a6f4d', '#251a10'], ['#4f7a6a', '#12251f'], ['#7d7f86', '#1b1d22'],
  ['#9a5b4b', '#2a1511'], ['#5d6f8f', '#141a26'], ['#7a8a5a', '#1c2112'], ['#6b8795', '#13232b'],
];

function art(w, h, i, title) {
  const [a, b] = PALETTES[i % PALETTES.length];
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/>` +
    `<stop offset="1" stop-color="${b}"/></linearGradient></defs>` +
    `<rect width="${w}" height="${h}" fill="url(#g)"/>` +
    `<circle cx="${w * 0.72}" cy="${h * 0.3}" r="${Math.min(w, h) * 0.28}" fill="#fff" opacity=".10"/>` +
    `<text x="${w * 0.08}" y="${h * 0.9}" font-family="Segoe UI" font-weight="700" font-size="${Math.round(h / 12)}" fill="#fff" opacity=".85">${title.replace(/&/g, '&amp;')}</text></svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

// [source, nativeId, title, installed, sizeGB, playHours, lastPlayedDaysAgo|null, favorite, hidden, withArt]
const RAW = [
  ['steam', '578080', 'PUBG: BATTLEGROUNDS', true, 38, 1240, 0.1, true, false, true],
  ['steam', '730', 'Counter-Strike 2', true, 34, 3120, 0.5, true, false, true],
  ['steam', '1091500', 'Cyberpunk 2077', true, 70, 212, 3, true, false, true],
  ['steam', '1245620', 'ELDEN RING', true, 60, 148, 9, false, false, true],
  ['steam', '1174180', 'Red Dead Redemption 2', true, 120, 96, 30, false, false, true],
  ['steam', '1086940', "Baldur's Gate 3", true, 140, 301, 2, true, false, true],
  ['steam', '271590', 'Grand Theft Auto V', false, 105, 77, 200, false, false, true],
  ['steam', '1145360', 'Hades', false, 15, 41, 400, false, false, false],
  ['steam', '2358720', 'Black Myth: Wukong', true, 130, 38, 14, false, false, true],
  ['steam', '1030300', 'Hollow Knight: Silksong', false, 8, 0, null, false, false, false],
  ['steam', '4000', "Garry's Mod", true, 4, 560, 60, false, false, false],
  ['steam', '440', 'Team Fortress 2', false, 26, 900, 500, false, true, false],
  ['epic', 'Fortnite', 'Fortnite', true, 45, 410, 1, true, false, true],
  ['epic', 'Sugar', 'Alan Wake 2', true, 90, 28, 20, false, false, true],
  ['epic', 'Kinglet', 'Control', false, 42, 22, 300, false, false, true],
  ['epic', 'Salt', 'Rocket League', true, 20, 780, 5, false, false, true],
  ['epic', 'Hyacinth', 'Hogwarts Legacy', false, 85, 0, null, false, false, false],
  ['ea', 'apex', 'Apex Legends', true, 75, 650, 0.3, true, false, true],
  ['ea', 'fc25', 'EA SPORTS FC 25', false, 110, 12, 90, false, false, false],
  ['ea', 'itt', 'It Takes Two', true, 50, 18, 120, false, false, true],
  ['ea', 'dead-space', 'Dead Space', false, 50, 0, null, false, false, false],
  ['riot', 'valorant', 'VALORANT', true, 27, 2050, 0.05, true, false, true],
  ['riot', 'lol', 'League of Legends', true, 22, 4300, 0.2, false, false, true],
  ['riot', 'lor', 'Legends of Runeterra', false, 3, 14, 700, false, false, false],
  ['gog', '1207658924', 'The Witcher 3: Wild Hunt', true, 50, 260, 40, true, false, true],
  ['gog', '1207658691', 'Disco Elysium', false, 17, 33, 365, false, false, true],
  ['battlenet', 'ow2', 'Overwatch 2', true, 55, 880, 7, false, false, true],
  ['battlenet', 'd4', 'Diablo IV', false, 90, 64, 180, false, false, true],
  ['battlenet', 'wow', 'World of Warcraft: The War Within With A Very Long Title For Layout Tests', true, 100, 1500, 12, false, false, false],
  ['custom', 'c1', 'Minecraft (TLauncher)', true, 1, 320, 4, false, false, false],
];

const games = RAW.map(([source, native, title, installed, gb, hours, ago, favorite, hidden, withArt], i) => ({
  id: `${source}:${native}`,
  source,
  title,
  installed,
  installDir: installed ? `D:\\Games\\${title.replace(/[^\w ]/g, '')}` : null,
  sizeBytes: installed ? gb * 1024 ** 3 : null,
  playtimeSecs: hours * H,
  lastPlayed: ago == null ? null : Math.floor(NOW - ago * D),
  cover: withArt ? art(600, 900, i, title) : null,
  hero: withArt ? art(1920, 1080, i, title) : null,
  logo: null,
  icon: null,
  favorite,
  hidden,
  exeHint: installed ? `${native}.exe` : null,
}));

// Design-time stress (#...many): grow to ~245 games like the real library.
if (location.hash.includes('many')) {
  const base = [...games];
  for (let i = 0; games.length < 245; i++) {
    const b = base[i % base.length];
    games.push({ ...b, id: `${b.id}-x${i}`, title: `${b.title} ${Math.floor(i / base.length) + 2}`, lastPlayed: b.lastPlayed ? b.lastPlayed - (i + 1) * 3600 : null });
  }
}

// Optional local-only real art (gitignored). Missing file => generated SVG art stays.
try {
  const { art: local } = await import("./mock-local.js");
  let p = 0;
  games.forEach((g, i) => {
    if (!RAW[i][9] || p >= local.length) return;
    const a = local[p++];
    g.cover = a.cover; g.hero = a.hero; g.logo = a.logo;
  });
} catch { /* no local art */ }

// Design-time (#...real): the real library dumped by hex-store's dump_library example (gitignored mock-real.json), art via file:// URLs.
let realLaunchers = null;
if (location.hash.includes('real')) {
  try {
    const j = await (await fetch('mock-real.json')).json();
    const fu = (p) => (p ? 'file:///' + encodeURI(p.replace(/\\/g, '/')) : null);
    games.length = 0;
    for (const g of j.games) games.push({ ...g, cover: fu(g.cover), hero: fu(g.hero), logo: fu(g.logo), icon: null, heroes: (g.heroes || []).map((x) => ({ ...x, path: fu(x.path) })) });
    realLaunchers = j.launchers;
  } catch { /* no dump: keep the fake games */ }
}

let settings = {
  view: 'home', segment: 'installed', sort: 'recent', launcher: null,
  coverSize: 200, showHidden: false, startFullscreen: false, rescanOnStart: true, reduceMotion: location.hash.includes('static'),
  aiUpscale: false, setupDone: !location.hash.includes('wizard'), language: location.hash.includes('lang=en') ? 'en' : 'ru', downloadArt: true,
};
let comp = { id: 'realesrgan', version: '0.2.5.0', state: 'absent', progress: 0, error: null, sizeBytes: 47000000 };

const listeners = new Map(); // event -> Set<fn>
function emit(event, payload) {
  (listeners.get(event) || []).forEach((fn) => fn({ event, payload }));
}

function library() {
  if (realLaunchers) return { games: structuredClone(games), launchers: structuredClone(realLaunchers) };
  const launchers = ORDER.map((s) => {
    const mine = games.filter((g) => g.source === s && !g.hidden);
    return {
      source: s, name: SOURCE_NAMES[s], installed: LAUNCHER_INSTALLED[s],
      gameCount: mine.length, installedCount: mine.filter((g) => g.installed).length,
    };
  }).filter((l) => l.source !== 'custom' || l.gameCount > 0);
  return { games: structuredClone(games), launchers };
}

const find = (id) => games.find((g) => g.id === id);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const commands = {
  get_library: () => library(),
  refresh: async () => { await sleep(400); const l = library(); emit('library-changed', l); return l; },
  play: async ({ id }) => {
    const g = find(id);
    if (!g || !g.installed) throw 'game is not installed';
    emit('game-state', { id, state: 'launching' });
    await sleep(1500);
    emit('game-state', { id, state: 'running' });
    const start = Math.floor(Date.now() / 1000);
    setTimeout(() => {
      g.lastPlayed = start; g.playtimeSecs += 60;
      emit('game-state', { id, state: 'stopped' });
      emit('library-changed', library());
    }, 6000);
  },
  install: async ({ id }) => { if (!find(id)) throw 'unknown game'; },
  open_launcher: async ({ source }) => { if (!SOURCE_NAMES[source]) throw 'unknown source'; },
  open_folder: async ({ id }) => { if (!find(id)?.installDir) throw 'game has no install folder'; },
  set_favorite: async ({ id, favorite }) => { const g = find(id); if (!g) throw 'unknown game'; g.favorite = favorite; emit('library-changed', library()); },
  set_hidden: async ({ id, hidden }) => { const g = find(id); if (!g) throw 'unknown game'; g.hidden = hidden; emit('library-changed', library()); },
  get_settings: () => ({ ...settings }),
  set_settings: ({ settings: s }) => { settings = { ...settings, ...s }; return { ...settings }; },
  get_components: () => [{ ...comp }],
  install_component: async () => {
    comp = { ...comp, state: 'downloading', progress: 0 };
    const tick = () => { comp.progress = Math.min(1, comp.progress + 0.1); if (comp.progress >= 1) comp.state = 'ready'; emit('component-progress', { ...comp }); if (comp.state === 'downloading') setTimeout(tick, 300); };
    setTimeout(tick, 300);
    return { ...comp };
  },
  remove_component: async () => { comp = { ...comp, state: 'absent', progress: 0 }; emit('component-progress', { ...comp }); return { ...comp }; },
  window_minimize: async () => {},
  window_toggle_maximize: async () => false,
  window_close: async () => {},
  window_is_maximized: async () => false,
  window_set_fullscreen: async ({ fullscreen }) => {
    if (fullscreen) document.documentElement.requestFullscreen?.().catch(() => {});
    else if (document.fullscreenElement) document.exitFullscreen();
  },
};

export async function mockInvoke(cmd, args = {}) {
  const fn = commands[cmd];
  if (!fn) throw `unknown command: ${cmd}`;
  return fn(args);
}

export async function mockListen(event, handler) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(handler);
  return () => listeners.get(event).delete(handler);
}
