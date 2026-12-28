// Mock backend used when window.__TAURI__ is absent (plain browser / design work).
// Same command names and JSON shapes as the IPC contract in docs/ARCHITECTURE.md.
// Some games get inline SVG art, others null, so the UI has to handle both.

import { copyIn } from './js/rules.js';
import { makeShopCommands, mockStoreTitle } from './mockshop.js';
import { makeSysCommands } from './mocksys.js';
import { makeExtraCommands } from './mockextras.js';
import { makePlayCommands } from './mockplay.js';
import { makeYearCommands } from './mockyear.js';
import { makeFriendsCommands } from './mockfriends.js';
import { makeMcpCommands } from './mockmcp.js';
import { makePhoneCommands } from './mockphone.js';
import { makeCouchCommands } from './mockcouch.js';
import { makeTrophyCommands } from './mocktrophies.js';
import { makeMediaCommands } from './mockmedia.js';
import { makeGoodForCommands } from './mockgoodfor.js';
import { makeOverlayCommands } from './mockoverlay.js';
import { makeIngameCommands } from './mockingame.js';
import { makeSteamCommands, setSteamPlay } from './mocksteam.js';
import { makeCustomCommands } from './mockcustom.js';
import { makeCopyCommands } from './mockcopies.js';
import { makeEdits } from './mockedit.js';
import { makeSavesCommands } from './mocksaves.js';
import { makeModsCommands } from './mockmods.js';
import { makeFolderCommands } from './mockfolders.js';
import { makeAddonCommands } from './mockaddons.js';
import { makeLibraryCommands } from './mocklibrary.js';
import { makeDownloadCommands } from './mockdownloads.js';
import { makeGetLauncherCommands, MISSING, noLauncher } from './mockgetlauncher.js';
import { makePromptCommands } from './mockprompts.js';
import { makeUpdateCommands } from './mockupdate.js';
import { makeStorageCommands } from './mockstorage.js';
import { makeStreamCommands } from './mockstream.js';
import { makeNewsCommands } from './mocknews.js';
import { makeGameHelpCommands } from './mockgamehelp.js';

const NOW = Math.floor(Date.now() / 1000);
const H = 3600, D = 86400;

const SOURCE_NAMES = {
  steam: 'Steam', epic: 'Epic', ea: 'EA', riot: 'Riot', gog: 'GOG',
  ubisoft: 'Ubisoft', battlenet: 'Battle.net', xbox: 'Xbox', itch: 'itch.io', amazon: 'Amazon Games', rockstar: 'Rockstar', vkplay: 'VK Play', wargaming: 'Wargaming', lesta: 'Lesta Games', hoyoplay: 'HoYoPlay', humble: 'Humble App', indiegala: 'IndieGala', gamejolt: 'Game Jolt', legacy: 'Legacy Games', prism: 'Minecraft (Prism, MultiMC)', hydra: 'Hydra', heroic: 'Heroic', lutris: 'Lutris', crossover: 'CrossOver', emulators: 'Эмуляторы', thirdparty: 'Сторонние лаунчеры', custom: 'Свои',
};
const ORDER = ['steam', 'epic', 'ea', 'riot', 'gog', 'battlenet', 'ubisoft', 'xbox', 'itch', 'amazon', 'rockstar', 'vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'prism', 'hydra', 'heroic', 'lutris', 'crossover', 'thirdparty', 'emulators', 'custom'];   // same order as Source::ALL in hex-core and LAUNCHER_ORDER in util.js
const LAUNCHER_INSTALLED = { steam: true, epic: true, ea: true, riot: true, gog: true, battlenet: true, ubisoft: false, xbox: true, rockstar: true, amazon: true, itch: true, hydra: true, heroic: false, lutris: false, emulators: true, crossover: false, thirdparty: true, custom: true };

const PALETTES = [
  ['#5b7c99', '#16202b'], ['#8a6f4d', '#251a10'], ['#4f7a6a', '#12251f'], ['#7d7f86', '#1b1d22'],
  ['#9a5b4b', '#2a1511'], ['#5d6f8f', '#141a26'], ['#7a8a5a', '#1c2112'], ['#6b8795', '#13232b'],
];

/** A background carries no lettering, like the stores' own ones: the page writes its texts over it. */
function art(w, h, i, title) {
  const [a, b] = (w === 1920 || w === 1280) && /[#&]brightart(&|$)/.test(location.hash) ? ['#fffbe4', '#fbfde4'] : PALETTES[i % PALETTES.length];   // &brightart: backgrounds as light as snow
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/>` +
    `<stop offset="1" stop-color="${b}"/></linearGradient></defs>` +
    `<rect width="${w}" height="${h}" fill="url(#g)"/>` +
    `<circle cx="${w * 0.72}" cy="${h * 0.3}" r="${Math.min(w, h) * 0.28}" fill="#fff" opacity=".10"/>` +
    (w === 1920 ? '</svg>' : `<text x="${w * 0.08}" y="${h * 0.9}" font-family="Segoe UI, system-ui, sans-serif" font-weight="700" font-size="${Math.round(h / 12)}" fill="#fff" opacity=".85">${title.replace(/&/g, '&amp;')}</text></svg>`);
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
  ['xbox', 'Contoso.TidalOdyssey_8wekyb3d8bbwe', 'Tidal Odyssey', true, 64, 21, 3, false, false, true],
  ['battlenet', 'ow2', 'Overwatch 2', true, 55, 880, 7, false, false, true],
  ['battlenet', 'd4', 'Diablo IV', false, 90, 64, 180, false, false, true],
  ['battlenet', 'wow', 'World of Warcraft: The War Within With A Very Long Title For Layout Tests', true, 100, 1500, 12, false, false, false],
  ['itch', '1001', 'Moss Garden', true, 1, 6, 3, false, false, true],
  ['amazon', 'amzn1.adg.product.demo', 'Stone Keep', true, 12, 4, 40, false, false, true],
  ['rockstar', 'rdr2', 'Red Dead Redemption 2', true, 120, 88, 15, false, false, true],
  ['hydra', 'steam:367520', 'Hollow Knight', true, 9, 41, 9, false, false, true],
  ['hydra', 'steam:1145360', 'Hades', true, 15, 63, 21, false, false, true],
  ['custom', 'c1', 'Minecraft (TLauncher)', true, 1, 320, 4, false, false, false],
  ['thirdparty', 'minecraft', 'Minecraft', true, 0, 480, 2, false, false, false],
];

// design-time &itch: signing in to itch.io is possible, one more of its games is not installed (mockdownloads.js); &itchin signed in
const MOCK_ITCH = typeof location !== 'undefined' && location.hash.includes('&itch');
if (MOCK_ITCH) RAW.push(['itch', '1002', 'Paper Harbor', false, 1, 0, null, false, false, true]);

// design-time #macos: two Windows games in a CrossOver bottle
if (typeof location !== 'undefined' && /[&#]macos(?=&|$)/.test(location.hash)) {
  RAW.push(['crossover', 'crossover:Games/steam/2050650', 'Resident Evil 4', true, 67, 22, 4, false, false, true]);
  RAW.push(['crossover', 'crossover:Games/ProgramData/Microsoft/Windows/Start Menu/Programs/Genshin Impact/Genshin Impact.lnk', 'Genshin Impact', true, 0, 9, 12, false, false, false]);
  LAUNCHER_INSTALLED.crossover = true;
}

for (const s of MISSING) LAUNCHER_INSTALLED[s] = false;

// design-time &morestores: a PC with the launchers of hex-sources::more
if (typeof location !== 'undefined' && location.hash.includes('&morestores')) {
  RAW.push(['vkplay', '0.1177', 'Warface', true, 40, 210, 1.5, false, false, true]);
  RAW.push(['lesta', 'MT.RU.PRODUCTION', 'Мир танков', true, 90, 640, 0.6, false, false, true]);
  RAW.push(['wargaming', 'WOWS.WW.PRODUCTION', 'World of Warships', true, 70, 31, 25, false, false, true]);
  RAW.push(['hoyoplay', 'hkrpg_global', 'Honkai: Star Rail', true, 45, 120, 2.5, false, false, true]);
  RAW.push(['humble', 'forager_trove', 'Forager', true, 1, 9, 50, false, false, true]);
  RAW.push(['indiegala', 'demo_key', 'Paper Garden', true, 1, 0, null, false, false, false]);
  RAW.push(['gamejolt', '11', 'Small Steps', true, 1, 1, 70, false, false, false]);
  RAW.push(['legacy', '0e1b8b2c-1111-2222-3333-444455556666', 'Luxor', true, 1, 3, 90, false, false, true]);
  RAW.push(['prism', 'prism-Fabric_201.20', 'Северный берег', true, 2, 75, 3.5, false, false, false]);
  for (const s of ['vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'prism']) LAUNCHER_INSTALLED[s] = true;
}

// design-time &only=steam.epic: a PC with just these stores (&only=none&few=0: with none at all)
{
  const only = /[&#]only=([a-z.]+)/.exec(typeof location === 'undefined' ? '' : location.hash);
  if (only) {
    const keep = only[1].split('.');
    if (only[1] !== 'none') RAW.splice(0, RAW.length, ...RAW.filter((r) => keep.includes(r[0])));
    for (const s of Object.keys(LAUNCHER_INSTALLED)) LAUNCHER_INSTALLED[s] = keep.includes(s);
  }
}

// Windows-only games carry a ProtonDB tier (how they run through CrossOver)
const WINE = ['platinum', 'gold', 'silver', 'borked'];
function mockPlatforms() {
  return Object.fromEntries(games.filter((g) => g.source === 'steam').map((g, i) => {
    const mac = i % 3 === 0;
    return [g.id, mac ? { windows: true, mac, linux: i % 4 === 0 } : { windows: true, mac, linux: i % 4 === 0, wine: WINE[i % WINE.length] }];
  }));
}

export const games = RAW.map(([source, native, title, installed, gb, hours, ago, favorite, hidden, withArt], i) => ({
  id: `${source}:${native}`,
  source,
  title,
  rating: [5, null, 4, null, null, 3, 5][i] || null,
  installed,
  installDir: installed ? `D:\\Games\\${title.replace(/[^\w ]/g, '')}` : null,
  sizeBytes: installed ? gb * 1024 ** 3 : null,
  playtimeSecs: hours * H,
  playtimeFrom: ['steam', 'epic', 'gog', 'ea', 'itch', 'hydra', 'prism'].includes(source) ? 'store' : 'hex',
  lastPlayed: ago == null ? null : Math.floor(NOW - ago * D),
  cover: withArt ? art(600, 900, i, title) : null,
  hero: withArt ? art(1920, 1080, i, title) : null,
  logo: null,
  icon: null,
  favorite,
  hidden,
  exeHint: installed ? `${native}.exe` : null,
  owned: true,
  status: null,
  collections: [],
  addedAt: i % 7 === 3 ? Math.floor(NOW - (i % 5 + 1) * 3 * D) : null,
}));

const GENRE_NAMES = { 1: ['Action', 'Экшены'], 2: ['Strategy', 'Стратегии'], 3: ['RPG', 'Ролевые игры'], 4: ['Casual', 'Казуальные игры'], 9: ['Racing', 'Гонки'], 18: ['Sports', 'Спортивные игры'], 23: ['Indie', 'Инди'], 25: ['Adventure', 'Приключенческие игры'], 28: ['Simulation', 'Симуляторы'] };
const GENRE_IDS = Object.keys(GENRE_NAMES).map(Number);
const mockGenres = (g, i) => [GENRE_IDS[i % GENRE_IDS.length], GENRE_IDS[(i * 3 + 1) % GENRE_IDS.length]].filter((x, k, a) => a.indexOf(x) === k);
let tpChoice = null;   // launcher picked last for the Minecraft tile
let collections = location.hash.includes('colls') ? ['Кооператив', 'На вечер'] : [];
if (collections.length) { games[0].collections = ['Кооператив']; games[2].collections = ['Кооператив', 'На вечер']; games[1].status = 'playing'; games[3].status = 'done'; games[4].status = 'planned'; }

// design-time &emus: games of console emulators (invented titles); &emuwait: some of them wait for a core
if (/[&#]emus/.test(location.hash)) {
  [['PlayStation 2', 'ps2', 'Lantern Road', 11, 2, true], ['PlayStation 2', 'ps2', 'Glass Harbor', 0, null, true], ['GameCube', 'gc', 'Moss & Marble', 4, 6, true],
    ['Super Nintendo', 'snes', 'The Pixel Courier: Night Shift', 1, 11, false], ['PSP', 'psp', 'Paper Sky', 0, null, true], ['Nintendo Switch', 'switch', 'Tin Orchard', 22, 1, true]].forEach(([system, id, title, hours, ago, withArt], i) => games.push({
    ...games[0], id: `emulators:${id}.${title.toLowerCase().replace(/[^a-z]+/g, '-')}`, source: 'emulators', system, title, rating: null, installDir: null, sizeBytes: null, playtimeSecs: hours * H, playtimeFrom: 'store',
    lastPlayed: ago == null ? null : Math.floor(NOW - ago * D), cover: withArt ? art(600, 850, i + 3, title) : null, hero: null, favorite: false, hidden: false, status: null, collections: [], addedAt: null, exeHint: null }));
  games.filter((g) => g.system).forEach((g, i) => { g.sizeBytes = Math.round([4.3, 3.1, 1.4, 0.003, 0.9, 7.6][i] * 1024 ** 3); });
  // &emuaway: the drive with one of them is not connected
  if (location.hash.includes('emuaway')) Object.assign(games.find((g) => g.id === 'emulators:ps2.lantern-road'), { installed: false, lastPlayed: Math.floor(NOW - 600) });
}

// &drvaway: the drive with two of the games is not connected
if (location.hash.includes('drvaway')) games.filter((g) => g.installed && !g.system && ['steam', 'epic'].includes(g.source)).slice(0, 2).forEach((g) => { g.away = true; });

// design-time #...many (245 games), #...huge (1800) and #...giant (5000)
if (/many|huge|giant/.test(location.hash)) {
  const base = [...games];
  for (let i = 0; games.length < (location.hash.includes('giant') ? 5000 : location.hash.includes('huge') ? 1800 : 245); i++) {
    const b = base[i % base.length];
    games.push({ ...b, id: `${b.id}-x${i}`, title: `${b.title} ${Math.floor(i / base.length) + 2}`, lastPlayed: b.lastPlayed ? b.lastPlayed - (i + 1) * 3600 : null });
  }
}

// Optional gitignored real art; without the file the generated SVG art stays.
try {
  const { art: local } = await import("../ui-dev/mock-local.js");
  let p = 0;
  games.forEach((g, i) => {
    if (!RAW[i][9] || p >= local.length) return;
    const a = local[p++];
    g.cover = a.cover; g.hero = a.hero; g.logo = a.logo;
  });
} catch { /* no local art */ }

// design-time #...real: library dumped by hex-store's dump_library example (gitignored ui-dev/mock-real.json)
let realLaunchers = null;
if (location.hash.includes('real')) {
  try {
    const j = await (await fetch("../ui-dev/mock-real.json")).json();
    const fu = (p) => (p ? 'file:///' + encodeURI(p.replace(/\\/g, '/')) : null);
    games.length = 0;
    for (const g of j.games) games.push({ ...g, cover: fu(g.cover), hero: fu(g.hero), logo: fu(g.logo), icon: null, heroes: (g.heroes || []).map((x) => ({ ...x, path: fu(x.path) })) });
    realLaunchers = j.launchers;
  } catch { /* no dump: keep the fake games */ }
}

const notes = { [games[0].id]: 'Остановился перед боссом. Попробовать лук вместо меча' };   // private notes, never part of a game record
let settings = {
  setupOffer: /[&#]offer(?=&|$)/.test(location.hash) ? 'new' : '',   // design-time &offer: the steps left out of the first start
  view: 'home', segment: 'installed', sort: 'recent', launcher: null,
  coverSize: 200, showHidden: location.hash.includes('&washidden'), startFullscreen: false, rescanOnStart: true, reduceMotion: location.hash.includes('static'),
  aiUpscale: false, setupDone: !location.hash.includes('wizard'), onboarded: !location.hash.includes('wizard'),
  language: (/[&#]lang=([a-z]{2}(?:-[A-Z]{2})?)/.exec(location.hash) || [])[1] || 'auto', downloadArt: true, artByTitle: true, autostart: false, readAloud: false, disabledSources: [], uiScale: +((/scale=(\d+)/.exec(location.hash) || [])[1]) || 100, textSize: (/[&#]text=(\w+)/.exec(location.hash) || [])[1] || 'auto', contrast: (/[&#]hc=(\w+)/.exec(location.hash) || [])[1] || 'auto',
  tray: false, startMinimized: false, bigScreen: false, bigScreenOnPad: false, sameScreen: true, fullScreenOn: /[&#]screenaway/.test(location.hash) ? { id: 'beamer', name: 'EPSON PJ' } : null, screenEdges: +((/[&#]edges=(\d+)/.exec(location.hash) || [])[1]) || 0, vibration: 'soft', uiSounds: false, padConfirm: (/padyes=(\w+)/.exec(location.hash) || [])[1] || 'auto', padDeadZone: 15, padMouse: true, padMouseSpeed: 'standard', padMouseHint: false, lightBar: 'keep', theme: (/theme=(\w+)/.exec(location.hash) || [])[1] || 'dark', accent: (/accent=(\w+)/.exec(location.hash) || [])[1] || 'white', wallpaper: null, homeRows: [], homePins: [], idleScreen: 0, idleShots: /[&#]idleshots/.test(location.hash), idleFavs: /[&#]idlefavs/.test(location.hash), noticeOutside: true, notifyUpdates: false, gogGalaxy: /[&#]goglate/.test(location.hash),
};
// design-time: #...&few=1 (that many games), &newuser (nothing played yet), &onegame (one game played, the rest long ago), &pins[=<n>] (three pinned games, or n)
{
  const few = /few=(\d+)/.exec(location.hash);
  if (few) games.splice(+few[1]);
  if (location.hash.includes('newuser')) games.forEach((g) => { g.lastPlayed = null; g.playtimeSecs = 0; g.addedAt = null; });
  if (location.hash.includes('onegame')) games.forEach((g, i) => { if (i) { g.lastPlayed = g.lastPlayed && g.lastPlayed - 200 * D; g.playtimeSecs = Math.min(g.playtimeSecs, 3 * H); } });
  const ago = /[&#]ago=(\d+)/.exec(location.hash);   // &ago=120: Hex was last used that many days ago
  if (ago) games.forEach((g) => { if (g.lastPlayed) g.lastPlayed -= ago[1] * D; if (g.addedAt) g.addedAt -= ago[1] * D; });
  const pins = /[&#]pins(?:=(\d+))?/.exec(location.hash);
  if (pins) settings.homePins = (pins[1] ? games.filter((g) => g.installed).slice(-pins[1]) : [games[5], games[2], games[9]].filter(Boolean)).map((g) => g.id);
}
let comp = { id: 'realesrgan', version: '0.2.5.0', state: 'absent', progress: 0, error: null, sizeBytes: 47000000 };

let compRun = 0;
let prepState = { phase: 'idle', done: 0, total: 0, label: null, offline: false, error: null };
const listeners = new Map();
/** What is left of a value on its way between Rust and the page: a copy, no undefined, null for nothing. */
const wire = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));
/** Says something the way the backend does. tools/monkey.mjs uses it from outside too. */
export function emit(event, payload) {
  (listeners.get(event) || []).forEach((fn) => fn({ event, payload: wire(payload) }));
}

const edits = makeEdits({ games, find: (id) => find(id), emit, library: () => library(), art });
const libMock = makeLibraryCommands({ games, find: (id) => find(id), library: () => library(), emit, collections: () => collections, setCollections: (v) => { collections = v; } });
let family = null;   // PINs and child profiles (mockfamily.js, made with the system commands)
const shownGames = (list) => edits.shown(list.map((g) => ({ heroes: [], square: null, rating: null, playtimeFrom: 'hex', ...structuredClone(g) })));
const library = () => (family ? family.view(everything()) : everything());
function everything() {
  const off = settings.disabledSources || [];
  const all = games.filter((g) => !off.includes(g.source));
  if (realLaunchers) return { games: shownGames(games), launchers: structuredClone(realLaunchers), collections: [...collections], smart: libMock.smart() };
  const launchers = ORDER.map((s) => {
    const mine = all.filter((g) => !g.hidden).map((g) => copyIn(g, s)).filter(Boolean);
    return {
      source: s, name: SOURCE_NAMES[s], installed: !!LAUNCHER_INSTALLED[s],
      gameCount: mine.length, installedCount: mine.filter((g) => g.installed).length,
    };
  }).filter((l) => !['custom', 'rockstar', 'amazon', 'itch', 'vkplay', 'wargaming', 'lesta', 'hoyoplay', 'humble', 'indiegala', 'gamejolt', 'legacy', 'prism', 'hydra', 'thirdparty', 'heroic', 'lutris', 'crossover', 'emulators'].includes(l.source) || l.gameCount > 0);
  return { games: shownGames(all), launchers, collections: [...collections], smart: libMock.smart() };
}

const find = (id) => games.find((g) => g.id === id) || games.find((g) => g.copies && g.copies.some((c) => c.id === id));
// a store game outside the library (steam:<appid>); the details screen only needs an id and a title
const storeGame = (id) => (/^steam:\d+$/.test(id) ? { id, title: mockStoreTitle(id), source: 'steam', installed: false } : undefined);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// design-time account states: #...&acc=mixed (default) | out | in | busy | err | none
const ACC_MODE = (/acc=(\w+)/.exec(location.hash) || [])[1] || 'mixed';
const ACC_BASE = (source, over = {}) => ({
  source, name: SOURCE_NAMES[source], launcherInstalled: ACC_MODE === 'nolaunch' ? false : LAUNCHER_INSTALLED[source], canSignIn: ['steam', 'epic', 'ea', 'gog', 'itch'].includes(source), beta: source === 'ea',
  state: ['steam', 'epic', 'ea', 'gog', 'itch'].includes(source) ? 'signedOut' : 'unsupported', displayName: null, ownedCount: null, lastSync: null, localName: source === 'steam' ? 'Hexagon' : null, error: null, accountId: null, ...over,
});
const NAMES = { itch: 'hexplayer', steam: 'hexplayer', epic: 'Hex_Player', ea: 'HexPlayer88', gog: 'hexplayer' };
const COUNTS = { itch: 12, steam: 214, epic: 38, ea: 9, gog: 61 };
const IDS = { steam: '76561198000000001', epic: '8a1b2c3d4e5f60718293a4b5c6d7e8f9', ea: null, gog: '48628349107654321' };   // same Steam id as the first account in mocksteam.js
const SIGNED = (s, over = {}) => ACC_BASE(s, { state: 'signedIn', displayName: NAMES[s], ownedCount: COUNTS[s], lastSync: NOW - 600, accountId: IDS[s], ...over });
const ACC_SRC = ['steam', 'epic', 'ea', 'riot', 'gog', 'battlenet', 'ubisoft', ...(MOCK_ITCH ? ['itch'] : [])];
let accounts = ACC_MODE === 'none' ? [] : ACC_SRC.map((s) => {
  if (ACC_MODE === 'in') return ['steam', 'epic', 'ea', 'gog'].includes(s) ? SIGNED(s) : ACC_BASE(s);
  if (ACC_MODE === 'busy') return s === 'steam' ? ACC_BASE(s, { state: 'signingIn' }) : s === 'gog' ? SIGNED(s, { state: 'syncing' }) : s === 'epic' ? SIGNED(s) : ACC_BASE(s);
  if (ACC_MODE === 'err') return s === 'steam' ? ACC_BASE(s, { error: 'sign-in-timeout' }) : s === 'epic' ? ACC_BASE(s, { error: 'window-failed' }) : s === 'ea' ? SIGNED(s, { error: 'ea-site-changed' }) : s === 'gog' ? SIGNED(s, { state: 'expired' }) : ACC_BASE(s);
  if (ACC_MODE === 'mixed') return s === 'steam' ? SIGNED(s, { error: 'sync-partial' }) : s === 'gog' ? SIGNED(s, { state: 'expired' }) : ACC_BASE(s);
  return ACC_BASE(s);
}).map((a) => (a.source === 'itch' && location.hash.includes('&itchin') ? SIGNED('itch') : a));
let signRun = 0;
const setAcc = (source, over) => { accounts = accounts.map((a) => (a.source === source ? { ...a, ...over } : a)); const a = accounts.find((x) => x.source === source); emit('account-changed', { ...a }); return { ...a }; };
const accOf = (source) => { const a = accounts.find((x) => x.source === source); if (!a) throw 'unknown source'; return a; };

const runs = new Map();   // game id -> stop timer
let staged = null;   // game the launch screen is covering

// design-time: #...&nodata = no Steam data, #...&detfail = request error
const LOREM = [
  'Огромный открытый мир, в котором каждое решение влияет на судьбу героя и окружающих. Исследуйте города, пустоши и подземелья, находите союзников и врагов.',
  'Развивайте персонажа так, как нравится именно вам: прокачивайте навыки, собирайте снаряжение и открывайте скрытые возможности.',
  'Сражайтесь в одиночку или вместе с друзьями. Динамичные бои, продуманная боевая система и десятки часов сюжета.',
  '• Более 100 часов контента',
  '• Кооператив на четверых',
];
const mockShot = (i, n, w = 1280, hh = 720) => art(w, hh, i + n, 'Скриншот ' + (n + 1));
function mockDetails(g) {
  if (!g) throw 'unknown game';
  if (location.hash.includes('detfail')) throw 'network error';
  if (location.hash.includes('nodata') || g.source === 'custom') return { appid: null, hasData: false, shortDescription: '', about: [], developers: [], publishers: [], releaseDate: '', genres: [], movies: [], screenshots: [], sizeBytes: null, source: '' };
  const i = Math.max(0, games.indexOf(g));
  return {
    appid: 1, hasData: true,
    shortDescription: 'Короткое описание игры «' + g.title + '»: приключение, в котором важен каждый выбор.',
    about: LOREM,
    developers: ['Mock Studio'], publishers: ['Mock Publishing'], releaseDate: '12 дек. 2020', genres: ['Экшен', 'Ролевая игра', 'Приключение'],
    movies: [0, 1, 2].map((n) => ({ id: n, name: n === 0 ? 'Официальный трейлер' : 'Геймплей ' + n, thumbnail: art(960, 540, i + n, 'Трейлер ' + (n + 1)),
      mp4: n === 0 ? 'https://video.akamai.steamstatic.com/mock.mp4' : null, webm: null, hls: n === 2 ? 'https://video.akamai.steamstatic.com/mock.m3u8' : null, dash: n === 1 ? 'https://video.akamai.steamstatic.com/mock/dash_h264.mpd' : null })),
    screenshots: [0, 1, 2, 3, 4, 5].map((n) => ({ thumb: mockShot(i, n), full: mockShot(i, n, 1920, 1080) })),
    sizeBytes: g.installed ? null : Math.round(((g.title.length * 7) % 60 + 12) * 1024 ** 3),
    // like the backend: Riot from its site, Epic/EA/Ubisoft/GOG matched in Steam by title
    // (#...&srcstore: their own catalogue), the rest from Wikipedia
    source: g.source === 'riot' ? 'riot' : location.hash.includes('srcstore') && (g.source === 'epic' || g.source === 'gog') ? g.source
      : ['steam', 'epic', 'ea', 'ubisoft', 'gog'].includes(g.source) ? 'steam' : 'wikipedia',
  };
}
function mockReviews(g) {
  if (!g) throw 'unknown game';
  if (location.hash.includes('nodata') || g.source === 'custom') return { hasData: false, scoreDesc: '', score: 0, positivePct: null, total: 0, items: [] };
  const txt = ['Отличная игра, играю уже много часов и не могу оторваться. Сюжет, музыка, мир: всё на высоте. Рекомендую всем, кто любит такие приключения.',
    'Хорошая, но есть технические проблемы: вылеты и просадки FPS после последнего обновления. Надеюсь, исправят.',
    'Не зашла. Слишком много однообразных заданий, к середине стало скучно.', 'Лучшее, во что я играл за последние годы.'];
  return { hasData: true, scoreDesc: 'Very Positive', score: 8, positivePct: 91, total: 24817,
    items: txt.map((text, n) => ({ text, up: n !== 1 && n !== 2, hours: [212, 38, 6, 540][n] })) };
}

const extra = makeExtraCommands({ games, find, NOW, emit }), year = makeYearCommands({ games });
const commands = {
  ...makeShopCommands({ games, art, emit, NOW }),
  ...makeSysCommands({ emit, NOW, library: () => everything(), onFamily: (f) => { family = f; }, getSettings: () => ({ ...settings }), setSettings: (p) => { settings = { ...settings, ...p }; } }),
  ...extra,
  ...makePlayCommands({ games, find, NOW, emit, library: () => library(), goodFor: () => commands.library_good_for() }),
  ...year.commands,
  get_stats: async (a) => { const s = await extra.get_stats(a); return { ...s, ...year.told(s.monthly.month) }; },
  ...makeAddonCommands(),
  ...makeFriendsCommands({ emit, games: () => library().games }),
  ...makeDownloadCommands({ find, emit, NOW, library: () => library() }),
  ...makeGetLauncherCommands({ emit, NOW, isHere: (s) => !!LAUNCHER_INSTALLED[s], came: (s) => { LAUNCHER_INSTALLED[s] = true; setAcc(s, { launcherInstalled: true }); emit('library-changed', library()); } }),
  ...makePromptCommands({ find, emit }),
  ...makeUpdateCommands({ emit }),
  ...makeMcpCommands({ emit, NOW }),
  ...makePhoneCommands({ emit, NOW, notes }),
  ...makeCouchCommands({ emit }),
  ...makeTrophyCommands({ games, find, NOW }),
  ...makeMediaCommands({ games, NOW, mockShot, setHero: edits.setHero, child: () => { const l = library().games; return l.length < everything().games.length ? l.map((g) => g.id) : null; } }),
  ...edits.commands,
  ...makeSteamCommands({ games, find, emit, library: () => library(), collections: () => collections, setCollections: (v) => { collections = v; } }),
  ...makeGoodForCommands({ games, find }),
  ...makeOverlayCommands(),
  ...makeIngameCommands(),
  ...makeCopyCommands({ games, find, emit, library }),
  ...makeSavesCommands({ find, NOW, emit }),
  ...makeModsCommands({ find, NOW }),
  ...makeCustomCommands({ games, find, emit, art, library, NOW }),
  ...makeNewsCommands({ find, NOW }),
  ...makeGameHelpCommands({ find }),
  ...makeStorageCommands({ games, find, emit, library, NOW }),
  ...makeStreamCommands({ games, emit }),
  ...makeFolderCommands({ games, emit, library, NOW }),
  get_library: () => library(),
  refresh: async () => {
    await sleep(400); const l = library(); emit('library-changed', l);
    return l;
  },
  // &nostart: the launch screen gives up after 12 s like the real one
  stage_begin: async ({ id }) => { staged = id; if (location.hash.includes('nostart')) setTimeout(() => { if (staged === id) { staged = null; emit('stage', { id, phase: 'back', reason: 'timeout' }); } }, 12000); },
  stage_handoff: async () => {},
  library_heard: async () => {},
  game_end_now: async () => false,
  launch_give_up: async () => {},
  stage_end: async () => { staged = null; },
  play: async ({ id }) => {
    const g = find(id);
    if (!g || !g.installed) throw 'game is not installed';
    // design-time: &playfail = the start fails, &nostart = the game never shows up
    if (location.hash.includes('playfail')) { await sleep(600); throw 'launcher is not installed'; }
    noLauncher(g);
    emit('game-state', { id, state: 'launching' });
    if (location.hash.includes('nostart')) return;
    // design-time: &goglate = GOG Galaxy was asked and starts nothing, the user is asked after 3 s
    if (/[&#]goglate/.test(location.hash) && g.source === 'gog') { setTimeout(() => emit('stage', { id, phase: 'late', reason: '' }), 3000); return; }
    // design-time: &prelaunch = the game's own launcher sits above the launch screen for 4 s first, &prelaunch=agreement (or another kind) a store's question, &askedby=ea: another store's client asks it
    if (location.hash.includes('prelaunch') && staged === id) {
      await sleep(1000); emit('stage', { id, phase: 'launcher', reason: (/prelaunch=(\w+)/.exec(location.hash) || [])[1] || 'game', store: (/askedby=(\w+)/.exec(location.hash) || [])[1] });
      await sleep(4000); emit('stage', { id, phase: 'launcher', reason: 'gone' });
    }
    await sleep(1500);
    emit('game-state', { id, state: 'running' });
    // the game window takes the foreground a moment later (src/stage.rs)
    if (staged === id) setTimeout(() => { if (staged === id) emit('stage', { id, phase: 'game', reason: '' }); }, 900);
    const start = Math.floor(Date.now() / 1000);
    const stop = () => {
      if (!runs.has(id)) return;
      clearTimeout(runs.get(id)); runs.delete(id);
      g.lastPlayed = start; g.playtimeSecs += 60;
      if (staged === id) { staged = null; emit('stage', { id, phase: 'back', reason: 'exit' }); }
      emit('game-state', { id, state: 'stopped' });
      if (g.source === 'steam') emit('trophies-changed', { gameId: id, title: g.title, gained: ['Неудержимый'], count: 1 });
      emit('library-changed', library());
    };
    // design-time: #...&longplay keeps the game running until it is quit
    runs.set(id, location.hash.includes('longplay') ? 0 : setTimeout(stop, 6000));
    runs.stop = { ...(runs.stop || {}), [id]: stop };
  },
  // design-time: &xservices, &xgone = why an Xbox game did not start
  xbox_trouble: async () => (location.hash.includes('xservices') ? 'services' : location.hash.includes('xgone') ? 'gone' : null),
  open_gaming_services: async () => {},
  play_direct: async ({ id }) => { await sleep(1500); emit('game-state', { id, state: 'running' }); },
  // design-time: &stuck = the game dies only on force
  quit_game: async ({ id, force }) => {
    if (!runs.has(id)) return 0;
    if (force || !location.hash.includes('stuck')) setTimeout(() => runs.stop[id](), 600);
    return 1;
  },
  // design-time: &nowindow = the running game has no window to go back to, &noreturn = the system does not switch to it
  game_window: async () => !location.hash.includes('nowindow'),
  game_return: async ({ id }) => { (window.__return = window.__return || []).push(id); return !/nowindow|noreturn/.test(location.hash); },
  game_process_count: async ({ id }) => (runs.has(id) ? 1 : 0),
  // design-time: &outside = the second game was started elsewhere before the page was there
  games_running: async () => (/[&#]outside/.test(location.hash) ? [{ id: library().games.filter((g) => g.installed)[1].id, state: 'running', outside: true }] : []),
  open_external: async () => {},
  get_store_size: async ({ id }) => { const g = find(id); return g && !g.installed && g.source !== 'custom' ? Math.round(((g.title.length * 7) % 60 + 12) * 1024 ** 3) : null; },
  get_game_details: async ({ id }) => { await sleep(500); return mockDetails(find(id) || storeGame(id)); },
  get_game_reviews: async ({ id }) => { await sleep(900); return mockReviews(find(id) || storeGame(id)); },
  install: async ({ id }) => { const g = find(id); if (!g) throw 'unknown game'; return ['ea', 'ubisoft', 'riot', 'battlenet'].includes(g.source) ? 'launcher' : 'installer'; },
  get_accounts: () => accounts.map((a) => ({ ...a })),
  sign_in: async ({ source }) => {
    const a = accOf(source); if (!a.canSignIn) throw 'unsupported';
    const my = ++signRun; setAcc(source, { state: 'signingIn', error: null });
    await sleep(location.hash.includes('slowsign') ? 60000 : 2200);
    if (my !== signRun) return { ...accOf(source) };
    if (location.hash.includes('signfail')) return setAcc(source, { state: 'signedOut', error: 'window-failed' });
    commands.friends_mock_connect({ source, on: true });
    return setAcc(source, { state: 'signedIn', displayName: NAMES[source], ownedCount: COUNTS[source], lastSync: Math.floor(Date.now() / 1000), error: null, accountId: IDS[source] });
  },
  cancel_sign_in: async () => { signRun++; accounts.filter((a) => a.state === 'signingIn').forEach((a) => setAcc(a.source, { state: 'signedOut' })); return null; },
  sign_out: async ({ source }) => { accOf(source); signRun++; commands.friends_mock_connect({ source, on: false }); return setAcc(source, { state: 'signedOut', displayName: null, ownedCount: null, lastSync: null, error: null, accountId: null }); },
  sync_account: async ({ source }) => { const a = accOf(source); setAcc(source, { state: 'syncing' }); await sleep(1200); if (commands.claimed(source)) { a.ownedCount++; emit('library-changed', library()); } return setAcc(source, { state: 'signedIn', ownedCount: a.ownedCount, lastSync: Math.floor(Date.now() / 1000) }); },
  open_store_download: async ({ source }) => { accOf(source); },
  open_launcher: async ({ source }) => { if (!SOURCE_NAMES[source]) throw 'unknown source'; },
  // design-time: #...&tp=one shows a single launcher, #...&tp=none none
  third_party_groups: async () => {
    const one = location.hash.includes('tp=one'), none = location.hash.includes('tp=none');
    const all = [['minecraft-launcher', 'Minecraft Launcher'], ['tlauncher', 'TLauncher'], ['sklauncher', 'SKLauncher', true], ['prism', 'Prism Launcher'], ['modrinth', 'Modrinth App']];
    const roblox = location.hash.includes('&morestores') ? [{ id: 'roblox', name: 'Roblox', launchers: [{ id: 'roblox', name: 'Roblox', needsJava: false }], current: 'roblox', chosen: false }] : [];
    return none ? [] : [{ id: 'minecraft', name: 'Minecraft', launchers: (one ? all.slice(0, 1) : all).map(([id, name, needsJava]) => ({ id, name, needsJava: !!needsJava })), current: tpChoice || all[0][0], chosen: !!tpChoice && !one }, ...roblox];
  },
  emulators_info: async () => (games.some((g) => g.system) ? { names: ['RetroArch', 'PCSX2', 'Dolphin', 'PPSSPP', 'Ryujinx'], waiting: location.hash.includes('emuwait') ? 14 : 0 } : { names: [], waiting: 0 }),
  third_party_open: async ({ group, launcher }) => { if (!['minecraft', 'roblox'].includes(group) || !launcher) throw 'unknown launcher'; },
  third_party_play: async ({ group, launcher }) => { if (group !== 'minecraft') throw 'unknown group'; tpChoice = launcher; return commands.play({ id: 'thirdparty:minecraft' }); },
  open_folder: async ({ id }) => { if (!find(id)?.installDir && !find(id)?.system) throw 'game has no install folder'; },
  set_favorite: async ({ id, favorite }) => { const g = find(id); if (!g) throw 'unknown game'; g.favorite = favorite; emit('library-changed', library()); },
  set_hidden: async ({ id, hidden }) => { const g = find(id); if (!g) throw 'unknown game'; g.hidden = hidden; emit('library-changed', library()); },
  set_rating: async ({ id, rating }) => { const g = find(id); if (!g) throw 'unknown game'; if (rating != null && !(rating >= 1 && rating <= 5)) throw 'rating is 1 to 5'; g.rating = rating || null; emit('library-changed', library()); },
  game_note: async ({ id }) => notes[id] || null,
  set_game_note: async ({ id, note }) => { notes[id] = String(note || '').trim().slice(0, 1000); },
  set_status: async ({ id, status }) => { const g = find(id); if (!g) throw 'unknown game'; if (status && !['playing', 'done', 'planned', 'dropped'].includes(status)) throw 'unknown status'; g.status = status || null; if (['done', 'dropped'].includes(status)) g.playNext = null; emit('library-changed', library()); },
  create_collection: async ({ name }) => {
    const n = String(name).split(/\s+/).filter(Boolean).join(' ');
    if (!n || n.length > 40) throw 'bad collection name';
    const old = collections.find((c) => c.toLowerCase() === n.toLowerCase());
    if (old) return old;
    if (collections.length >= 50) throw 'too many collections';
    collections.push(n); emit('library-changed', library()); return n;
  },
  delete_collection: async ({ name }) => { collections = collections.filter((c) => c !== name); games.forEach((g) => { g.collections = g.collections.filter((c) => c !== name); }); emit('library-changed', library()); },
  set_in_collection: async ({ id, name, on }) => {
    const g = find(id); if (!g) throw 'unknown game'; if (!collections.includes(name)) throw 'unknown collection';
    g.collections = g.collections.filter((c) => c !== name); if (on) g.collections.push(name);
    emit('library-changed', library());
  },
  ...libMock.commands,
  library_genres: async ({ lang }) => Object.fromEntries(games.filter((g, i) => g.source === 'steam' || i % 2 === 0).map((g) => [g.id, mockGenres(g, games.indexOf(g)).map((id) => ({ id, name: GENRE_NAMES[id][lang === 'russian' ? 1 : 0] }))])),
  warm_genres: async () => true,
  library_platforms: async () => mockPlatforms(),
  get_settings: () => ({ ...settings }),
  set_settings: ({ settings: s }) => { const { disabledLaunchers, ...r } = s; settings = { ...settings, ...r, ...(disabledLaunchers ? { disabledSources: disabledLaunchers } : {}) };
    if (r.autostart && location.hash.includes('autoblocked')) { settings.autostart = false; return { ...settings, autostartBlocked: true }; }
    return { ...settings }; },
  get_components: () => [{ ...comp }],
  get_data_notices: () => (/&damaged/.test(location.hash) ? [{ kind: 'restored', file: 'library.json' }, { kind: 'reset', file: 'settings.json' }] : []),   // design-time: #...&damaged
  get_environment: () => ({ version: '0.1.0', systemLanguage: (/sys=([a-z]{2}(?:-[A-Z]{2})?)/.exec(location.hash) || [])[1] || ((navigator.language || 'en').startsWith('ru') ? 'ru' : 'en'),
    clock: (/clock=([\w-]+)/.exec(location.hash) || [])[1] || '', vulkan: !location.hash.includes('novulkan'), dataDir: 'C:\\Users\\you\\.hex-launcher', portable: false, installedGameCount: games.filter((g) => g.installed).length, onBattery: location.hash.includes('battery'), panelMm: +((/panel=(\d+)/.exec(location.hash) || [])[1]) || undefined, textScale: +((/systext=(\d+)/.exec(location.hash) || [])[1]) || 100, highContrast: location.hash.includes('syscontrast'), sandboxOff: location.hash.includes('nosandbox') }),
  detect_launchers: async () => {
    await sleep(location.hash.includes('slowscan') ? 60000 : 900);
    const l = library(); emit('library-changed', l);
    return ORDER.filter((s) => s !== 'custom').map((s) => { const x = l.launchers.find((q) => q.source === s) || { gameCount: 0, installedCount: 0 };
      return { source: s, name: SOURCE_NAMES[s], installed: !!LAUNCHER_INSTALLED[s], gameCount: x.gameCount, installedCount: x.installedCount, enabled: !settings.disabledSources.includes(s), error: null }; });
  },
  detection_report: async () => [
    'Hex Launcher 0.4.8 detection report (build 26100)',
    '== Steam: launcher found (exe C:\\Program Files (x86)\\Steam\\steam.exe); result: 106 games, 41 installed',
    '== Epic: launcher found (exe C:\\Program Files (x86)\\Epic Games\\Launcher\\Portal\\Binaries\\Win64\\EpicGamesLauncher.exe); result: 2 games, 2 installed; entries read 3, dropped 1',
    '  manifests: C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests [exists]',
    '  dropped: Some Pack (DLC / add-on)',
    '  game: Alan Wake 2 [Dodo] D:\\Epic Games\\AlanWake2',
    '== EA: launcher found (exe C:\\Program Files\\Electronic Arts\\EA Desktop\\EA Desktop\\EADesktop.exe); result: 0 games, 0 installed; entries read 1, dropped 1',
    '  install folder: C:\\Program Files\\EA Games [missing]',
    '  dropped: Battlefield 2042 (install folder missing)',
    '== Hydra: launcher found (exe %USERPROFILE%\\AppData\\Local\\Programs\\Hydra\\Hydra.exe); result: 1 games, 1 installed; entries read 2, dropped 1',
    '  dropped: Celeste (no executable set and no finished download)',
  ].join('\n') + '\n',
  start_preparation: async () => {
    // design-time: &prep=slow stays in the art phase, &prep=offline reports no network
    const slow = location.hash.includes('prep=slow'), offline = location.hash.includes('prep=offline');
    const send = (p) => { prepState = { label: null, offline, error: null, ...p }; emit('prepare-progress', { ...prepState }); };
    send({ phase: 'scanning', done: 0, total: 0, label: 'Steam' });
    setTimeout(() => send({ phase: 'scanning', done: 3, total: 7, label: 'Epic Games' }), 600);
    setTimeout(() => {
      const total = 40; let d = 0;
      const tk = () => { d += 2; if (d >= total && !slow) return send({ phase: 'done', done: total, total }); send({ phase: 'art', done: Math.min(d, slow ? 14 : total), total }); if (!slow || d < 14) setTimeout(tk, 250); };
      tk();
    }, 1200);
    return { ...prepState };
  },
  install_component: async () => {
    // design-time: #...&dl=fail (network error after 40%), #...&dl=slow
    const hash = location.hash, fail = hash.includes('dl=fail'), step = hash.includes('dl=slow') ? 0.02 : 0.08;
    const my = ++compRun;
    comp = { ...comp, state: 'downloading', progress: 0, error: null };
    const tick = () => {
      if (my !== compRun || comp.state !== 'downloading') return;
      comp.progress = Math.min(1, comp.progress + step);
      if (fail && comp.progress >= 0.4) { comp = { ...comp, state: 'failed', error: 'request failed: dns error: no such host (os error 11001)' }; }
      else if (comp.progress >= 1) comp.state = 'ready';
      emit('component-progress', { ...comp });
      if (comp.state === 'downloading') setTimeout(tick, 300);
    };
    setTimeout(tick, 300);
    return { ...comp };
  },
  cancel_component: async () => { compRun++; comp = { ...comp, state: 'absent', progress: 0, error: null }; emit('component-progress', { ...comp }); return { ...comp }; },
  remove_component: async () => { compRun++; comp = { ...comp, state: 'absent', progress: 0 }; emit('component-progress', { ...comp }); return { ...comp }; },
  detect_playnite: async () => (location.hash.includes('noplaynite') ? { found: false, dataDir: null, reason: 'no-playnite' } : { found: true, dataDir: 'C:\\Users\\you\\AppData\\Roaming\\Playnite', reason: 'ok' }),
  import_playnite: async () => { await sleep(1400); if (location.hash.includes('pnfail')) throw 'playnite database is locked'; return { imported: 187, matched: 41, unmatched: 146, duplicates: 2, imagesCopied: 180, imagesFailed: 3 }; },
  window_minimize: async () => {},
  window_toggle_maximize: async () => false,
  window_close: async () => {},
  window_is_maximized: async () => false,
  window_set_fullscreen: async ({ fullscreen }) => {
    if (fullscreen) document.documentElement.requestFullscreen?.().catch(() => {});
    else if (document.fullscreenElement) document.exitFullscreen();
  },
};

setSteamPlay((id) => commands.play({ id }));

export async function mockInvoke(cmd, args = {}) {
  const fn = commands[cmd];
  if (!fn) throw `unknown command: ${cmd}`;
  const named = (k) => (new RegExp('[&#]' + k + '=([a-z0-9_.]+)').exec(location.hash) || ['', ''])[1].split('.').some((x) => x && cmd.startsWith(x));
  if (named('fail')) throw 'mock: failed';   // &fail=get_stats.media_: every command that starts so fails
  if (named('hang')) await new Promise(() => {});   // &hang=...: it never answers
  if (family) family.gate(cmd, args);
  return wire(await fn(wire(args)));
}

export async function mockListen(event, handler) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(handler);
  return () => listeners.get(event).delete(handler);
}
