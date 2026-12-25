/* global location, URL, structuredClone */
// The sample data behind the README screenshots (tools/site/shots.mjs serves this file in the place of ui/mock.js; the launcher's own mock is
// mock-core.js then). Everything on the pictures is made up here: which launcher a game belongs to, hours, sizes, trophies, friends, prices, downloads.
//   library, friends' games, trophies, statistics, gallery: the open-source games of the site's demo, with their own pictures (site/games/<key>/art)
//   store and downloads: eight games that do not exist, drawn in shots-art.js
import { mockInvoke as core, mockListen as listen, emit, games } from './mock-core.js';
import { playLog } from './mockextras.js';
import { art, NAMES } from './shots-art.js';

export { emit, games };
/** The downloads of the launcher's mock move on every two seconds; the ones of the picture stand still. */
export const mockListen = (event, fn) => (event === 'downloads-changed' ? Promise.resolve(() => {}) : listen(event, fn));
const NOW = Math.floor(Date.now() / 1000), H = 3600, DAY = 86400, GB = 1024 ** 3;
const on = (route) => location.hash.startsWith('#' + route);

// ---- the library: [key, title, launcher, MB, hours, played so many days ago, installed, favourite]
const GAMES = [
  ['hexgl', 'HexGL', 'steam', 12, 14, 0.1, true, true], ['spacehuggers', 'Space Huggers', 'steam', 1, 23, 0.9, true, true], ['hextris', 'Hextris', 'steam', 1, 9, 1.8, true, true],
  ['underrun', 'Underrun', 'steam', 1, 6, 2.9, true, false], ['mah', 'Mah', 'gog', 7, 31, 3.2, true, true], ['2048', '2048', 'epic', 1, 18, 5, true, false],
  ['freedoom', 'Freedoom', 'steam', 14, 12, 6, true, false], ['radiusraid', 'Radius Raid', 'steam', 1, 5, 8, true, false], ['adarkroom', 'A Dark Room', 'steam', 10, 7, 11, true, false],
  ['onoff', 'ONOFF', 'itch', 1, 3, 16, true, false], ['tobutobugirl', 'Tobu Tobu Girl', 'emulators', 0.25, 4, 24, true, false], ['ucity', 'µCity', 'emulators', 0.5, 9, 31, true, false],
  ['libbet', 'Libbet and the Magic Floor', 'emulators', 0.03, 0, null, true, false],
];
const SYSTEM = { tobutobugirl: 'Game Boy', libbet: 'Game Boy', ucity: 'Game Boy Color' };
const pic = (key, f) => new URL(`../games/${key}/art/${f}`, import.meta.url).href;
const blank = { ...games[0], rating: null, icon: null, exeHint: null, owned: true, hidden: false, status: null, collections: [], addedAt: null, installDir: null, playNext: null };
const LIB = GAMES.map(([key, title, source, mb, hours, ago, installed, favorite]) => {
  const x = SYSTEM[key] ? 'png' : 'jpg', hero = pic(key, 'hero.' + x);
  return { ...blank, id: `${source}:${key}`, source, title, installed, favorite, ...(SYSTEM[key] ? { system: SYSTEM[key] } : {}), sizeBytes: Math.round(mb * 1024 ** 2), playtimeSecs: hours * H, playtimeFrom: 'store',
    lastPlayed: ago == null ? null : Math.floor(NOW - ago * DAY), cover: pic(key, 'cover.' + x), square: SYSTEM[key] ? null : pic(key, 'square.jpg'), hero, logo: SYSTEM[key] ? null : pic(key, 'logo.png'), heroes: [{ path: hero, width: 1920, height: 1080, kind: 'hero' }] };
});
games.splice(0, games.length, ...LIB);
const byKey = (key) => LIB.find((g) => g.id.endsWith(':' + key));

// ---- the play log: some eleven weeks, the games above in the order of their hours
{
  const log = playLog(); log.length = 0;
  let seed = 5; const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
  const pool = LIB.filter((g) => g.playtimeSecs && !g.system), left = new Map(pool.map((g) => [g, g.playtimeSecs]));
  const evening = new Date(); evening.setHours(18, 10, 0, 0);
  for (let d = 0; d < 80; d++) {
    if (d > 1 && rnd() < 0.24) continue;
    const day = new Date(evening); day.setDate(day.getDate() - d);
    const g = d ? pool[Math.floor(rnd() * rnd() * pool.length)] : byKey('hexgl'), secs = Math.round((28 + rnd() * 95 + (day.getDay() % 6 ? 0 : 45)) * 60);
    if (left.get(g) < secs) continue;
    left.set(g, left.get(g) - secs);
    log.push({ id: g.id, title: g.title, start: Math.floor(day.getTime() / 1000) - (d ? Math.round(rnd() * 2 * H) : secs), secs });
  }
}

// ---- trophies: [game, earned, of] (Space Huggers as many as its own page has from the mock) and the last five: [game, name, share of players, days ago, picture, hue]
const SETS = [['spacehuggers', 45, 45], ['hextris', 18, 20], ['hexgl', 21, 26], ['freedoom', 28, 40], ['underrun', 9, 15], ['adarkroom', 14, 28], ['radiusraid', 5, 16]];
const SHAPE = { flag: '<path d="M22 14v38M22 16h24l-7 8 7 8H22" stroke-width="5" stroke-linejoin="round"/>', bolt: '<path d="M36 10 18 36h12l-3 18 19-27H34z" fill="#fff" stroke="none"/>', hex: '<path d="M32 12 50 22v20L32 52 14 42V22zM32 23l8.500 5v9L32 42l-8.500-5v-9z" stroke-width="5" stroke-linejoin="round"/>',
  flame: '<path d="M33 9c4 10 15 14 15 28a16 16 0 0 1-32 0c0-7 4-11 7-15 1 4 3 6 5 6 0-8 1-13 5-19z" fill="#fff" stroke="none"/>', clock: '<circle cx="32" cy="32" r="19" stroke-width="5"/><path d="M32 21v12l8 5" stroke-width="5" stroke-linecap="round"/>' };
const badge = (shape, hue) => 'data:image/svg+xml;utf8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 80% 58%)"/><stop offset="1" stop-color="hsl(${hue + 30} 70% 26%)"/></linearGradient></defs><rect width="64" height="64" fill="url(#g)"/><g fill="none" stroke="#fff">${SHAPE[shape]}</g></svg>`);
const EARNED = [['hexgl', 'Under a minute and a half', 4.2, 0.1, 'clock', 195], ['spacehuggers', 'Hugged them all', 1.8, 1, 'flag', 265], ['hextris', 'Ten in a row', 11.6, 2, 'hex', 350], ['underrun', 'Lights back on', 23.4, 3, 'bolt', 18], ['adarkroom', 'The fire is roaring', 61.3, 11, 'flame', 32]];
const tier = (p) => (p < 5 ? 'ultraRare' : p < 15 ? 'veryRare' : p < 50 ? 'rare' : 'common');
const sum = (n) => SETS.reduce((a, s) => a + s[n], 0);
const TROPHIES = { available: true, publicGone: false, scanning: false, scanDone: 0, scanTotal: 0, totals: { ultraRare: 11, veryRare: 24, rare: 41, common: sum(1) - 76 }, earned: sum(1), platinums: 1,
  recent: EARNED.map(([k, name, rarity, ago, shape, hue]) => ({ gameId: byKey(k).id, game: byKey(k).title, name, icon: badge(shape, hue), tier: tier(rarity), rarity, graded: false, at: Math.floor(NOW - ago * DAY) })),
  games: SETS.map(([k, unlocked, total]) => ({ gameId: byKey(k).id, title: byKey(k).title, unlocked, total, percent: Math.floor(unlocked * 100 / total), platinum: unlocked === total })) };

// ---- the store: [key, what the price is called, a target price]; PRICES: dollars now and before
const usd = (n) => ({ minor: Math.round(n * 100), currency: 'USD' });
const PRICES = { lantern: [14.99, 24.99], tidal: [29.99, 59.99], neon: [9.99, 19.99], hollow: [17.99, null], station: [23.99, 39.99], harbor: [7.49, 14.99], orchard: [19.99, null], frontier: [34.99, 49.99] };
const price = (now, was) => ({ money: usd(now), rub: Math.round(now * 100), approx: false, fetchedAt: NOW - 720, stale: false, initial: was ? usd(was) : null, discountPercent: was ? Math.round((1 - now / was) * 100) : 0 });
const item = (key) => ({ key: 'steam:' + key, title: NAMES[key], image: art(key), hero: art(key, true), steamAppId: null, price: price(...PRICES[key]), free: false, ownership: { owned: false, gameId: null, installed: false }, inWishlist: true, comingSoon: false, releaseAt: null });
const wish = (key, n, verdict, target) => ({ ...item(key), addedAt: NOW - (n + 2) * DAY, priceNow: price(...PRICES[key]), low: verdict === 'atLow' ? usd(PRICES[key][0]) : null, verdict, dropped: false, droppedFrom: null, freeNow: null, inflated: false,
  target: target ? usd(target) : null, targetHit: !!target && PRICES[key][0] <= target });
const WISHES = [['tidal', 'goodPrice'], ['lantern', 'normal', 15], ['neon', 'goodPrice'], ['frontier', 'goodPrice'], ['station', 'goodPrice'], ['harbor', 'normal', 8], ['hollow', 'normal'], ['orchard', 'normal']];
const STORE = {
  shop_home: () => ({ region: 'US', ratesDate: '', badge: false, wishlist: WISHES.map(([k, v, t], i) => wish(k, i, v, t)), free: [], deals: [], steamSignedIn: true, updatedAt: NOW - 720, offline: false, failed: [] }),
  shop_page: () => {
    const key = 'tidal', [now, was] = PRICES[key], offer = (provider, p) => ({ provider, type: 'official', title: NAMES[key], url: 'https://example.com/', price: p, buyable: true, regions: [] });
    const epic = offer('epic', price(26.99, 59.99)), steam = offer('steam', { ...price(now, was), endsAt: NOW + 5 * DAY });
    return { ...item(key), description: '', ignored: false, best: epic, steam, low: usd(24.99), lowAt: NOW - 60 * DAY, inflated: false, verdict: 'goodPrice', plati: null, ratesDate: '', pending: [],
      official: [{ store: 'epic', offer: epic, note: null }, { store: 'gog', offer: offer('gog', price(32.99, 59.99)), note: null }], settings: { region: 'US', currency: 'USD', sources: {}, active: { steam: true, gog: true, epic: true, plati: false } },
      info: { genres: ['Adventure', 'Simulation'], tags: ['Sailing', 'Exploration'], score: 94, scoreLabel: 'Very Positive', scoreCount: 8412, releaseAt: NOW - 400 * DAY, releaseText: null, comingSoon: false, ru: { interface: true, voice: true, subtitles: true }, languages: ['English'], languageCount: 14, deck: 3, controller: 'full', developers: [], publishers: [] },
      history: [], historyCurrency: 'USD', historySeenAt: NOW - 720, target: null };
  },
};

// ---- friends: nobody real. [platforms, name, state, the game | null, hours ago]
const PEOPLE = [
  ['steam', 'neon_fox', 'online', 'HexGL'], ['steam', 'Moth', 'online', 'Space Huggers'], ['epic ea', 'Pixel Pete', 'online', 'Hextris'], ['steam xbox', 'Captain Byte', 'online', 'Mah'], ['xbox', 'Turbo Snail', 'online', 'Underrun'],
  ['steam epic', 'cloudberry', 'online', null], ['ea', 'Vik_Storm', 'away', null], ['steam', 'Tin Robot', 'offline', null, 3],
];
const face = (i, name) => {
  const hue = [262, 150, 340, 205, 28, 48, 188, 220][i], c = (dh, s, l) => `hsl(${hue + dh} ${s}% ${l}%)`;
  const ears = ['M46 70L58 26L88 56ZM138 70L126 26L96 56Z', 'M62 58L44 24M122 58L140 24', '', 'M92 50V22', ''][i % 5];
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 184 184"><title>${name}</title><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${c(0, 70, 58)}"/><stop offset="1" stop-color="${c(35, 60, 26)}"/></linearGradient></defs><rect width="184" height="184" fill="url(#g)"/>`
    + `<path d="${ears}" fill="${c(10, 60, 90)}" stroke="${c(10, 60, 90)}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/><rect x="42" y="52" width="100" height="88" rx="${i % 3 === 1 ? 18 : 44}" fill="${c(10, 60, 90)}"/><circle cx="74" cy="92" r="${8 + (i % 3)}" fill="${c(20, 60, 18)}"/><circle cx="110" cy="92" r="${8 + (i % 3)}" fill="${c(20, 60, 18)}"/><path d="M78 114q14 ${i % 2 ? 4 : 14} 28 0" fill="none" stroke="${c(20, 60, 18)}" stroke-width="6" stroke-linecap="round"/></svg>`);
};
const FRIENDS = PEOPLE.map(([on_, name, state, game, ago], i) => ({ key: `${on_.split(' ')[0]}:${i}`, name, avatar: face(i, name), state, game: game ? { title: game, appid: null } : null, gamePlatform: game ? on_.split(' ')[0] : null, lastSeen: ago ? NOW - ago * H : null,
  accounts: on_.split(' ').map((platform) => ({ platform, id: String(i), name, canChat: platform === 'steam', canProfile: true, canClient: false })), join: null }));
const count = { enabled: true, inGame: FRIENDS.filter((p) => p.game).length, online: FRIENDS.filter((p) => p.state !== 'offline').length };

// ---- downloads: the invented games
if (on('downloads')) for (const [k, source] of [['tidal', 'steam'], ['frontier', 'epic'], ['neon', 'gog'], ['station', 'steam'], ['lantern', 'itch'], ['harbor', 'steam'], ['orchard', 'epic']]) games.push({ ...blank, id: `${source}:${k}`, source, title: NAMES[k], installed: false, favorite: false, sizeBytes: null, playtimeSecs: 0, lastPlayed: null, cover: null, logo: null, square: art(k, true), hero: art(k, true), heroes: [] });
const act = (action, route = 'quiet') => ({ action, route });
const dl = (id, title, over) => ({ id, source: id.split(':')[0], title, kind: 'install', state: 'queued', wait: null, issue: null, bytesDone: null, bytesTotal: null, estimated: false, speedBps: null, etaSecs: null, folder: 'D:\\Games', drive: 'D:', external: true, actions: [act('cancel')], startedAt: NOW - 600, finishedAt: null, ...over });
const size = (n) => Math.round(n * GB);
const DOWNLOADS = {
  active: [
    dl('steam:tidal', NAMES.tidal, { state: 'downloading', bytesDone: size(27.4), bytesTotal: size(41), speedBps: 48 * 1024 ** 2, etaSecs: 290, actions: [act('pause'), act('cancel')] }),
    dl('epic:frontier', NAMES.frontier, { kind: 'update', state: 'paused', bytesDone: size(2.1), bytesTotal: size(6), actions: [act('resume'), act('cancel')] }),
    dl('gog:neon', NAMES.neon, { wait: 'storeQueue', bytesTotal: size(18) }), dl('steam:station', NAMES.station, { wait: 'gameRunning', bytesTotal: size(24) }),
  ],
  recent: [dl('itch:lantern', NAMES.lantern, { state: 'done', bytesTotal: size(3.2), actions: [], finishedAt: NOW - 2 * H }), dl('steam:harbor', NAMES.harbor, { kind: 'update', state: 'done', bytesTotal: size(0.6), actions: [], finishedAt: NOW - 5 * H })],
  speedBps: 48 * 1024 ** 2,
};

// ---- the first start: a PC with many launchers
const LAUNCHERS = { steam: ['Steam', 214], epic: ['Epic', 87], ea: ['EA', 19], riot: ['Riot', 3], gog: ['GOG', 61], battlenet: ['Battle.net', 5], ubisoft: ['Ubisoft', 14], xbox: ['Xbox', 22], itch: ['itch.io', 38], amazon: ['Amazon Games', 46], rockstar: ['Rockstar', 2], vkplay: ['VK Play', 4], wargaming: ['Wargaming', 2],
  lesta: ['Lesta Games', 1], hoyoplay: ['HoYoPlay', 3], humble: ['Humble App', 27], indiegala: ['IndieGala', 16], gamejolt: ['Game Jolt', 9], legacy: ['Legacy Games', 12], prism: ['Minecraft (Prism, MultiMC)', 6], thirdparty: ['', 2], emulators: ['', 73] };
const launchers = () => Object.entries(LAUNCHERS).map(([source, [name, n]]) => ({ source, name, installed: true, gameCount: n, installedCount: Math.ceil(n / 5), enabled: true, error: null }));

const reasons = [['hexgl', { kind: 'usual', minutes: 45 }], ['hextris', { kind: 'likeGame', genre: 'Puzzle', title: 'Mah' }], ['spacehuggers', { kind: 'lastPlayed', at: byKey('spacehuggers').lastPlayed }]];
const OWN = {
  ...STORE,
  detect_launchers: launchers,
  get_library: async () => { const l = await core('get_library'); return on('wizard') ? { ...l, launchers: launchers() } : l; },
  get_settings: async () => ({ ...(await core('get_settings')) }),
  get_environment: async () => ({ ...(await core('get_environment')), version: '' }),
  steam_accounts: () => ({ available: false, running: false, active: null, accounts: [] }),
  steam_game_owner: () => null,
  shop_get_settings: async () => ({ ...(await core('shop_get_settings')), region: 'US', currency: 'USD', active: { steam: true, gog: true, epic: true, plati: false } }),
  trophies_overview: () => TROPHIES,
  suggest_games: () => ({ picks: reasons.map(([k, reason]) => ({ id: byKey(k).id, installed: true, reason })), minutes: null, mode: 'any', refused: 0, library: LIB.length, together: true, learned: false }),
  friends_get: () => ({ ...count, social: false, muted: [], people: FRIENDS, platforms: ['steam', 'xbox', 'epic', 'ea'].map((platform) => ({ platform, state: 'ok', note: platform === 'epic' ? 'noPresence' : null, count: 2 })), updatedAt: NOW - 60 }),
  friends_count: () => count,
  downloads_view: () => DOWNLOADS,
  media_list: async () => {
    const own = LIB.filter((g) => !g.system), pick = [['hexgl', 1], ['spacehuggers', 1], ['freedoom', 2], ['mah', 1], ['hexgl', 2], ['2048', 1], ['spacehuggers', 2], ['freedoom', 1], ['spacehuggers', 3], ['hextris', 1], ['freedoom', 3], ['hexgl', 3], ['underrun', 1], ['radiusraid', 1], ['mah', 2], ['adarkroom', 1]];
    return { dirs: own.map((g) => pic(g.id.split(':')[1], '').replace(/\/$/, '')), sep: '/', games: own.map((g) => g.id), items: pick.map(([k, n], i) => { const at = own.indexOf(byKey(k)); return [at, `shot${n}.jpg`, NOW - Math.round((i < 12 ? 0.05 + i * 1.7 : 14 + i * 1.7) * DAY), 9e5, at]; }), favourites: [], scanning: false, truncated: false, canCopy: true, canTrash: true, hdr: [] };
  },
};
export async function mockInvoke(cmd, args = {}) { return OWN[cmd] ? structuredClone(await OWN[cmd](args)) : core(cmd, args); }
