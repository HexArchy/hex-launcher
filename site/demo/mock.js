// Demo backend of the public site (staged as app/mock.js by tools/build-site.ps1; the launcher's own plain-browser mock is
// staged next to it as mock-core.js). The library holds real open-source browser games (demo/games.js) that really start:
// Play runs the launcher's own launch screen while the game loads, then the game plays inside the page (demo/host.js), and
// quitting it brings the launcher's return animation. Every other command is answered by mock-core.js, except the ones that
// would show its fake library or need a real computer.
import { mockInvoke as coreInvoke, mockListen as coreListen } from './mock-core.js';
import { GAMES, HOUR, DAY } from './demo/games.js';
import { createHost } from './demo/host.js';
import { makeDemoShop } from './demo/shop.js';
import { toast } from './js/parts/toast.js';
import { makeExtraCommands } from './mockextras.js';

const VERSION = '__HEX_VERSION__';   // stamped by tools/build-site.ps1 from Cargo.toml
const NOW = Math.floor(Date.now() / 1000);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const abs = (p) => new URL(p, import.meta.url).href;
const KEY = 'hexdemo.library.v1';
const SKEY = 'hexdemo.settings.v1';
const savedSettings = () => { try { const s = JSON.parse(localStorage.getItem(SKEY) || '{}'); return s && typeof s === 'object' ? s : {}; } catch { return {}; } };

// ---- events: ours, plus mock-core's for everything but the library and the play state (those would carry its fake games)
const listeners = new Map();
const OWN = new Set(['shop-changed', 'library-changed', 'game-state', 'stage', 'trophies-changed']);
function emit(event, payload) { (listeners.get(event) || []).forEach((fn) => fn({ event, payload })); }

// ---- the library
let saved = {};
try { saved = JSON.parse(localStorage.getItem(KEY) || '{}') || {}; } catch { saved = {}; }
const persist = () => { try { localStorage.setItem(KEY, JSON.stringify({ ...Object.fromEntries(games.map((g) => [g.id, { p: g.playtimeSecs, l: g.lastPlayed, f: g.favorite, h: g.hidden, s: g.status, c: g.collections }])), __collections: collections })); } catch { /* private mode */ } };
let collections = Array.isArray(saved.__collections) ? saved.__collections : [];
const games = GAMES.map((m, i) => {
  const s = saved['custom:' + m.key] || {};
  const art = (f) => abs(`../games/${m.key}/art/${f}`);
  return {
    id: 'custom:' + m.key, source: 'custom', title: m.title, installed: true,
    installDir: null, sizeBytes: m.sizeMB * 1024 * 1024,
    playtimeSecs: s.p ?? m.hours * HOUR, lastPlayed: s.l ?? Math.floor(NOW - m.lastDays * DAY),
    cover: art('cover.jpg'), hero: art('hero.jpg'), square: art('square.jpg'), logo: art('logo.png'), icon: null,
    heroes: [{ path: art('hero.jpg'), width: 1920, height: 1080, kind: 'hero' }],
    favorite: s.f ?? m.favorite, hidden: s.h ?? false, exeHint: null, owned: true, status: s.s ?? null, collections: s.c ?? [],
    addedAt: Math.floor(NOW - (40 + i * 9) * DAY),
    meta: m,
  };
});
const find = (id) => games.find((g) => g.id === id);
const pub = (g) => { const { meta, ...rest } = g; return structuredClone(rest); };   // eslint-disable-line no-unused-vars
function library() {
  const n = games.filter((g) => !g.hidden).length;
  return {
    games: games.map(pub),
    launchers: [{ source: 'custom', name: 'Custom', installed: true, gameCount: n, installedCount: n }],
    collections: [...collections],
  };
}
const changed = () => { persist(); emit('library-changed', library()); };
const saveColls = () => { saved.__collections = collections; };

// ---- the game page: real facts about each game, both languages
const ru = (lang) => lang === 'russian' || lang === 'ru';
function details(g, lang) {
  const m = g.meta, txt = ru(lang) ? m.ru : m.en;
  const shots = [1, 2, 3].map((n) => ({ thumb: abs(`../games/${m.key}/art/shot${n}-thumb.jpg`), full: abs(`../games/${m.key}/art/shot${n}.jpg`) }));
  return {
    appid: null, hasData: true, shortDescription: txt.short, about: txt.about,
    developers: m.developers, publishers: m.publishers, releaseDate: ru(lang) ? m.released.ru : m.released.en,
    genres: m.genres.map((id) => GENRES[id][ru(lang) ? 1 : 0]), movies: [], screenshots: shots, sizeBytes: null, source: '',
  };
}
const GENRES = { 1: ['Action', 'Экшены'], 4: ['Casual', 'Казуальные игры'], 9: ['Racing', 'Гонки'], 23: ['Indie', 'Инди'], 25: ['Adventure', 'Приключенческие игры'] };

// ---- notes for the bell: what a fresh install would say
const notes = [
  { id: 2, kind: 'found', key: 'demo', title: 'Freedoom', body: String(games.length - 1), at: NOW - 3 * HOUR, read: false },
  { id: 1, kind: 'update', key: VERSION, title: VERSION, body: '', at: NOW - 2 * DAY, read: true },
];

// ---- statistics and the game page's extras: mock-core's, over the demo's library (a play log made from its play times), plus
// what is played on this visit
const played = [];
const extras = makeExtraCommands({ games, find, NOW, mockShot: () => null, emit });
async function stats(a) {
  const s = await extras.get_stats(a);
  for (const r of played) {
    s.totalSecs += r.secs; s.totalSessions += 1;
    for (const p of [s.today, s.week, s.month]) { p.secs += r.secs; p.sessions += 1; }
    if (s.days.length) s.days[s.days.length - 1].secs += r.secs;
    const t = s.top.find((x) => x.id === r.id);
    if (t) { t.secs += r.secs; t.sessions += 1; } else s.top.push({ id: r.id, title: r.title, secs: r.secs, sessions: 1 });
    s.top.sort((x, y) => y.secs - x.secs);
    s.recent = [r, ...s.recent].slice(0, 8);
    const d = new Date(r.start * 1000), p2 = (n) => String(n).padStart(2, '0');
    if (s.monthly && s.monthly.month === d.getFullYear() + '-' + p2(d.getMonth() + 1)) {
      s.monthly.secs += r.secs; s.monthly.sessions += 1;
      const day = s.monthly.days.find((x) => x.date === s.monthly.month + '-' + p2(d.getDate()));
      if (day) day.secs += r.secs;
    }
  }
  return s;
}

// ---- launching: the host loads the game under the launch screen, then shows it
let staged = null;
const host = createHost({
  find,
  onRunning: (id) => {
    emit('game-state', { id, state: 'running' });
    if (staged === id) emit('stage', { id, phase: 'game', reason: '' });
  },
  onExit: (id, secs) => {
    const g = find(id);
    if (g && secs >= 1) played.push({ id, title: g.title, start: Math.floor(Date.now() / 1000 - secs), secs: Math.round(secs) });
    if (g) { g.lastPlayed = Math.floor(Date.now() / 1000); g.playtimeSecs += Math.max(0, Math.round(secs)); }
    if (staged === id) { staged = null; emit('stage', { id, phase: 'back', reason: 'exit' }); }
    emit('game-state', { id, state: 'stopped' });
    changed();
  },
  onFail: (id, text) => {
    if (staged === id) { staged = null; emit('stage', { id, phase: 'back', reason: 'fail' }); }
    emit('game-state', { id, state: 'stopped' });
    if (text) setTimeout(() => toast(text, 4200), 400);   // after the launch screen has gone
  },
});

const own = {
  ...extras,   // first: the commands below are the demo's own
  get_library: () => library(),
  refresh: async () => { await sleep(600); const l = library(); emit('library-changed', l); return l; },
  detect_launchers: async () => { await sleep(700); return []; },
  get_environment: async () => ({ ...(await coreInvoke('get_environment')), version: VERSION, installedGameCount: games.length, dataDir: '~/.hex-launcher' }),
  get_settings: async () => ({ ...(await coreInvoke('get_settings')), ...savedSettings(), rescanOnStart: false }),
  // the settings survive a reload (the language switch reloads the page)
  set_settings: async (a = {}) => {
    const r = await coreInvoke('set_settings', a);
    try { localStorage.setItem(SKEY, JSON.stringify({ ...savedSettings(), ...(a.settings || {}) })); } catch { /* private mode */ }
    return { ...r, rescanOnStart: false };
  },
  stage_begin: async ({ id }) => {
    staged = id;
    // the launch screen waits for the window to grow to full screen first; the page is as big as it gets already
    setTimeout(() => dispatchEvent(new Event('resize')), 0);
  },
  stage_handoff: async () => { host.reveal(); },
  stage_end: async () => { staged = null; host.cancel(); },
  play: async ({ id }) => {
    const g = find(id);
    if (!g) throw 'unknown game';
    emit('game-state', { id, state: 'launching' });
    host.launch(g);
  },
  quit_game: async ({ id }) => { if (!host.isRunning(id)) return 0; host.quit(); return 1; },
  game_process_count: async ({ id }) => (host.isRunning(id) ? 1 : 0),
  install: async () => 'installer',
  open_folder: async () => { throw 'a browser game has no folder'; },
  get_store_size: async () => null,
  // a store game's details (the store page's peek) come from mock-core, without its made-up trailer addresses
  get_game_details: async (a) => { const g = find(a.id); if (!g) return { ...(await coreInvoke('get_game_details', a)), movies: [] }; await sleep(200); return details(g, a.lang); },
  get_stats: stats,
  get_game_reviews: async () => ({ hasData: false, scoreDesc: '', positivePct: null, total: 0, items: [] }),
  get_trophies: async () => null,
  get_friends: async () => [],
  library_genres: async ({ lang }) => Object.fromEntries(games.map((g) => [g.id, g.meta.genres.map((id) => ({ id, name: GENRES[id][ru(lang) ? 1 : 0] }))])),
  warm_genres: async () => true,
  library_platforms: async () => ({}),
  mac_compat: async () => null,
  third_party_groups: async () => [],
  set_favorite: async ({ id, favorite }) => { const g = find(id); if (!g) throw 'unknown game'; g.favorite = !!favorite; changed(); },
  set_hidden: async ({ id, hidden }) => { const g = find(id); if (!g) throw 'unknown game'; g.hidden = !!hidden; changed(); },
  set_status: async ({ id, status }) => { const g = find(id); if (!g) throw 'unknown game'; g.status = status || null; changed(); },
  create_collection: async ({ name }) => {
    const n = String(name).split(/\s+/).filter(Boolean).join(' ');
    if (!n || n.length > 40) throw 'bad collection name';
    const old = collections.find((c) => c.toLowerCase() === n.toLowerCase());
    if (old) return old;
    collections.push(n); saveColls(); changed(); return n;
  },
  delete_collection: async ({ name }) => { collections = collections.filter((c) => c !== name); games.forEach((g) => { g.collections = g.collections.filter((c) => c !== name); }); saveColls(); changed(); },
  set_in_collection: async ({ id, name, on }) => {
    const g = find(id); if (!g) throw 'unknown game'; if (!collections.includes(name)) throw 'unknown collection';
    g.collections = g.collections.filter((c) => c !== name); if (on) g.collections.push(name); saveColls(); changed();
  },
  notes_list: async () => ({ items: notes.map((n) => ({ ...n })), unread: notes.filter((n) => !n.read).length }),
  notes_read: async ({ id }) => { notes.forEach((n) => { if (id == null || n.id === id) n.read = true; }); const u = notes.filter((n) => !n.read).length; emit('notes-changed', u); return u; },
  notes_clear: async () => { notes.length = 0; emit('notes-changed', 0); },
  send_bug_report: async () => { await sleep(300); throw 'the demo sends nothing'; },
};
// the store tab: the launcher's design-time store data, for where the visitor is (demo/shop.js)
Object.assign(own, makeDemoShop({ games, emit, NOW }));

export async function mockInvoke(cmd, args = {}) {
  const fn = own[cmd];
  if (fn) return fn(args);
  return coreInvoke(cmd, args);
}

export async function mockListen(event, handler) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(handler);
  const off = OWN.has(event) ? null : await coreListen(event, handler);
  return () => { listeners.get(event).delete(handler); if (off) off(); };
}
