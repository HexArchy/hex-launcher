// Mock of the play log and "What to play" (crates/hex-app/src/{stats,suggest}.rs, crates/hex-store/src/{playlog,suggest}.rs).
// Design-time: #stats&histp (the history page), #...&nostats (empty play log), #whatplay[/<minutes>[/continue|new]],
// #stats&lastplay=<days> (nothing played for that long),
// #whatplay&next[=<n>] (n games in "Play next"), #page/<n>&away (last played two months earlier),
// #whatplay&wpalone (no games for several), #whatplay&wpnone (nothing fits), &wpempty (empty library), &wpfew (two games only).
// #page/<n>&frames[=<word or reason of crates/hex-frames>] (how the game ran the last time), #settings/net&framesask (Windows does not allow it yet).
import { playLog } from './mockextras.js';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const pad2 = (n) => String(n).padStart(2, '0');
const ymd = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;

/** "Play next" (hex-store/src/playnext.rs): `id` before the game `before`, or last; a new one is refused when the list is full. */
export function placeNext(games, id, on, before = null) {
  const g = games.find((x) => x.id === id);
  if (!g) throw 'unknown game';
  if (!on) { g.playNext = null; return; }
  const list = games.filter((x) => x.playNext != null && !x.hidden && x !== g).sort((a, b) => a.playNext - b.playNext);
  if (g.playNext == null && list.length >= 10) throw 'full';
  const at = list.findIndex((x) => x.id === before);
  list.splice(at < 0 ? list.length : at, 0, g);
  list.forEach((x, i) => { x.playNext = (i + 1) * 1000; });
}

const played = (r) => ({ copy: r.id, title: r.title, start: r.start, secs: r.secs, full: r.full || r.secs });
const counted = () => playLog().filter((r) => r.secs > 0);
const removed = () => playLog().filter((r) => !r.secs).sort((a, b) => b.start - a.start).map(played);

/** "How games run" (src/frames.rs). */
function makeFrames() {
  const kind = () => (/[&#]frames(?:=(\w+))?(?=&|$)/.exec(location.hash) || [])[1], asked = () => /[&#]frames(?=[=&]|$)/.test(location.hash);
  let on = null, given = null;
  const isOn = () => on ?? asked();
  const view = () => ({ available: true, on: isOn(), access: given ? 'afterSignIn' : given === false || /[&#]framesask/.test(location.hash) ? 'missing' : 'given', given: !!given });
  const RAN = { smooth: [60, 56, 1, 0.0002], slow: [22, 20, 0, 0], sometimes: [58.4, 41, 14, 0.0062], often: [47, 19, 163, 0.034] };
  return {
    frames_view: async () => view(),
    frames_set: async ({ on: to }) => { on = to; return view(); },
    // #framesask=declined and =cannot: Windows says no
    frames_allow: async ({ on: to }) => {
      const no = /[&#]framesask=(\w+)/.exec(location.hash);
      if (no) throw no[1];
      on = given = to; return view();
    },
    frames_last: async () => {
      if (!isOn()) return null;
      const k = kind() || 'sometimes', at = Math.floor(Date.now() / 1000) - 3600, r = RAN[k];
      return r ? { at, secs: 4320, word: k, fps: r[0], low: r[1], stutters: r[2], lost: r[3] } : { at, secs: 120, why: k, stutters: 0, lost: 0 };
    },
  };
}

export function makePlayCommands({ games, emit, library, goodFor }) {
  const flag = (f) => location.hash.includes(f);
  const next = /&next(?:=(\d+))?(?=&|$)/.exec(location.hash);
  if (next) games.filter((g) => !g.hidden && !['done', 'dropped'].includes(g.status)).filter((g, i) => i % 3 !== 1).slice(0, +next[1] || 6).forEach((g) => placeNext(games, g.id, true));
  if (flag('&away')) for (const g of games) if (g.lastPlayed) g.lastPlayed -= 60 * 86400;
  let minutes = null, mode = 'any';
  const refused = new Set();
  let learned = flag('wplearned');
  const started = (g) => g.playtimeSecs > 0 || !!g.lastPlayed;
  // a rough stand-in for hex-store/src/suggest.rs: the same reasons, a simpler order
  function reasonOf(g, i) {
    const full = g.playtimeFrom === 'store' || g.source === 'custom';
    if (started(g)) {
      if (full && i % 3 === 0) return { kind: 'left', hours: minutes === 30 ? 0.5 : 2 };
      if (minutes && i % 3 === 1) return { kind: 'usual', minutes: Math.min(minutes, 95) };
      return g.lastPlayed ? { kind: 'lastPlayed', at: g.lastPlayed } : { kind: 'played', secs: g.playtimeSecs, viaHex: !full };
    }
    if (g.status === 'planned') return { kind: 'planned' };
    if (i % 4 === 3) return { kind: 'added' };
    if (i % 4 === 1) return { kind: 'story', hours: 8 };
    if (i % 4 === 2) return { kind: 'likeGame', genre: document.documentElement.lang === 'ru' ? 'Ролевые игры' : 'RPG', title: 'Baldur\'s Gate 3' };
    return { kind: 'neverStarted', sure: full };
  }
  return {
    suggest_games: async (a) => {
      await sleep(120);
      if (a.mode) { mode = a.mode; minutes = a.minutes ?? null; }
      const lib = flag('wpempty') ? [] : games.filter((g) => !g.hidden);
      const off = /[#&]offline(?=&|$)/.test(location.hash), good = off ? await goodFor() : {}, works = (g) => (good[g.id] || {}).offline;
      const fit = flag('wpnone') ? [] : lib.filter((g) => !['done', 'dropped'].includes(g.status) && g.playNext == null && (!off || g.installed && works(g) !== false) && (mode === 'any' || (mode === 'together' ? games.indexOf(g) % 2 === 0 : (mode === 'continue') === started(g))));
      const old = fit.filter(started).sort((x, y) => (y.lastPlayed || 0) - (x.lastPlayed || 0)), fresh = fit.filter((g) => !started(g));
      const mixed = []; for (let i = 0; i < Math.max(old.length, fresh.length); i++) mixed.push(...[old[i], fresh[i]].filter(Boolean));
      const ok = mixed.filter((g) => !refused.has(g.id)).slice(0, flag('wpfew') ? 2 : 8).sort((x, y) => y.installed - x.installed);
      return { picks: ok.map((g) => ({ id: g.id, installed: g.installed, reason: mode === 'together' ? { kind: 'together', with: ['online', 'coop', 'local'][(games.indexOf(g) >> 1) % 3] } : reasonOf(g, games.indexOf(g)) })), minutes, mode, refused: fit.filter((g) => refused.has(g.id)).length, library: lib.length, together: !flag('wpalone'), learned: learned || refused.size > 0, ...(off ? { offline: ok.filter(works).map((g) => g.id) } : {}) };
    },
    suggest_refuse: async ({ id }) => { refused.add(id); learned = true; },
    suggest_reset: async () => { refused.clear(); learned = false; },
    // the correction stands beside the session, like in the backend
    session_fix: async ({ id, start, secs, pin }) => {
      if (/[#&]child(?=&|$)/.test(location.hash) && pin !== '1234') throw pin ? 'family:wrong:0' : 'family:pin';
      const r = playLog().find((x) => x.id === id && x.start === start);
      if (!r) throw 'unknown session';
      r.full = r.full || r.secs;
      r.secs = Math.min(secs, r.full);
      emit('library-changed', library());
    },
    play_history: async ({ to } = {}) => {
      await sleep(150);
      const by = new Map();
      const put = (r, start, secs, continued) => { const k = ymd(new Date(start * 1000)); if (!by.has(k)) by.set(k, []); by.get(k).push({ id: r.id, title: r.title, start, secs, continued, copy: r.id, session: r.start, now: r.secs, full: r.full || r.secs }); };
      for (const r of counted()) {   // cut at midnight, like the backend
        const d = new Date(r.start * 1000), mid = Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1).getTime() / 1000);
        if (r.start + r.secs > mid) { put(r, r.start, mid - r.start, false); put(r, mid, r.start + r.secs - mid, true); } else put(r, r.start, r.secs, false);
      }
      const days = [...by.keys()].sort().reverse();
      const upTo = 60 + (to ? days.filter((d) => d >= to).length : 0);
      return { removed: removed().slice(0, 20), more: days.length > upTo, days: days.slice(0, upTo).map((date) => { const items = by.get(date).sort((a, b) => b.start - a.start); return { date, secs: items.reduce((a, x) => a + x.secs, 0), items }; }) };
    },
    ...makeFrames(),
    game_sessions: async ({ id }) => {
      await sleep(200);
      if (flag('&away')) { const g = games.find((x) => x.id === id), start = g && g.lastPlayed; return { count: 1, secs: 4800, sessions: start ? [played({ ...g, start, secs: 4800 })] : [], removed: [] }; }
      const mine = counted().filter((r) => r.id === id).sort((a, b) => b.start - a.start);
      return { removed: removed().filter((r) => r.copy === id), count: mine.length, secs: mine.reduce((a, r) => a + r.secs, 0), sessions: mine.slice(0, 20).map(played) };
    },
  };
}
