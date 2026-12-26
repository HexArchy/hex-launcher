// Demo backend of the public site, staged as app/mock.js by tools/build-site.ps1 (the launcher's own mock is staged
// next to it as mock-core.js). The library holds real open-source browser games (demo/games.js): Play shows the launch
// screen while the game loads, then the game runs inside the page (demo/host.js). Next to them stand well-known commercial
// games (demo/titles.js) that are only shown. Every command of api.js is either answered here (`own`), deliberately left to
// the launcher's mock (`CORE`) or deliberately missing because the way to it is hidden (`HIDDEN`): tools/site/check-demo.mjs
// fails when a command is in none of them.
import { mockInvoke as coreInvoke } from './mock-core.js';
import { GAMES, HOUR, DAY } from './demo/games.js';
import { TITLES as ALL_TITLES } from './demo/titles.js';
import { createHost } from './demo/host.js';
import { makeDemoShop } from './demo/shop.js';
import { makeEdits } from './demo/edits.js';
import { makeDisks } from './demo/disks.js';
import { makePc, visibleRows } from './demo/pc.js';
import { makeYear } from './demo/year.js';
import { makeFamily } from './demo/family.js';
import { makeExtras } from './demo/extras.js';
import { makePhone } from './demo/phone.js';
import { RETRO } from './demo/retro.js';
import { demoTexts } from './demo/texts.js';
import { onlyShown, say } from './demo/say.js';
import { toast } from './js/parts/toast.js';
import { filterRows } from './js/parts/rows.js';
import { i18nTables } from './js/i18n.js';
import { sourceName, LAUNCHER_ORDER } from './js/util.js';
import { makeExtraCommands, playLog } from './mockextras.js';
import { makePlayCommands } from './mockplay.js';
import { makeCopyCommands } from './mockcopies.js';
import { makeLibraryCommands } from './mocklibrary.js';

const VERSION = '__HEX_VERSION__';   // stamped by tools/build-site.ps1 from Cargo.toml
const NOW = Math.floor(Date.now() / 1000);
const GB = 1024 ** 3;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const abs = (p) => new URL(p, import.meta.url).href;
const read = (k) => { try { const v = JSON.parse(localStorage.getItem(k) || '{}'); return v && typeof v === 'object' ? v : {}; } catch { return {}; } };
const write = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private mode */ } };
const KEY = 'hexdemo.library.v2';
const SKEY = 'hexdemo.settings.v1';

// the language before the interface has set it: names of the example collections, labels of the made-up disks
const ru = () => {
  const forced = (/[&#]lang=([a-z]{2}(?:-[A-Z]{2})?)/.exec(location.hash) || [])[1] || read(SKEY).language;
  return (forced && forced !== 'auto' ? forced : (navigator.languages && navigator.languages[0]) || navigator.language || 'en').startsWith('ru');
};
const isRu = (lang) => lang === 'russian' || lang === 'ru';

const listeners = new Map();
function emit(event, payload) { (listeners.get(event) || []).forEach((fn) => fn({ event, payload })); }

// ---- the library. &ownart: only the open-source games, for pictures kept in the repository (tools/site/media.mjs)
const TITLES = /[#&]ownart/.test(location.hash) ? [] : ALL_TITLES;
const saved = read(KEY);
const PLAYABLE = ru() ? 'Играть прямо здесь' : 'Play right here', COOP = ru() ? 'Вдвоём на диване' : 'Two on the sofa';
const SEEDS = { '@play': PLAYABLE, '@coop': COOP };   // stored under a neutral name: the language can change between visits
const seedKey = (n) => Object.keys(SEEDS).find((k) => SEEDS[k] === n) || n;
const seedName = (n) => SEEDS[n] || n;
let collections = Array.isArray(saved.collections) ? saved.collections.map(seedName) : [PLAYABLE, COOP];

const pub = (g) => { const { meta, facts, wantBytes, disk, appid, ...rest } = g; return structuredClone(rest); };   // eslint-disable-line no-unused-vars
{ const tables = i18nTables(); for (const id of ['en', 'ru']) demoTexts(tables[id], id); }
let seedSmart = null, family = null;
let ready = false;   // the examples below are put together without keeping or announcing anything
let off = [];   // stores switched off in Settings
const games = [];
const find = (id) => games.find((g) => g.id === id) || games.find((g) => g.copies && g.copies.some((c) => c.id === id));
const persist = () => ready && write(KEY, {
  games: Object.fromEntries(games.map((g) => [g.id, { f: g.favorite, h: g.hidden, s: g.status, r: g.rating, c: g.collections.map(seedKey), i: g.installed, d: g.disk, n: g.playNext ?? null }])),
  collections: collections.map(seedKey), smart: lib.smart().filter((s) => s.id !== seedSmart).map(({ name, rules }) => ({ name, rules })), log: visits.slice(-200), ...edits.state(),
});
const visits = Array.isArray(saved.log) ? saved.log.filter((r) => r && typeof r.id === 'string' && r.start > 0 && r.secs > 0) : [];   // what this visitor really played here
const changed = () => { persist(); emit('library-changed', library()); };
// events of the launcher's own mock parts: a changed library is also kept for the next visit
const emitKept = (event, payload) => { if (event === 'library-changed') persist(); emit(event, payload); };

const copies = makeCopyCommands({ games, find, emit: emitKept, library: () => library() });   // made while the library is empty: it adds no examples of its own
const past = (id) => (saved.games && saved.games[id]) || {};
const base = (id, m, i) => {
  const s = past(id);
  return {
    id, title: m.title, icon: null, exeHint: null, owned: true, favorite: s.f ?? !!m.fav, hidden: s.h ?? false, status: s.s !== undefined ? s.s : m.status || null, rating: s.r || null,
    playNext: s.n !== undefined ? s.n : m.next || null, collections: Array.isArray(s.c) ? s.c.map(seedName).filter((c) => collections.includes(c)) : [], addedAt: Math.floor(NOW - (40 + i * 9) * DAY),
  };
};
GAMES.forEach((m, i) => {
  const art = (f) => abs(`../games/${m.key}/art/${f}`), id = 'custom:' + m.key;
  games.push({
    ...base(id, { ...m, fav: m.favorite }, i), source: 'custom', installed: true, installDir: ru() ? 'В браузере' : 'In your browser', sizeBytes: m.sizeMB * 1024 * 1024, playtimeSecs: 0, playtimeFrom: 'hex', lastPlayed: null,
    cover: art('cover.jpg'), hero: art('hero.jpg'), square: art('square.jpg'), logo: art('logo.png'), heroes: [{ path: art('hero.jpg'), width: 1920, height: 1080, kind: 'hero' }], meta: m,
  });
  if (!past(id).c) games[games.length - 1].collections.push(PLAYABLE);
});
TITLES.forEach((m, i) => {
  const s = past(m.id), installed = s.i ?? m.installed, last = m.last == null ? null : Math.floor(NOW - m.last * DAY);
  const g = {
    ...base(m.id, m, i + 4), source: m.source, installed, disk: s.d ?? m.disk, sizeBytes: installed ? Math.round(m.gb * GB) : null, wantBytes: Math.round(m.gb * GB), installDir: null, playtimeSecs: m.hours * HOUR,
    playtimeFrom: ['steam', 'epic', 'gog', 'ea', 'heroic', 'itch'].includes(m.source) ? 'store' : 'hex', lastPlayed: last,
    cover: m.cover, hero: m.hero, logo: m.logo, heroes: [{ path: m.hero, width: 1920, height: 620, kind: 'hero' }], appid: m.app, facts: m,
  };
  if (m.coop && !s.c) g.collections.push(COOP);
  games.push(g);
});
// three games an emulator would start
RETRO.forEach((m, i) => {
  const art = (f) => abs(`../games/${m.key}/art/${f}`), bytes = m.kb * 1024;
  games.push({
    ...base(m.id, m, i + 12), source: 'emulators', system: m.system, installed: true, sizeBytes: bytes, wantBytes: bytes, installDir: null, playtimeSecs: m.hours * HOUR, playtimeFrom: 'store', lastPlayed: null,
    cover: art('cover.png'), hero: art('hero.png'), logo: null, heroes: [{ path: art('hero.png'), width: 1920, height: 1080, kind: 'hero' }], facts: m,
  });
});
const edits = makeEdits({ find, changed: () => changed(), kept: saved });
const lib = makeLibraryCommands({ games, find, library: () => library(), emit: emitKept, collections: () => collections, setCollections: (v) => { collections = v; } });
const disks = makeDisks({ games, find, emit, changed: () => changed(), NOW, ru });
for (const g of games) if (g.facts && g.installed && !g.system) g.installDir = disks.pathOf(g.disk, g);
// the second copies join their tiles; the store of the first one starts it
for (const m of TITLES) {
  const g = m.copy && find(m.id);
  if (!g || m.copy.id === m.id) continue;
  const other = { ...g, id: m.copy.id, source: m.copy.source, installed: m.copy.installed, sizeBytes: null, installDir: null, playtimeSecs: m.copy.hours * HOUR, playtimeFrom: 'store', collections: [] };
  games.push(other);
  copies.join_games({ id: g.id, other: other.id });
}
// one example of a smart collection, in the visitor's language; the visitor's own come back too
lib.commands.save_smart_collection({ name: ru() ? 'Ещё не начатые' : 'Not started yet', rules: { played: { never: true } } }).then(async (s) => {
  seedSmart = s.id;
  for (const x of Array.isArray(saved.smart) ? saved.smart : []) { await sleep(3); await lib.commands.save_smart_collection({ name: x.name, rules: x.rules }).catch(() => {}); }   // ids are the time in ms
  ready = true;
});

family = makeFamily({ emit: emitKept, NOW, ru, games, library: () => everything() });
function library() { return family ? family.view(everything()) : everything(); }
function everything() {
  const all = games.filter((g) => !off.includes(g.source));
  const launchers = [...new Set([...LAUNCHER_ORDER, 'heroic', 'custom', 'emulators'])].map((source) => {
    const list = games.filter((g) => g.source === source && !g.hidden);
    return { source, name: sourceName(source), installed: true, gameCount: off.includes(source) ? 0 : list.length, installedCount: list.filter((g) => g.installed).length };
  }).filter((l) => games.some((g) => g.source === l.source));
  return { games: all.map((g) => edits.shown(pub(g))), launchers, collections: [...collections], smart: lib.smart() };
}

// ---- the play log: statistics, the history page and "sessions" on a game page all read the same list
const extras = makeExtraCommands({ games, find, NOW, emit });
const log = playLog();
{
  log.length = 0;
  let seed = 11;
  const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
  const busy = new Set();
  for (let d = 4; d < 400; d++) if (rnd() < 0.3) busy.add(d);   // days without a game
  const midnight = new Date(); midnight.setHours(0, 0, 0, 0);
  const evening = (d) => Math.floor(midnight.getTime() / 1000) - d * DAY + Math.round((18.5 + rnd() * 3) * HOUR);
  const put = (g, d, secs) => {
    while (busy.has(d)) d++;
    busy.add(d);
    const start = d < 1 ? NOW - secs - 1200 : evening(d);
    log.push({ id: g.id, title: g.title, start, secs });
  };
  for (const g of [...games].sort((a, b) => (a.meta ? a.meta.lastDays : a.facts.last ?? 999) - (b.meta ? b.meta.lastDays : b.facts.last ?? 999))) {
    const hours = g.meta ? g.meta.hours : g.facts.hours, last = g.meta ? g.meta.lastDays : g.facts.last;
    if (last == null || !hours) continue;
    // a game of the demo has all its time in the log; a store counted the rest of a store game's time before Hex was there
    const n = g.meta ? Math.max(1, Math.round(hours / 0.9)) : Math.min(9, Math.max(2, Math.round(hours / 12)));
    for (let k = 0; k < n; k++) put(g, Math.floor(last) + k * (2 + Math.floor(rnd() * 5)), Math.round((g.meta ? hours / n : 0.8 + rnd() * 1.6) * HOUR * (0.8 + rnd() * 0.4)));
  }
  // a game that waited a long time: "Welcome back" in the year
  const old = games.find((g) => g.facts && g.facts.hours > 60 && g.facts.last > 10 && g.facts.last < 40);
  if (old) for (const d of [212, 216, 221]) put(old, d, Math.round(1.7 * HOUR));
  for (const r of visits) { const g = find(r.id); if (g) log.push({ id: r.id, title: g.title, start: r.start, secs: r.secs }); }
  for (const g of games) {
    const mine = log.filter((r) => r.id === g.id);
    if (!mine.length) continue;
    g.lastPlayed = Math.max(...mine.map((r) => r.start + r.secs));
    if (g.meta) g.playtimeSecs = mine.reduce((a, r) => a + r.secs, 0);
  }
  const kid = family.child();   // a child sees its own numbers
  if (kid) log.splice(0, log.length, ...log.filter((r) => kid.includes(r.id)));
}

// ---- the game page: real facts about each game, both languages
const GENRES = { 1: ['Action', 'Экшены'], 2: ['Strategy', 'Стратегии'], 3: ['RPG', 'Ролевые игры'], 4: ['Casual', 'Казуальные игры'], 9: ['Racing', 'Гонки'], 18: ['Sports', 'Спортивные игры'], 23: ['Indie', 'Инди'], 25: ['Adventure', 'Приключенческие игры'], 28: ['Simulation', 'Симуляторы'] };
const genresOf = (g) => (g.meta || g.facts).genres;
const genreName = (id, r) => GENRES[id][r ? 1 : 0];
function details(g, lang) {
  const r = isRu(lang), none = { appid: null, hasData: true, movies: [], screenshots: [], sizeBytes: null, source: '', genres: genresOf(g).map((id) => genreName(id, r)) };
  if (g.facts) {
    const f = g.facts, one = r ? f.ru : f.en;
    return { ...none, shortDescription: one, about: [one, g.system ? (r ? 'Свободная игра с открытым кодом. В демо она показана: установленный Hex Launcher запускает такие игры в вашем эмуляторе.' : 'A free game with open source. The demo only shows it: the installed Hex Launcher starts such games in your own emulator.')
        : r ? 'В демо игра показана как часть библиотеки: часы и размер для примера. Запускает её установленный Hex Launcher.' : 'The demo shows this game as part of a library: the hours and the size are examples. The installed Hex Launcher starts it.'],
      developers: [f.dev], publishers: f.pub || [f.dev], releaseDate: f.date[r ? 1 : 0] };
  }
  const m = g.meta, txt = r ? m.ru : m.en;
  return { ...none, shortDescription: txt.short, about: [...txt.about, (r ? 'Лицензия: ' : 'License: ') + m.license], developers: m.developers, publishers: m.publishers, releaseDate: r ? m.released.ru : m.released.en,
    screenshots: [1, 2, 3].map((n) => ({ thumb: abs(`../games/${m.key}/art/shot${n}-thumb.jpg`), full: abs(`../games/${m.key}/art/shot${n}.jpg`) })) };
}

// ---- What to play: the launcher's mock picks, the reasons are only those that hold for this library
const play = makePlayCommands({ games, find, NOW, emit, library: () => library() });
function reason(g, was) {
  if (!['left', 'story', 'likeGame', 'usual'].includes(was.kind)) return was;
  if (g.lastPlayed) return { kind: 'lastPlayed', at: g.lastPlayed };
  const top = games.filter((x) => x !== g && x.playtimeSecs > 40 * HOUR && x.facts).sort((a, b) => b.playtimeSecs - a.playtimeSecs);
  for (const x of top) { const id = genresOf(g).find((k) => k !== 1 && genresOf(x).includes(k)); if (id) return { kind: 'likeGame', genre: genreName(id, document.documentElement.lang === 'ru'), title: x.title }; }
  return { kind: 'neverStarted', sure: true };
}

// ---- notes for the bell
const notes = [
  { id: 2, kind: 'found', key: 'demo', title: 'Freedoom', body: String(GAMES.length - 1), at: NOW - 3 * HOUR, read: false },
  { id: 1, kind: 'free', key: 'epic:cloud-gardens', title: 'Cloud Gardens', body: '', at: NOW - DAY, read: true },   // leads to Store, Free, where the game is
];

// ---- launching: the host loads the game under the launch screen, then shows it
let staged = null, now = null;   // now: the game that starts or runs, for the phone
const back = (id, why) => { if (staged === id) { staged = null; emit('stage', { id, phase: 'back', reason: why }); } emit('game-state', { id, state: 'stopped' }); };
const host = createHost({
  find,
  onRunning: (id) => {
    now = { id, since: Date.now() };
    emit('game-state', { id, state: 'running' });
    if (staged === id) emit('stage', { id, phase: 'game', reason: '' });
  },
  onExit: (id, secs) => {
    now = null;
    const g = find(id), at = Math.floor(Date.now() / 1000), s = Math.max(0, Math.round(secs));
    if (g && s >= 1) { visits.push({ id, start: at - s, secs: s }); log.push({ id, title: g.title, start: at - s, secs: s }); }
    if (g) { g.lastPlayed = at; g.playtimeSecs += s; }
    back(id, 'exit');
    changed();
  },
  onFail: (id, why) => {
    now = null;
    back(id, 'fail');
    if (why) setTimeout(() => toast(why, 4200), 400);   // after the launch screen has gone
  },
});
/** A game that is only shown: the launch screen plays its part, then the demo says who would start it. */
async function show(g, id) {
  await sleep(1900);
  const store = (g.copies || []).find((c) => c.id === id) || g;
  back(g.id, 'exit');
  await sleep(1000);
  onlyShown(g.title, ['custom', 'emulators'].includes(store.source) ? '' : sourceName(store.source));
}

const need = (id) => { const g = find(id); if (!g) throw 'unknown game'; return g; };
const pc = makePc({ find, emit, NOW, ru, abs, playables: games.filter((g) => g.meta), log: () => log, setHero: edits.setHero });
filterRows(visibleRows);
const year = makeYear({ log: () => log, find });
const phone = makePhone({ games, find, emit, running: () => now, note: (id) => edits.state().notes[id], commands: { set_play_next: (a) => own.set_play_next(a), set_game_note: (a) => own.set_game_note(a), couch_volume: (a) => own.couch_volume(a) } });

export const own = {
  ...extras, ...play, ...lib.commands, ...copies, ...disks, ...pc, ...edits.commands, ...year.commands, ...family.commands, ...phone.commands, ...makeExtras({ find, NOW, ru, onPhone: phone.send }),   // first: the commands below are the demo's own
  get_library: async () => library(),
  refresh: async () => { await sleep(600); const l = library(); emit('library-changed', l); return l; },
  detect_launchers: async () => { await sleep(700); return library().launchers.filter((l) => l.source !== 'custom').map((l) => ({ ...l, enabled: !off.includes(l.source), error: null })); },
  get_environment: async () => ({ ...(await coreInvoke('get_environment')), version: VERSION, installedGameCount: games.length, dataDir: '', textScale: 100 }),
  get_settings: async () => { const s = { ...(await coreInvoke('get_settings')), homeRows: [{ id: 'col:' + PLAYABLE, on: true }], ...read(SKEY), setupDone: true, onboarded: true, setupOffer: '', rescanOnStart: false }; off = s.disabledSources || []; return s; },
  // the settings survive a reload (the language switch reloads the page)
  set_settings: async (a = {}) => {
    const r = await coreInvoke('set_settings', a);
    write(SKEY, { ...read(SKEY), ...(a.settings || {}), ...(a.settings && a.settings.disabledLaunchers ? { disabledSources: a.settings.disabledLaunchers } : {}) });
    const was = off.join();
    off = r.disabledSources || [];
    if (off.join() !== was) emit('library-changed', library());
    return { ...r, rescanOnStart: false };
  },
  get_stats: async (a) => { const s = await extras.get_stats(a); return { ...s, ...year.told(s.monthly.month) }; },
  stream_view: async () => ({ client: false, pcs: [], sync: false, tell: false, others: false, cloud: null }),
  stage_begin: async ({ id }) => {
    staged = id;
    // the launch screen waits for the window to reach full size; the page is already as big as it gets
    setTimeout(() => dispatchEvent(new Event('resize')), 0);
  },
  stage_handoff: async () => { host.reveal(); },
  library_heard: async () => {},
  game_end_now: async () => false,
  launch_give_up: async () => {},
  stage_end: async () => { staged = null; if (now && !now.since) now = null; host.cancel(); },
  play: async ({ id }) => {
    const g = need(id);
    emit('game-state', { id: g.id, state: 'launching' });
    if (g.meta) now = { id: g.id, since: 0 };
    if (g.meta) host.launch(g); else show(g, id);
  },
  quit_game: async ({ id }) => { if (!host.isRunning(id)) return 0; host.quit(); return 1; },
  itch_games: async () => [],
  game_window: async () => false,
  game_return: async () => false,
  game_process_count: async ({ id }) => (host.isRunning(id) ? 1 : 0),
  games_running: async () => [],
  get_launch_options: async (a) => { const o = await extras.get_launch_options(a); return { ...o, exes: [], tasks: [], skipArg: null }; },
  // store games outside this library come from the launcher's mock, minus its made-up trailer addresses
  get_game_details: async (a) => { const g = find(a.id); if (!g) return { ...(await coreInvoke('get_game_details', a)), movies: [] }; await sleep(200); return details(g, a.lang); },
  get_game_news: async () => [],
  get_game_post: async () => null,
  game_updated_since: async () => null,
  get_game_reviews: async () => ({ hasData: false, scoreDesc: '', positivePct: null, total: 0, items: [] }),
  get_pcgw: async () => null,
  get_hltb: async () => null,
  library_hltb: async () => ({ enabled: false, hours: {} }),
  get_trophies: async () => null,
  get_trophy_pins: async () => [],
  show_trophy: async () => null,
  steam_shelves_preview: async () => null,
  retro_account: async () => ({ user: null, refused: false, possible: false }),
  get_accounts: async () => [],
  signin_share_status: async () => ({ enabled: false, busy: false, folder: null, suggestions: [], offer: [], asks: [], pending: null, todo: [], links: [], note: null }),   // asked with the menu; its rows are not shown
  // asked by a page or the search for rows that are not shown here (demo/pc.js): switched off or empty, never an error
  friends_get_config: async () => null,   // with an answer the page of Xbox would offer a sign-in
  backup_list: async () => [],
  sync_status: async () => ({ enabled: false, folder: null, backups: false, running: false, lastOk: 0, error: null, protected: false, askAgain: false, open: 0, devices: [], waiting: 0, away: 0, newer: 0, suggestions: [], turnOn: null, noCloud: false }),
  detect_playnite: async () => ({ found: false }),
  steam_accounts: async () => ({ available: false, running: false, active: null, accounts: [] }),
  friends_count: async () => ({ enabled: false, inGame: 0, online: 0 }),
  addons_list: async () => [],
  addons_providers: async () => [],
  addons_themes: async () => [],
  addons_broken: async () => [],
  addons_dev_get: async () => null,
  addons_updates: async () => ({ on: false, catalog: false, ready: [], trials: [] }),
  addons_active_theme: async () => null,
  addons_warnings: async () => [],
  addons_tasks_due: async () => [],
  addons_event: async () => [],
  steam_game_owner: async () => null,
  haptic: async () => false,
  haptic_status: async () => [],
  pad_mouse_view: async () => ({ usable: false, allowed: false, ready: false }),
  pad_is_ours: async () => true,
  pad_touched: async () => {},
  mac_pads: async () => [],
  media_poster: async () => {},
  suggest_games: async (a) => { const r = await play.suggest_games(a); return { ...r, picks: r.picks.map((p) => ({ ...p, reason: reason(find(p.id), p.reason) })) }; },
  library_genres: async ({ lang }) => Object.fromEntries(games.map((g) => [g.id, genresOf(g).map((id) => ({ id, name: genreName(id, isRu(lang)) }))])),
  warm_genres: async () => true,
  library_good_for: async () => ({}),
  network_gone: async () => false,
  proton_info: async () => null,
  overlay_info: async () => ({ off: false, steam: false, bar: false, steamOpen: false, byHand: [] }),
  ingame_game: async () => ({ offered: false, choice: null, all: false }),
  library_platforms: async () => Object.fromEntries(games.filter((g) => g.facts).map((g) => [g.id, { ...g.facts.platforms }])),
  third_party_groups: async () => [],
  emulators_info: async () => ({ names: ['RetroArch'], waiting: 0 }),
  set_favorite: async ({ id, favorite }) => { need(id).favorite = !!favorite; changed(); },
  set_hidden: async ({ id, hidden }) => { need(id).hidden = !!hidden; changed(); },
  set_status: async ({ id, status }) => { need(id).status = status || null; if (['done', 'dropped'].includes(status)) need(id).playNext = null; changed(); },
  create_collection: async ({ name }) => {
    const n = String(name).split(/\s+/).filter(Boolean).join(' ');
    if (!n || n.length > 40) throw 'bad collection name';
    const old = collections.find((c) => c.toLowerCase() === n.toLowerCase());
    if (old) return old;
    collections.push(n); changed(); return n;
  },
  delete_collection: async ({ name }) => { collections = collections.filter((c) => c !== name); games.forEach((g) => { g.collections = g.collections.filter((c) => c !== name); }); changed(); },
  set_in_collection: async ({ id, name, on }) => {
    const g = need(id); if (!collections.includes(name)) throw 'unknown collection';
    g.collections = g.collections.filter((c) => c !== name); if (on) g.collections.push(name); changed();
  },
  update_custom_game: async ({ id, title }) => { const g = need(id); if (title) g.title = title; changed(); },
  get_custom_info: async ({ id }) => { const g = need(id); return { file: g.meta ? g.meta.key : '', kind: 'exe' }; },
  notes_list: async () => ({ items: notes.map((n) => ({ ...n })), unread: notes.filter((n) => !n.read).length }),
  notes_read: async ({ id }) => { notes.forEach((n) => { if (id == null || n.id === id) n.read = true; }); const u = notes.filter((n) => !n.read).length; emit('notes-changed', u); return u; },
  notes_clear: async () => { notes.length = 0; emit('notes-changed', 0); },
  open_external: async ({ url }) => { if (/^https:\/\//.test(String(url))) window.open(url, '_blank', 'noopener'); },
  bug_report_preview: async () => { say('report'); throw 'the demo has no diagnostics'; },
  send_bug_report: async () => { say('report'); throw 'the demo sends nothing'; },
  export_diagnostics: async () => { say('report'); throw 'the demo has no diagnostics'; },
};
delete own.pathOf;
// the store tab (demo/shop.js)
Object.assign(own, makeDemoShop({ games, emit, NOW }));

/** Answered by the launcher's own mock on purpose: neutral answers without anybody's data. */
export const CORE = ['redeem_open', 'prompts_view', 'launcher_setup_view', 'update_view', 'get_components', 'get_data_notices', 'get_launch_mode', 'list_wallpapers', 'window_minimize', 'window_toggle_maximize', 'window_is_maximized', 'window_set_fullscreen', 'window_close', 'full_screen_displays'];
/** The way to these is hidden in the demo (feature switches in pc.js, `visibleRows`, nothing signed in, no add-ons). */
export const HIDDEN = [
  // the demo does not update itself
  'update_answer',
  // no store ever asks anything here
  'prompt_show', 'prompt_dismiss', 'pad_mouse_ask', 'stage_show', 'play_direct', 'xbox_trouble', 'open_gaming_services', 'itch_licence', 'itch_licence_answer',
  // no add-ons in the demo: no pages, no themes, no stores of their own
  'addons_look', 'addons_set_looks', 'addons_update', 'addons_update_result', 'addons_catalog', 'addons_catalog_open', 'addons_catalog_install', 'addons_dev_key', 'addons_dev_key_create',
  'addons_add_exe_root', 'addons_call', 'addons_clear_override', 'addons_dev_check', 'addons_dev_create', 'addons_dev_link', 'addons_dev_log', 'addons_dev_log_clear',
  'addons_dev_note', 'addons_dev_pack', 'addons_dev_poll', 'addons_dev_reload', 'addons_dev_set', 'addons_drives', 'addons_entry', 'addons_grant_all', 'addons_install', 'addons_launch', 'addons_open_folder', 'addons_pick',
  'addons_provider_failed', 'addons_provider_ok', 'addons_provider_sanitize', 'addons_remove', 'addons_remove_exe_root', 'addons_route', 'addons_sanitize', 'addons_sanitize_rich', 'addons_set_enabled', 'addons_set_override',
  'addons_set_permission', 'addons_set_setting', 'addons_set_theme', 'addons_store_answer', 'addons_strike', 'addons_wallpaper_apply',
  // nobody is signed in and no friends are linked
  'sign_in', 'sign_out', 'cancel_sign_in', 'steam_forget', 'steam_switch', 'steam_entry_status', 'steam_entry_set', 'steam_shelves_take', 'steam_shelves_undo', 'proton_set', 'proton_open', 'overlay_set', 'ingame_view', 'ingame_set', 'ingame_game_set', 'discord_view', 'discord_link', 'discord_cancel', 'discord_unlink', 'discord_page', 'friends_get', 'friends_link', 'friends_open', 'friends_set_config', 'friends_unlink', 'friends_xbox_cancel', 'friends_xbox_sign_in',
  'friends_xbox_sign_out', 'social_check', 'social_games', 'social_join', 'social_mute', 'social_session', 'social_set', 'trophies_overview', 'set_trophy_pins', 'set_retro_account',
  'signin_share_ask', 'signin_share_cancel', 'signin_share_enable', 'signin_share_find', 'signin_share_folder', 'signin_share_give', 'signin_share_ignore', 'signin_share_skip', 'signin_share_unlink',
  // files of this computer: library backups and sync, own programs and folders, own pictures, the cache
  'backup_create', 'backup_open_folder', 'backup_preview', 'backup_restore', 'sync_account', 'sync_choose', 'sync_enable', 'sync_now', 'sync_backups', 'sync_protect', 'sync_unlock', 'sync_unprotect', 'path_list', 'path_picked', 'add_custom_game', 'preview_custom_game', 'remove_custom_game',
  'folder_forget', 'folder_scan_add', 'folder_scan_edit', 'folder_scan_start', 'folder_scan_undo', 'set_art_link', 'detection_report', 'import_playnite',
  // the pictures of the demo stay where they are, and there is no phone
  'media_delete', 'media_send', 'media_trim', 'media_trim_info',
  // a web page puts nothing on the desktop
  'shortcut_make',
  // parts of the installed program
  'install_component', 'remove_component', 'cancel_component', 'start_preparation', 'enter_big_screen_cmd', 'mcp_answer', 'mcp_audit', 'mcp_audit_clear', 'mcp_forget_clients', 'mcp_get', 'mcp_revoke',
  'mcp_set_enabled', 'phone_network_settings', 'vibepollo_add', 'vibepollo_remove', 'vibepollo_status', 'stream_host_games', 'stream_open', 'stream_site', 'cloud_start', 'autostart_open', 'stream_reach', 'stream_set_mac', 'stream_start', 'stream_tell', 'stream_wake', 'stream_wake_stop', 'open_store_download', 'launcher_setup_info', 'launcher_setup_start', 'launcher_setup_open', 'launcher_setup_cancel', 'third_party_open', 'third_party_play',
];

export async function mockInvoke(cmd, args = {}) {
  family.gate(cmd, args);   // a locked screen and a child's profile answer less
  const fn = own[cmd];
  if (fn) return fn(args);
  if (CORE.includes(cmd)) return coreInvoke(cmd, args);
  throw `not in the demo: ${cmd}`;
}

export async function mockListen(event, handler) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(handler);
  return () => listeners.get(event).delete(handler);
}
