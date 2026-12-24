// Picture warm-up: loads and decodes pictures before a screen asks for them, keeps a bounded set of decoded ones and
// remembers dead addresses. It works next to the WebView's own HTTP cache: a tile built later gets its decoded picture in the same frame.
// Low priority: a few requests at a time, started from idle time, paused while a game runs or the window is hidden,
// off when "download art" is off.
import { state, subscribe } from '../state.js';
import { isQuiet } from './quiet.js';
import { CORS } from './art.js';

const MAX_READY = { home: 48, store: 60 };   // decoded tile-sized pictures kept (about 80 MB); each owner drops its own oldest
const CONCURRENCY = 3;          // the store CDNs throttle bursts
const DEAD_MS = 3 * 60 * 1000;

/** Addresses that failed and when; skipped for a few minutes, shared with the tiles. */
const DEAD = new Map();
export const markDead = (u) => DEAD.set(u, Date.now());
export const clearDead = (u) => DEAD.delete(u);
export function isDead(u) {
  const at = DEAD.get(u);
  if (at && Date.now() - at < DEAD_MS) return true;
  DEAD.delete(u);
  return false;
}

const SEEN = new Set();          // big pictures fetched once but not kept (`warm` with hold:false)
const READY = new Map();        // url -> { img, owner }, insertion order = age
const queues = { local: [], remote: [] };   // { url, hold, owner }, what is about to be opened first. Two: a store that may not be asked must not hold up the user's own files
const waiting = new Map();      // url -> [resolve]
let active = 0;

export const isReady = (u) => READY.has(u);
const have = (u) => READY.has(u) || SEEN.has(u);

/** Marks as used (moves it to the young end). */
export function touch(u) {
  const it = READY.get(u);
  if (it) { READY.delete(u); READY.set(u, it); }
}

const remote = (u) => /^https?:\/\/(?!heximg\.localhost|tauri\.localhost)/i.test(u);

/** May the warm-up run now? Not while a game runs or the window is hidden, and not for remote pictures with "download art" off. */
function allowed(url) {
  if (isQuiet() || document.hidden) return false;
  if (remote(url) && state.settings && state.settings.downloadArt === false) return false;
  const c = navigator.connection;
  return !(c && c.saveData);
}

function finish(url, ok) {
  const w = waiting.get(url);
  waiting.delete(url);
  if (w) w.forEach((r) => r(ok));
}

function keep(url, img, owner) {
  READY.set(url, { img, owner });
  const own = [...READY].filter(([, it]) => it.owner === owner);
  for (const [u] of own.slice(0, Math.max(0, own.length - MAX_READY[owner]))) READY.delete(u);
}

function load({ url, hold, owner }) {
  return new Promise((res) => {
    const img = new Image();
    // Home measures its pictures and asks with CORS, the store's tiles do not: asked for in another way a picture is read and decoded twice
    if (owner === 'home' && CORS) img.crossOrigin = 'anonymous';
    img.decoding = 'async';
    let done = false;
    const end = (ok) => {
      if (done) return;
      done = true; clearTimeout(limit);
      if (ok) {
        if (!hold) { SEEN.add(url); if (SEEN.size > 300) SEEN.delete(SEEN.values().next().value); res(true); return; }
        keep(url, img, owner);
      } else markDead(url);
      res(ok);
    };
    img.onerror = () => end(false);
    img.onload = () => {
      if (img.naturalWidth < 16 || img.naturalHeight < 16) { end(false); return; }
      (img.decode ? img.decode().catch(() => {}) : Promise.resolve()).then(() => end(true));
    };
    const limit = setTimeout(() => end(false), 20000);
    img.src = url;
  });
}

let scheduled = false;
function run() {
  scheduled = false;
  while (active < CONCURRENCY) {
    const queue = [queues.local, queues.remote].find((q) => q.length && allowed(q[0].url));   // `resume()` restarts what may not run now
    if (!queue) return;
    const job = queue.shift(), { url } = job;
    if (have(url) || isDead(url)) { finish(url, have(url)); continue; }
    active++;
    load(job).then((ok) => { active--; finish(url, ok); schedule(); });
  }
}
/** Starts from idle time, never in the middle of a frame. */
function schedule() {
  if (scheduled) return;
  scheduled = true;
  (window.requestIdleCallback || ((f) => setTimeout(f, 40)))(run, { timeout: 400 });
}

/** Queues pictures. `prio` 0 is background, 1 is what the user is about to open: first in the queue, in the given order. Resolves to whether all are ready. */
export function warm(urls, prio = 0, { hold = true, owner = 'store' } = {}) {
  const list = (Array.isArray(urls) ? urls : [urls]).filter((u) => typeof u === 'string' && u && !u.startsWith('data:') && !u.startsWith('blob:'));
  const ps = [], front = { local: [], remote: [] };
  for (const url of list) {
    if (have(url)) { touch(url); ps.push(Promise.resolve(true)); continue; }
    if (isDead(url)) { ps.push(Promise.resolve(false)); continue; }
    const at = remote(url) ? 'remote' : 'local', queue = queues[at];
    if (waiting.has(url)) {
      const i = prio ? queue.findIndex((q) => q.url === url) : -1;
      if (i >= 0) front[at].push(...queue.splice(i, 1));
      ps.push(new Promise((r) => waiting.get(url).push(r)));
      continue;
    }
    waiting.set(url, []);
    (prio ? front[at] : queue).push({ url, hold, owner });
    ps.push(new Promise((r) => waiting.get(url).push(r)));
  }
  for (const at of ['local', 'remote']) queues[at].unshift(...front[at]);
  schedule();
  return Promise.all(ps).then((a) => a.every(Boolean));
}

export function stats() { return { ready: READY.size, queued: queues.local.length + queues.remote.length, active, dead: DEAD.size }; }

/** Kicks the queue again after quiet or hidden. */
export function resume() { schedule(); }

let wired = false;
export function wireArtCache() {
  if (wired) return;
  wired = true;
  document.addEventListener('visibilitychange', () => { if (!document.hidden) resume(); });
  let wasQuiet = isQuiet();
  subscribe(() => { const q = isQuiet(); if (wasQuiet && !q) resume(); wasQuiet = q; });
}
