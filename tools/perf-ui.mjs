// The cost of the UI in numbers, in a headless Edge: the start, and moving around in a very large library.
//
//   node tools/perf-ui.mjs start [--ui=<dir>] [--base=<other ui dir>] [--games=3000] [--runs=7] [--cpu=4]
//   node tools/perf-ui.mjs screens [the same]      the ways from Home: Store, Settings, one move, a library that changed
//   node tools/perf-ui.mjs load  [--ui=<dir>] [--base=<other ui dir>] [--games=3000] [--runs=3] [--cpu=1] [--minutes=0]
//   node tools/perf-ui.mjs hour  [the same] [--minutes=60] [--speed=20]      a session in fast motion: the clock and every wait from 1 s on run 20 times faster
//   node tools/perf-ui.mjs leaks [the same] [--times=20] [--only=stats,mods]      opens and closes every screen, prints what each leaves behind
//   node tools/perf-ui.mjs walks [the same] [--walks=10] [--pages=300]      walks through every screen, other games each time: what is kept, and what still works at rest, beside a game and minimised
//   node tools/perf-ui.mjs info [the same]         a game page and its second screen: a game played lately, and one left alone for a month
//   node tools/perf-ui.mjs art [the same] [--delay=120]      the backdrop: how long the picture of the next game takes, pictures asked for twice
//   node tools/perf-ui.mjs ways [the same] [--only=library,store]      every way through the UI in numbers: work, frames, long tasks (WAYS)
//   node tools/perf-ui.mjs trace [the same] [--only=...] [--out=<dir>]      the same ways: where the time goes, which function forces a layout
//   node tools/perf-ui.mjs gallery [the same]      10,000 screenshots: the first picture and a held arrow
//   node tools/perf-ui.mjs taps [the same]         a pad in the hands: how far apart its readings are while a page opens, and the short presses lost in between
//
// `taps --unfocused`: the page has not the focus and asks the backend whose the pad is.
// `--size=2560x1080` is the window (1920x1080), `--uis=a@<dir>,b@<dir>` compares more than two folders.
//
// The page runs as in the app (`window.__TAURI__` is there, so no mock is part of the start); the answers were recorded from the
// mock before. With --base both folders take turns, so that other load on the PC meets both. Compare the numbers of one call only:
// software drawing, 60 Hz and no WebView2 make them unlike those of the app. TEMP decides where the browser profile goes.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { execFileSync } from 'node:child_process';
import { launch } from './site/cdp.mjs';

const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const [mode = 'start', ...rest] = process.argv.slice(2);
const opt = Object.fromEntries(rest.map((a) => { const [k, v = '1'] = a.replace(/^--/, '').split(/=(.*)/s); return [k, v]; }));
const uis = [['new', path.resolve(opt.ui || path.join(here, '../crates/hex-app/ui'))]];
if (opt.base) uis.unshift(['base', path.resolve(opt.base)]);
if (opt.uis) uis.splice(0, uis.length, ...opt.uis.split(',').map((x) => { const [n, d] = x.split(/@(.*)/s); return [n, path.resolve(d)]; }));
const [width, height] = (opt.size || '1920x1080').split('x').map(Number);
const games = +(opt.games || 3000), runs = +(opt.runs || (mode === 'load' ? 3 : 7)), cpu = +(opt.cpu || (mode === 'load' ? 1 : 4));
const median = (a) => { const s = [...a].sort((x, y) => x - y); return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2; };
const at = (a, p) => { const s = [...a].sort((x, y) => x - y); return s.length ? s[Math.min(s.length - 1, Math.floor(s.length * p))] : 0; };

// ---- the files, and small pictures made here
const TYPE = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp', '.woff2': 'font/woff2', '.json': 'application/json' };
const crcT = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const chunk = (type, data) => { const b = Buffer.concat([Buffer.from(type), data]); let c = 0xffffffff; for (const x of b) c = crcT[(c ^ x) & 255] ^ (c >>> 8); const len = Buffer.alloc(4), crc = Buffer.alloc(4); len.writeUInt32BE(data.length); crc.writeUInt32BE((c ^ 0xffffffff) >>> 0); return Buffer.concat([len, b, crc]); };
const pictures = new Map();
function picture(name) {   // <w>x<h>-<n>.png
  if (pictures.has(name)) return pictures.get(name);
  const [w, h, n] = name.split(/[x\-.]/).map(Number), raw = Buffer.alloc((w * 3 + 1) * h), head = Buffer.alloc(13);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const o = y * (w * 3 + 1) + 1 + x * 3; raw[o] = (x * 160 / w + n * 37) & 255; raw[o + 1] = y * 140 / h; raw[o + 2] = (n * 53) & 127; }
  head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  const png = Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw, { level: 1 })), chunk('IEND', Buffer.alloc(0))]);
  pictures.set(name, png);
  return png;
}
const arts = [];           // [host, address] of every picture asked for
const asked = new Map();   // host -> { js: [n, bytes], css: ... }
const srv = http.createServer((q, r) => {
  const url = decodeURIComponent(q.url.split('?')[0]), host = q.headers.host.split('.')[0], root = path.join(uis[+host.split('-')[0]]?.[1] || uis[0][1]);
  if (url.startsWith('/__art/')) {
    const send = () => { r.writeHead(200, { 'content-type': 'image/png', 'access-control-allow-origin': '*', 'cache-control': 'max-age=3600' }); r.end(picture(url.slice(7))); };
    arts.push([host, url]);
    if ((mode === 'art' || opt.delay) && url.startsWith('/__art/1')) setTimeout(send, +(opt.delay || 120)); else send();   // the backend makes the copy first
    return;
  }
  const f = path.join(root, url);
  if (!f.startsWith(root + path.sep) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { r.writeHead(404); r.end(); return; }
  const body = fs.readFileSync(f), ext = path.extname(f), sum = asked.get(host) || {};
  const c = sum[ext] || (sum[ext] = [0, 0]); c[0]++; c[1] += body.length; asked.set(host, sum);
  r.writeHead(200, { 'content-type': TYPE[ext] || 'application/octet-stream', 'cache-control': 'no-store' }); r.end(body);
});
await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
const port = srv.address().port;
// every run gets a site of its own: a fresh process, nothing compiled before (`x.localhost` is a site, and a secure context like tauri.localhost)
let turn = 0;
const site = (ui) => `${ui}-${++turn}`;

// ---- the page's backend
/** `n` games on top of the shape of a recorded one; above 3000 the rest are games of emulators. */
function library(rec, n) {
  const W = ['Shadow', 'Empire', 'Neon', 'Lost', 'Kingdom', 'Outer', 'Ведьмак', 'Final', 'Star', 'Dead', 'Iron', 'Harbor'];
  const SYS = ['PlayStation 2', 'GameCube', 'Super Nintendo', 'PSP', 'Mega Drive'], SRC = ['steam', 'steam', 'steam', 'epic', 'gog', 'ea', 'ubisoft'];
  const now = Math.floor(Date.now() / 1000), t = rec.games[0], list = [];
  for (let i = 0; i < n; i++) {
    const emu = i >= 3000, source = emu ? 'emulators' : SRC[i % SRC.length], a = i % 24;
    const g = { ...t, id: `${source}:${emu ? 'ps2.' : ''}${100000 + i}`, source, title: `${W[i % 12]} ${W[(i * 7 + 3) % 12]} ${i}`, rating: null, installed: emu || i % 3 !== 2, favorite: i % 97 === 0, hidden: false, status: null, collections: [],
      playtimeSecs: i % 5 ? (i * 977) % 400000 : 0, lastPlayed: i % 4 ? now - i * 5400 : null, addedAt: i % 50 === 7 ? now - (i % 20) * 86400 : null,
      cover: `/__art/240x360-${a}.png`, square: `/__art/300x300-${a}.png`, hero: emu ? null : `/__art/1280x720-${mode === 'art' ? i % 120 : a}.png`, heroes: [], logo: null, icon: null, exeHint: null };
    // the page takes http(s) addresses as they are
    for (const k of ['cover', 'square', 'hero']) if (g[k]) g[k] = 'http://ORIGIN' + g[k];
    if (emu) g.system = SYS[i % SYS.length]; else delete g.system;
    list.push(g);
  }
  return { ...rec, games: list, launchers: rec.launchers.map((l) => { const m = list.filter((g) => g.source === l.source); return { ...l, gameCount: m.length, installedCount: m.filter((g) => g.installed).length }; }) };
}
const STUB = (answers) => `(() => {
  const A = ${JSON.stringify(answers)}, IPC = ${+(opt.ipc || 0)}, REC = ${answers ? 'null' : '{}'}, P = window.__p = { calls: [], ready: 0, home: 0, rec: REC, intervals: new Map(), long: [] };
  const SPEED = ${mode === 'hour' ? +(opt.speed || 20) : 1}, si = SPEED > 1 ? ((f) => (g, ms, ...a) => f(g, ms >= 1000 ? ms / SPEED : ms, ...a))(window.setInterval) : window.setInterval, ci = window.clearInterval;
  if (SPEED > 1) {
    const D = Date, t0 = D.now(), st = window.setTimeout, now = () => t0 + (D.now() - t0) * SPEED;
    window.setTimeout = (g, ms, ...a) => st(g, ms >= 1000 ? ms / SPEED : ms, ...a);
    window.Date = class extends D { constructor(...a) { if (a.length) super(...a); else super(now()); } static now() { return now(); } };
  }
  window.setInterval = (f, ms, ...a) => { const id = si(f, ms, ...a); P.intervals.set(id, ms); return id; };
  window.clearInterval = (id) => { P.intervals.delete(id); ci(id); };
  new PerformanceObserver((l) => { for (const e of l.getEntries()) P.long.push(e.duration); }).observe({ type: 'longtask', buffered: true });
  const mock = (c, a) => import('/mock.js').then((m) => m.mockInvoke(c, a));
  const invoke = async (c, a) => {
    P.calls.push([c, performance.now()]);
    if (c === 'ui_log') { if (a.kind === 'ready') P.ready = performance.now(); else console.error(a.message); return null; }
    if (REC) { const r = await mock(c, a); REC[c] = JSON.stringify(r) ?? 'null'; return r; }
    if (c in A && IPC) await new Promise((r) => setTimeout(r, IPC));   // --ipc=<ms>: the way to the backend and back
    if (c in A) return JSON.parse(A[c].replaceAll('http://ORIGIN', location.origin));
    return mock(c, a);
  };
  window.__TAURI__ = { core: { invoke }, event: { listen: async () => () => {} } };
  const look = () => { if (document.querySelector('#home.active .tile')) requestAnimationFrame(() => { P.home = performance.now(); }); else requestAnimationFrame(look); };
  requestAnimationFrame(look);
  // the start before this one noted its first backdrop (preload.js)
  if (A) localStorage.setItem('hex.hero0', JSON.stringify({ url: location.origin + '/__art/1280x720-1.png', vw: innerWidth, vh: innerHeight, dpr: devicePixelRatio }));
  let quiet = 0;
  const still = () => { const now = performance.now(); if (P.home && document.querySelector('.bg-layer.in') && !document.getAnimations().some((a) => a.playState !== 'finished' && a.effect.target.closest('.screen, .bg') && !a.effect.target.closest('.ring, .ico'))) { quiet ||= now; if (now - quiet > 150) { P.still = quiet; return; } } else quiet = 0; requestAnimationFrame(still); };
  requestAnimationFrame(still);
})();`;

const errors = [];
let page = null, script = null;
async function open(ui, answers, throttle, hash = '') {
  if (script) await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: script });
  await page.send('Page.navigate', { url: 'about:blank' });
  script = (await page.send('Page.addScriptToEvaluateOnNewDocument', { source: STUB(answers) })).result.identifier;
  await page.send('Emulation.setCPUThrottlingRate', { rate: throttle });
  const host = site(ui);
  page.logs.length = 0;
  await page.send('Page.navigate', { url: `http://${host}.localhost:${port}/index.html${hash}` });
  for (let i = 0; i < 400; i++) { await page.sleep(100); if (await page.js('window.__p && __p.ready && __p.home').catch(() => 0)) break; }
  for (const l of page.logs) if (/error|exception/i.test(l)) errors.push(`${uis[ui][0]}: ${l.slice(0, 200)}`);
  return host;
}
const metrics = async () => Object.fromEntries((await page.send('Performance.getMetrics')).result.metrics.map((m) => [m.name, m.value]));

function table(rows, order) {
  const names = uis.map((u) => u[0]);
  console.log('| ' + ['what', ...names].join(' | ') + ' |\n|' + '---|'.repeat(names.length + 1));
  for (const k of order || Object.keys(rows[0][0])) {
    console.log(`| ${k} | ` + rows.map((r) => { const v = r.map((x) => x[k]); const f = (x) => (Math.abs(x) >= 100 ? Math.round(x) : +x.toFixed(1)); return Math.min(...v) === Math.max(...v) ? f(v[0]) : `${f(median(v))} (${f(Math.min(...v))}-${f(Math.max(...v))})`; }).join(' | ') + ' |');
  }
}

async function start(answers) {
  const rows = uis.map(() => []);
  for (let i = 0; i <= runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, host = await open(v, answers[v], cpu);
    await page.sleep(300);
    const m = await metrics(), p = await page.js('({ ready: __p.ready, home: __p.home, calls: __p.calls.length, fcp: performance.getEntriesByName("first-contentful-paint")[0]?.startTime || 0, long: __p.long.reduce((a, b) => a + b, 0) })'), f = asked.get(host);
    if (i) rows[v].push({ 'ready, ms': p.ready, 'first Home, ms': p.home, 'nothing moves any more, ms': await page.js('new Promise((ok) => { const l = () => (__p.still ? ok(__p.still) : setTimeout(l, 50)); l(); })'), 'first backdrop asked for': arts.filter(([h, a]) => h === host && a.endsWith('1280x720-1.png')).length, 'first paint, ms': p.fcp, 'script, ms': m.ScriptDuration * 1000, 'style, ms': m.RecalcStyleDuration * 1000, 'layout, ms': m.LayoutDuration * 1000, 'long tasks, ms': p.long,
      'scripts': f['.js'][0], 'scripts, KB': f['.js'][1] / 1024, 'styles': f['.css'][0], 'styles, KB': f['.css'][1] / 1024, 'backend calls': p.calls, 'nodes': m.Nodes, 'listeners': m.JSEventListeners, 'heap, MB': m.JSHeapUsedSize / 1048576 });
  }
  console.log(`start, ${games} games, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

const HOOK = `(() => { const F = window.__f = { t: [], on: false, last: 0 }; const l = (t) => { if (!F.on) return; if (F.last) F.t.push(t - F.last); F.last = t; requestAnimationFrame(l); }; F.go = () => { F.t = []; F.last = 0; F.on = true; requestAnimationFrame(l); }; F.end = () => { F.on = false; return F.t; };
  const s = window.__s = async () => { const m = await import('/js/state.js'); return m; }; })()`;
/** Holds a direction: `n` repeats of the key, 33 ms apart, like a pad held to one side. */
async function hold(key, n) { for (let i = 0; i < n; i++) { page.keyDown(key, i > 0); await page.sleep(33); } await page.keyUp(key); }
async function frames(fn) { await page.js('__f.go()'); await fn(); await page.sleep(350); return page.js('__f.end()'); }
/** Runs `act` in the page and waits for `sel`, to the end of the next frame. */
const opened = (act, sel) => page.js(`new Promise((ok) => { const t = performance.now(); let end = 0; (async () => { ${act} })(); const look = () => { const e = document.querySelector(${JSON.stringify(sel)}); if (e && !e.hidden) requestAnimationFrame(() => setTimeout(() => ok(performance.now() - t))); else if (performance.now() - t > 8000) ok(-1); else requestAnimationFrame(look); }; look(); })`);
const go = (patch) => page.js(`__s().then((m) => m.set(${JSON.stringify(patch)}))`);
const heap = async () => { await page.send('HeapProfiler.collectGarbage'); await page.sleep(200); await page.send('HeapProfiler.collectGarbage'); const m = await metrics(); return { nodes: m.Nodes, listeners: m.JSEventListeners, heap: m.JSHeapUsedSize / 1048576, intervals: await page.js('__p.intervals.size') }; };

/** The first and the second way to a screen, one move, and the library sent again. Dropped = frames of 60 Hz missing from the recording. */
async function screens(answers) {
  const rows = uis.map(() => []);
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {};
    await open(v, answers[v], cpu);
    await page.js(HOOK); await page.sleep(12000);   // the idle work after the start is over, slowed CPU included
    const idle = await heap();
    const way = async (name, act) => {
      const m0 = await metrics(), t = await frames(async () => { await act(); await page.sleep(1300); }), m1 = await metrics();
      r[name + ', dropped'] = t.reduce((n, x) => n + Math.max(0, Math.round(x / 16.67) - 1), 0); r[name + ', longest ms'] = Math.max(...t);
      r[name + ', work ms'] = (m1.TaskDuration - m0.TaskDuration) * 1000;
    };
    await way('one move', () => page.key('ArrowRight', 0));
    for (const n of ['1st', '2nd']) {
      await way('Store ' + n, () => go({ screen: 'store' })); await go({ screen: 'home' }); await page.sleep(1200);
      await way('Settings ' + n, () => go({ overlay: 'settings' })); await go({ overlay: null }); await page.sleep(1200);
    }
    await page.js(`(async () => { window.__lib = await window.__TAURI__.core.invoke('get_library'); })()`);
    await way('library sent again', () => page.js(`__s().then((m) => m.setLibrary(window.__lib))`));
    r['nodes at rest'] = idle.nodes; r['listeners at rest'] = idle.listeners; r['heap at rest, MB'] = idle.heap;
    rows[v].push(r);
  }
  console.log(`screens, ${games} games, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

async function load(answers) {
  const rows = uis.map(() => []);
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {};
    await open(v, answers[v], cpu);
    await page.js(HOOK); await page.sleep(6000);   // the idle work after the start is over
    const m0 = await metrics();
    const put = (name, t) => { r[name + ' p50, ms'] = at(t, 0.5); r[name + ' p95, ms'] = at(t, 0.95); r[name + ' max, ms'] = Math.max(...t); };
    await page.key('ArrowRight', 300);
    put('Home right', await frames(() => hold('ArrowRight', 60)));
    const m1 = await metrics();
    r['Home right, script ms'] = (m1.ScriptDuration - m0.ScriptDuration) * 1000; r['Home right, style ms'] = (m1.RecalcStyleDuration - m0.RecalcStyleDuration) * 1000;
    r['library opens, ms'] = await opened(`(await __s()).set({ screen: 'library' })`, '#library.active .grid .tile, #library.active .card, #library.active [data-id]');
    await page.sleep(700); await page.key('ArrowDown', 300);
    const m2 = await metrics();
    put('Library down', await frames(() => hold('ArrowDown', 60)));
    const m3 = await metrics();
    r['Library down, work per press ms'] = (m3.TaskDuration - m2.TaskDuration) * 1000 / 60;
    r['Library down, script ms'] = (m3.ScriptDuration - m2.ScriptDuration) * 1000; r['Library down, layout ms'] = (m3.LayoutDuration + m3.RecalcStyleDuration - m2.LayoutDuration - m2.RecalcStyleDuration) * 1000;
    r['filter opens, ms'] = await opened(`(await import('/js/libfilter.js')).openLibraryFilters()`, '.fsheet, .filtersheet, .fs-sheet, .sheet');
    await page.sleep(500); await page.key('Escape', 500);
    const step = async (name, act) => { const a = await metrics(), t = await frames(async () => { await act(); await page.sleep(500); }), b = await metrics(); r[name + ' longest frame, ms'] = Math.max(...t); r[name + ' script ms'] = (b.ScriptDuration - a.ScriptDuration) * 1000; };
    await step('order by name', () => go({ sort: 'name', libFocusId: null }));
    for (const [name, key] of [['letters down', 'PageDown'], ['letters up', 'PageUp']]) {
      const a = await metrics();
      put(name, await frames(() => hold(key, 20)));
      const b = await metrics(); r[name + ', work per press ms'] = (b.TaskDuration - a.TaskDuration) * 50;
    }
    await step('filter on', () => page.js("__s().then((m) => m.set({ libFilter: { ...m.state.libFilter, played: 'never' } }))"));
    r['filter, games left'] = await page.js("document.querySelector('#library .lcell')?.getAttribute('aria-setsize')");
    await step('filter off', () => page.js('__s().then((m) => m.set({ libFilter: m.NO_FILTER() }))'));
    await go({ screen: 'home' }); await page.sleep(800);
    r['search opens, ms'] = await opened(`(await __s()).set({ overlay: 'search' })`, '#search input');
    await page.sleep(700);
    {
      const a = await metrics(), t = await frames(async () => { for (const c of 'dark souls') { await page.js(`(() => { const i = document.querySelector('#search input'); i.value += ${JSON.stringify(c)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`); await page.sleep(90); } }), b = await metrics();
      put('typing', t); r['typing, work per letter ms'] = (b.TaskDuration - a.TaskDuration) * 100;
    }
    await go({ overlay: null }); await page.sleep(700);
    r['settings open, ms'] = await opened(`(await __s()).set({ overlay: 'settings' })`, '#settings .srow, #settings .st-row, #settings button');
    await page.sleep(700); await go({ overlay: null }); await page.sleep(700);
    r['game page opens, ms'] = await opened(`const m = await __s(); m.set({ screen: 'page' })`, '#page.active h1, #page.active .title, #page.active .play, #page.active button');
    await page.sleep(500); await page.key('Escape', 500);
    rows[v].push(r);
  }
  console.log(`load, ${games} games, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
  if (+opt.minutes) await soak(answers);
}

/** Moves around for some minutes and prints what stays behind. */
async function soak(answers) {
  for (let v = 0; v < uis.length; v++) {
    await open(v, answers[v], 1); await page.js(HOOK); await page.sleep(6000);
    const minutes = +(opt.minutes || 60), end = Date.now() + minutes * 60000 / (mode === 'hour' ? +(opt.speed || 20) : 1); let n = 0;
    console.log(`\n${uis[v][0]}: moving around for ${minutes} min${mode === 'hour' ? ' of its clock' : ''}`);
    const say = async () => { const h = await heap(); console.log(`  round ${String(n).padStart(3)}  nodes ${h.nodes}  listeners ${h.listeners}  heap ${h.heap.toFixed(1)} MB  intervals ${h.intervals}`); };
    await say();
    while (Date.now() < end) {
      await hold('ArrowRight', 12); await hold('ArrowDown', 3); await hold('ArrowUp', 4);
      await page.key('Enter', 700); await page.key('Escape', 500);
      await go({ screen: 'library' }); await page.sleep(500); await hold('ArrowDown', 25);
      await page.js(`import('/js/libfilter.js').then((m) => m.openLibraryFilters())`); await page.sleep(500); await page.key('Escape', 400);
      for (const o of ['settings', 'stats', 'downloads', 'trophies']) { await go({ overlay: o }); await page.sleep(500); await page.key('Escape', 300); await go({ overlay: null }); }
      await go({ overlay: 'search' }); await page.sleep(400); for (const c of 'dark') await type(c); await page.sleep(500); await go({ overlay: null }); await page.sleep(300);
      await page.key('ContextMenu', 500); await page.key('Escape', 300);
      await go({ screen: 'store' }); await page.sleep(500); await go({ screen: 'home' }); await page.sleep(400);
      n++; if (n % Math.max(1, Math.round(+opt.every || 8)) === 0) await say();
    }
    await say();
  }
}

/** How each screen is opened: a patch of the state, or a function of js/open.js or of a view with its arguments (ID = an installed game). */
const SCREENS = { page: { screen: 'page' }, library: { screen: 'library' }, store: { screen: 'store' }, storepage: null, search: { overlay: 'search' }, settings: { overlay: 'settings' }, downloads: { overlay: 'downloads' }, friends: { overlay: 'friends' }, media: { overlay: 'media' },
  stats: ['open', 'openStats'], whatplay: ['open', 'openWhatPlay'], trophies: ['open', 'openTrophies'], arrange: ['open', 'openArrange'], padtest: ['open', 'openPadTest'], edges: ['open', 'openEdges'], storage: ['open', 'openStorage'], folderscan: ['views/folderscan', 'openFolderScan'], copies: ['views/copies', 'openCopies'],
  manage: ['open', 'openManage', 'ID'], gametro: ['open', 'openGameTrophies', 'ID'], gamehelp: ['open', 'openGameHelp', 'ID'], patchnotes: ['open', 'openPatchNotes', 'ID'], artpick: ['open', 'openArtPick', 'ID'], artedit: ['views/artedit', 'openArtEdit', 'ID'], saves: ['views/saves', 'openSaves', 'ID'], mods: ['views/mods', 'openMods', 'ID'], gamescreen: ['views/gamescreen', 'openGameScreen', 'ID'],
  filters: ['libfilter', 'openLibraryFilters'], system: ['parts/couch', 'openCouch'] };
async function leaks(answers) {
  const times = +(opt.times || 20), only = opt.only && opt.only.split(',');
  for (let v = 0; v < uis.length; v++) {
    await open(v, answers[v], 1); await page.js(HOOK); await page.sleep(8000);
    console.log(`\n${uis[v][0]}: every screen ${times} times; growth from the third to the last time\n\n| screen | nodes | listeners | heap, MB | intervals |\n|---|---|---|---|---|`);
    const first = await heap();
    for (const [name, how] of Object.entries(SCREENS)) {
      if (!how || only && !only.includes(name)) continue;
      const act = Array.isArray(how) ? `import('/js/${how[0]}.js').then(async (m) => m[${JSON.stringify(how[1])}](${how[2] ? "(await __s()).state.games.find((g) => g.installed).id" : ''}))` : `__s().then((m) => m.set(${JSON.stringify(how)}))`;
      let a = null, seen = 0;
      for (let i = 1; i <= times; i++) {
        await page.js(act + '.then(() => 0)'); await page.sleep(i < 3 ? 900 : 350);
        if (await page.js(`__s().then((m) => m.state.overlay === ${JSON.stringify(name)} || m.state.screen === ${JSON.stringify(name)} || !!document.querySelector('.fsheet.shown, .couch-open'))`)) seen++;
        for (let k = 0; k < 3 && !await page.js("__s().then((m) => !m.state.overlay && m.state.screen === 'home' && !document.querySelector('.fsheet.shown, .couch-open'))"); k++) await page.key('Escape', 120);
        await go({ overlay: null, screen: 'home' }); await page.sleep(150);
        if (i === 3) a = await heap();
      }
      const b = await heap();
      console.log(`| ${name}${seen < times ? ` (seen ${seen}x)` : ''} | ${b.nodes - a.nodes} | ${b.listeners - a.listeners} | ${(b.heap - a.heap).toFixed(2)} | ${b.intervals - a.intervals} |`);
    }
    const last = await heap();
    console.log(`| from the start to the end | ${first.nodes} -> ${last.nodes} | ${first.listeners} -> ${last.listeners} | ${first.heap.toFixed(1)} -> ${last.heap.toFixed(1)} | ${first.intervals} -> ${last.intervals} |`);
  }
}

/** The answers of one game come at once, as from the disk: what is measured is the page, not the waiting. */
async function info(answers) {
  const rows = uis.map(() => []), asks = ['get_game_details', 'get_game_reviews', 'get_game_news', 'game_sessions', 'media_game', 'get_trophies', 'get_trophy_pins', 'game_note', 'get_pcgw'];
  for (let v = 0; v < uis.length; v++) {
    await open(v, null, 1);
    answers[v] = { ...answers[v], ...await page.js(`(async () => { const { mockInvoke } = await import('/mock.js'), id = JSON.parse(__p.rec.get_library).games.find((g) => g.source === 'steam' && g.installed).id, r = {}; for (const c of ${JSON.stringify(asks)}) r[c] = JSON.stringify(await mockInvoke(c, { id, lang: 'russian' })) ?? 'null'; return r; })()`) };
  }
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {};
    await open(v, answers[v], cpu);
    await page.js(HOOK); await page.sleep(6000);
    for (const [name, nr] of [['lately', 14], ['a month ago', 601]]) {   // 5400 s apart
      const id = await page.js(`__s().then((m) => m.state.games.filter((g) => g.source === 'steam' && g.lastPlayed && +g.id.split(':')[1] >= 100000 + ${nr})[0].id)`);
      r[name + ': page, ms'] = await opened(`(await __s()).set({ screen: 'page', pageId: '${id}' })`, '#page.active .play');
      await page.sleep(1500);
      const m0 = await metrics();
      r[name + ': second screen, ms'] = await opened(`document.querySelector('#page .peek').click()`, '#page.det .psect.about .pshort');
      const t = await frames(() => page.sleep(1200)), m1 = await metrics();
      r[name + ': longest frame, ms'] = Math.max(...t); r[name + ': script, ms'] = (m1.ScriptDuration - m0.ScriptDuration) * 1000; r[name + ': layout and style, ms'] = (m1.LayoutDuration + m1.RecalcStyleDuration - m0.LayoutDuration - m0.RecalcStyleDuration) * 1000;
      r[name + ': own section'] = await page.js("document.querySelectorAll('.psect.left .pcard').length");
      await go({ screen: 'home' }); await page.sleep(900);
    }
    rows[v].push(r);
  }
  console.log(`info, ${games} games, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

async function gallery(answers) {
  const rows = uis.map(() => []);
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {};
    await open(v, answers[v], cpu, '#home&media10k');
    await page.js(HOOK); await page.sleep(6000);
    const m0 = await metrics();
    r['gallery opens, ms'] = await opened(`(await __s()).set({ overlay: 'media' })`, '#media .mcell');
    r['opens, script ms'] = ((await metrics()).ScriptDuration - m0.ScriptDuration) * 1000;
    await page.sleep(1500); await page.key('ArrowDown', 300);
    const t = await frames(() => hold('ArrowDown', 60));
    r['held down p50, ms'] = at(t, 0.5); r['held down p95, ms'] = at(t, 0.95); r['held down max, ms'] = Math.max(...t); r.tiles = await page.js("document.querySelectorAll('#media .mcell').length");
    rows[v].push(r);
  }
  console.log(`gallery, 10000 files, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

/** Single steps on Home with the caches on: from the focus to the new backdrop, there and back. */
async function art(answers) {
  const rows = uis.map(() => []);
  await page.send('Network.setCacheDisabled', { cacheDisabled: false });
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {}, host = await open(v, answers[v], cpu);
    r['first backdrop still, ms after Home'] = await page.js(`new Promise((ok) => { const look = () => { const l = document.querySelector('.bg-layer.in'); if (l && !l.getAnimations({ subtree: true }).length) ok(performance.now() - __p.home); else requestAnimationFrame(look); }; look(); })`);
    await page.js(`(async () => { const m = await import('/js/state.js'), W = window.__w = { at: 0, took: [] }; m.subscribe((k) => { if (k.has('focusId')) W.at = performance.now(); });
      new MutationObserver((l) => { for (const x of l) for (const n of x.addedNodes) if (n.matches?.('.bg-layer') && W.at) { W.took.push(performance.now() - W.at); W.at = 0; } }).observe(document.querySelector('.bg'), { childList: true }); })()`);
    await page.sleep(9000);
    const all = arts.filter(([h]) => h === host).map(([, a]) => a);
    r['pictures asked for after the start'] = all.length; r['of them again'] = all.length - new Set(all).size;
    for (const [name, key] of [['there', 'ArrowRight'], ['back', 'ArrowLeft']]) {
      await page.js('__w.took = []; __w.at = 0');
      for (let k = 0; k < 14; k++) await page.key(key, 700);
      const t = await page.js('__w.took');
      r[name + ': focus to backdrop p50, ms'] = median(t); r[name + ': p95, ms'] = at(t, 0.95); r[name + ': shown of 14'] = t.length;
    }
    rows[v].push(r);
  }
  console.log(`backdrop, ${games} games, a picture takes ${opt.delay || 120} ms, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

/** The distance between two readings of the pad while the page works, and the short presses that fall in between. `readings` are those of input.js,
 *  `timer` is what a timer of 8 ms beside them would have seen: where only the first is far apart the page waits for a frame, where both are a script runs. */
async function taps(answers) {
  const LEN = [30, 45, 60, 80], sum = uis.map(() => ({})), late = uis.map(() => ({}));
  const PAD = `(async () => {
    const bs = Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })), T = window.__t = { on: false, read: [], tick: [], frames: [], downs: [], got: 0 };
    const pad = { id: 'taps (STANDARD GAMEPAD)', index: 0, connected: true, mapping: 'standard', axes: [0, 0, 0, 0], buttons: bs, timestamp: 0 };
    const down = (now) => { let on = -1; for (const d of T.downs) if (now >= d[0] && now < d[0] + d[1]) { on = d[2]; d[3] = 1; } return on; };
    navigator.getGamepads = () => { const now = performance.now(), i = down(now); if (T.on) T.read.push(now); for (let b = 0; b < 17; b++) bs[b].pressed = b === i; return [pad]; };
    T.press = (b, ms = 90) => T.downs.push([performance.now() + 5, ms, b, 0]);
    setInterval(() => { if (T.on) T.tick.push(performance.now()); }, 8);
    new PerformanceObserver((l) => { for (const e of l.getEntries()) if (T.on) T.frames.push([e.startTime, e.duration, e.scripts.map((x) => [x.sourceURL.split('/').slice(3).join('/') + ' ' + x.sourceFunctionName + ' < ' + x.invoker.replace(/http.*?\\/js/, ''), x.duration, x.forcedStyleAndLayoutDuration])]); }).observe({ type: 'long-animation-frame' });
    const m = await import('/js/state.js');
    // commands of the taps end here and are counted: they must not change what is measured
    T.catch = (yes) => m.set({ opening: yes ? () => { T.got++; } : null });
    T.set = m.set; T.state = m.state;
    window.dispatchEvent(new Event('gamepadconnected'));
  })()`;
  const WAYS = [
    ['at rest on Home', () => null],
    ['game page opens', () => page.js('__t.set({ screen: "page", pageId: __t.state.games.find((g) => g.installed).id })')],
    ['library, first art', () => page.js('__t.set({ screen: "library" })')],
    ['library again', () => page.js('__t.set({ screen: "library" })')],
    ['Store opens', () => page.js('__t.set({ screen: "store" })')],
    ['Settings open', () => page.js('__t.set({ overlay: "settings" })'), () => page.js('__t.set({ overlay: null })')],
    ['back from a game', () => page.js('__t.set({ running: {} })')],
  ];
  const share = (gaps, len) => { const all = gaps.reduce((a, b) => a + b, 0); return all ? 100 * gaps.reduce((a, g) => a + Math.max(0, g - len), 0) / all : 0; };
  const span = +(opt.span || 1400);
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u;
    await open(v, answers[v], cpu); await page.send('Emulation.setFocusEmulationEnabled', { enabled: !opt.unfocused }); await page.js(PAD); await page.sleep(cpu > 1 ? 9000 : 6000);
    for (const [name, act, back] of WAYS) {
      if (name === 'back from a game') { await page.js('__t.set({ running: { [__t.state.games[0].id]: "running" } })'); await page.sleep(2500); }
      const r = sum[v][name] ||= { read: [], tick: [], taps: LEN.map(() => [0, 0]), sent: 0, got: 0, frames: [] };
      await page.js('__t.press(13, 60)'); await page.sleep(150); await page.js('__t.press(12, 60)'); await page.sleep(250);   // the hands are on the pad
      await page.js('__t.catch(true), __t.downs.length = 0, Object.assign(__t, { on: true, read: [], tick: [], frames: [], got: 0, at: performance.now() }), 0');
      await act();
      // taps of each length in turn, 60 to 120 ms apart
      const n = await page.js(`(() => { const t0 = performance.now() + 10; let t = t0, k = ${i}, n = 0;
        while (t < t0 + ${span - 200}) { const ms = ${JSON.stringify(LEN)}[k++ % 4]; __t.downs.push([t, ms, 13, 0]); n++; t += ms + 60 + Math.random() * 60; } return n; })()`);
      await page.sleep(span);
      const d = await page.js('({ read: __t.read, tick: __t.tick, frames: __t.frames, got: __t.got, at: __t.at, end: performance.now(), taps: __t.downs.map((d) => [d[1], d[3]]) })');
      await page.js('__t.on = false, __t.catch(false), 0');
      const gaps = (l) => [d.at, ...l, d.end].slice(1).map((x, j, a) => x - (j ? a[j - 1] : d.at));
      r.read.push(...gaps(d.read)); r.tick.push(...gaps(d.tick)); r.sent += n; r.got += d.got; r.frames.push(...d.frames);
      for (const [ms, seen] of d.taps) { const c = r.taps[LEN.indexOf(ms)]; c[0]++; if (!seen) c[1]++; }
      for (const f of d.frames) for (const [s, ms] of f[2]) if (ms >= 25) { const w = late[v][name + ': ' + s] ||= []; w.push(ms); }
      await page.js('__t.downs.length = 0'); if (back) await back(); else await page.js('__t.set({ screen: "home" })');
      await page.sleep(1200);
    }
  }
  const f1 = (x) => x.toFixed(1);
  console.log(`taps, ${games} games, CPU / ${cpu}, ${runs} rounds; "lost" is the share of presses at any moment that no reading would see, worked out from the gaps\n`);
  for (let v = 0; v < uis.length; v++) {
    console.log(`${uis[v][0]}\n| way | readings p50 / p95 / longest, ms | 8 ms timer p95 / longest | lost at ${LEN.join(' / ')} ms, % | with the timer too, % | taps lost of sent, ${LEN.join(' / ')} | sent, counted |\n|---|---|---|---|---|---|---|`);
    for (const [name, r] of Object.entries(sum[v])) console.log(`| ${name} | ${f1(at(r.read, 0.5))} / ${f1(at(r.read, 0.95))} / ${f1(Math.max(...r.read))} | ${f1(at(r.tick, 0.95))} / ${f1(Math.max(...r.tick))} | ${LEN.map((l) => f1(share(r.read, l))).join(' / ')} | ${LEN.map((l) => f1(share(r.tick, l))).join(' / ')} | ${r.taps.map((t) => t[1] + ' of ' + t[0]).join(' / ')} | ${r.sent}, ${r.got} |`);
    console.log('\nscripts of 25 ms and more:');
    for (const [s, l] of Object.entries(late[v]).sort((a, b) => Math.max(...b[1]) - Math.max(...a[1])).slice(0, 14)) console.log(`  ${f1(median(l))} ms (longest ${f1(Math.max(...l))}, ${l.length}x)  ${s}`);
    console.log('');
  }
}

/** Hours of use in minutes: walks through every screen, each time with other games, other words and other shop pages. Prints what is there after each, and what the page still does at rest, beside a game and minimised. */
async function walks(answers) {
  const most = +(opt.walks || 10), asks = ['get_game_details', 'get_game_reviews', 'get_game_news', 'game_sessions', 'media_game', 'get_trophies', 'get_trophy_pins', 'game_note', 'get_pcgw'];
  for (let v = 0; v < uis.length; v++) {
    await open(v, null, 1);
    answers[v] = { ...answers[v], ...await page.js(`(async () => { const { mockInvoke } = await import('/mock.js'), id = JSON.parse(__p.rec.get_library).games.find((g) => g.source === 'steam' && g.installed).id, r = {}; for (const c of ${JSON.stringify(asks)}) r[c] = JSON.stringify(await mockInvoke(c, { id, lang: 'russian' })) ?? 'null'; return r; })()`) };
  }
  const words = ['dark', 'neon', 'star 1', 'ведьмак', 'iron', 'lost', 'harbor', 'outer', 'final 7', 'shadow', 'kingdom', 'empire'];
  const layers = { n: 0, mb: 0 };
  page.on('LayerTree.layerTreeDidChange', (p) => { const l = (p.layers || []).filter((x) => x.drawsContent); layers.n = l.length; layers.mb = l.reduce((a, x) => a + x.width * x.height * 4, 0) / 1048576; });
  for (let v = 0; v < uis.length; v++) {
    await open(v, answers[v], 1); await page.js(HOOK); await page.send('Network.disable'); await page.send('LayerTree.disable'); await page.send('LayerTree.enable');   // DevTools keeps every answer it records
    await page.js(`(() => { const c = window.__c = { raf: 0, timeout: 0 }; const r = window.requestAnimationFrame, s = window.setTimeout; window.requestAnimationFrame = (f) => { c.raf++; return r(f); }; window.setTimeout = (f, ms, ...a) => { c.timeout++; return s(f, ms, ...a); }; })()`);
    await page.sleep(9000);
    console.log(`\n${uis[v][0]}: ${games} games, ${most} walks\n\n| after | nodes | of them in the page | listeners | intervals | heap, MB | renderer, private MB | pictures in the page, MB decoded | layers | their MB |\n|---|---|---|---|---|---|---|---|---|---|`);
    const say = async (name) => {
      const hp = await heap(), p = await page.js(`(() => { const n = document.getElementsByTagName('*').length, seen = new Map(); for (const i of document.images) if (i.complete && i.naturalWidth) seen.set(i.currentSrc, i.naturalWidth * i.naturalHeight * 4); return [n, seen.size, [...seen.values()].reduce((a, b) => a + b, 0) / 1048576]; })()`);
      console.log(`| ${name} | ${hp.nodes} | ${p[0]} | ${hp.listeners} | ${hp.intervals} | ${hp.heap.toFixed(1)} | ${renderer()} | ${p[1]}, ${p[2].toFixed(0)} | ${layers.n} | ${layers.mb.toFixed(0)} |`);
      return hp;
    };
    /** What still happens in `s` seconds without an input. */
    const rest = async (name, s = 20) => {
      const c0 = await page.js('({ ...__c, calls: __p.calls.length })'), m0 = await metrics();
      await page.sleep(s * 1000);
      const m1 = await metrics(), c1 = await page.js('({ ...__c, calls: __p.calls.length, vis: document.visibilityState, quiet: document.documentElement.classList.contains("quiet"), intervals: [...__p.intervals.values()], anim: document.getAnimations().filter((a) => a.playState === "running").map((a) => (a.animationName || a.id || "script") + " @ " + (a.effect.target?.className || a.effect.target?.id || a.effect.target?.tagName)), calls2: __p.calls.slice(' + c0.calls + ').map((x) => x[0]) })');
      console.log(`  ${name}: ${s} s, page ${c1.vis}${c1.quiet ? ', quiet' : ''}: work ${((m1.TaskDuration - m0.TaskDuration) * 1000 / s).toFixed(1)} ms/s (script ${((m1.ScriptDuration - m0.ScriptDuration) * 1000 / s).toFixed(1)}, style ${((m1.RecalcStyleDuration - m0.RecalcStyleDuration) * 1000 / s).toFixed(1)}, layout ${((m1.LayoutDuration - m0.LayoutDuration) * 1000 / s).toFixed(1)}), frames asked ${c1.raf - c0.raf}, timers set ${c1.timeout - c0.timeout}, intervals [${c1.intervals}], questions [${c1.calls2}], running [${[...new Set(c1.anim)].join('; ')}]`);
    };
    await say('the start'); await rest('Home at rest');
    const openIt = (how, id) => page.js((Array.isArray(how) ? `import('/js/${how[0]}.js').then((m) => m[${JSON.stringify(how[1])}](${how[2] ? JSON.stringify(id) : ''}))` : `__s().then((m) => m.set(${JSON.stringify(how)}))`) + '.then(() => 0)');
    const home = async () => { for (let k = 0; k < 4 && !await page.js("__s().then((m) => !m.state.overlay && m.state.screen === 'home' && !document.querySelector('.fsheet.shown, .couch-open'))"); k++) await page.key('Escape', 100); await go({ overlay: null, screen: 'home' }); await page.sleep(120); };
    const ids = await page.js("__s().then((m) => m.state.games.filter((g) => g.installed && g.source === 'steam').map((g) => g.id))");
    let k = 0;
    for (let i = 1; i <= +(opt.pages || 0); i++) {   // --pages=300: one game after the other
      await go({ screen: 'page', pageId: ids[k++ % ids.length], pageFrom: 'home' }); await page.sleep(130); await page.js("document.querySelector('#page .peek')?.click()"); await page.sleep(130); await go({ screen: 'home' }); await page.sleep(60);
      if (i % 100 === 0) await say(`${i} game pages`);
    }
    for (let w = 1; w <= most; w++) {
      const id = ids[k++ % ids.length];
      await hold('ArrowRight', 8); await page.sleep(500);
      for (let i = 0; i < 6; i++) { await go({ screen: 'page', pageId: ids[k++ % ids.length], pageFrom: 'home' }); await page.sleep(450); await page.js("document.querySelector('#page .peek')?.click()"); await page.sleep(450); await home(); }
      await go({ screen: 'library' }); await page.sleep(400); await hold('ArrowDown', 30); await page.sleep(200); await home();
      for (const tab of ['wishlist', 'free', 'deals', 'catalog']) { await go({ screen: 'store', storeTab: tab }); await page.sleep(500); }
      const keys = await page.js("import('/js/catalog.js').then(async (m) => { m.openGrid({ tags: [19] }); await new Promise((r) => setTimeout(r, 900)); for (let i = 0; i < 4; i++) { m.loadMore(); await new Promise((r) => setTimeout(r, 400)); } return m.cat.items.map((i) => i.key); })");
      for (let i = 0; i < 4 && keys.length; i++) { await go({ screen: 'storepage', storePageKey: keys[(k + i) % keys.length], storePageTitle: null, storeFrom: 'store' }); await page.sleep(600); await go({ screen: 'store' }); await page.sleep(150); }
      await page.js("import('/js/catalog.js').then((m) => m.backToFront())"); await home();
      await go({ overlay: 'search' }); await page.sleep(400);
      for (let i = 0; i < 3; i++) { await page.js(`(() => { const i = document.querySelector('#search input'); i.value = ${JSON.stringify(words[(w * 3 + i) % words.length])}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`); await page.sleep(300); }
      await home();
      for (const p of ['screen', 'accounts', 'start', 'sound', 'pad', 'profiles', 'phone', 'extras', 'signins', 'mcp']) { await go({ overlay: 'settings', settingsPage: p }); await page.sleep(250); await go({ overlay: null }); await page.sleep(60); }
      for (const [name, how] of Object.entries(SCREENS)) if (how && !['page', 'library', 'store', 'search', 'settings'].includes(name)) { await openIt(how, id); await page.sleep(350); await home(); }
      await page.js(`(async () => { const l = await window.__TAURI__.core.invoke('get_library'); l.games[${w}].playtimeSecs++; (await __s()).setLibrary(l); })()`); await page.sleep(400);   // a game was played: the library comes anew
      if ([1, 2, 3, 5, 10].includes(w) || w === most) await say(`walk ${w}`);
    }
    await page.sleep(8000); await say('8 s later'); await rest('Home at rest');
    await page.js("__s().then((m) => m.set({ running: { [m.state.games.find((g) => g.installed).id]: 'running' } })); Object.defineProperty(document, 'hasFocus', { value: () => false, configurable: true }); window.dispatchEvent(new Event('blur'))");
    await page.sleep(2500); await rest('beside a game'); await say('beside a game');
    await page.js("__s().then((m) => m.set({ running: {} })); delete document.hasFocus; window.dispatchEvent(new Event('focus'))");
    await page.sleep(1000);
    const win = (await page.send('Browser.getWindowForTarget')).result?.windowId;
    await page.send('Browser.setWindowBounds', { windowId: win, bounds: { windowState: 'minimized' } });
    await page.sleep(2500); await rest('minimised', 40); await say('minimised');
    await page.send('Browser.setWindowBounds', { windowId: win, bounds: { windowState: 'normal' } });
    await page.sleep(1000);
  }
}

/** Private memory of the page's process. */
function renderer() {
  try { return execFileSync('powershell', ['-NoProfile', '-Command', `(Get-CimInstance Win32_Process -Filter 'ParentProcessId=${page.pid}' | Where-Object { $_.CommandLine -match '--type=renderer' } | ForEach-Object { [math]::Round((Get-Process -Id $_.ProcessId).PrivateMemorySize64 / 1MB) }) | Sort-Object -Descending | Select-Object -First 1`], { encoding: 'utf8', windowsHide: true }).trim(); } catch { return '?'; }
}

/** Ways through the UI, each from Home at rest: [before, what is measured]. Used by `ways` and `trace`. */
const onPage = async () => { await page.key('ArrowRight', 1500); await page.js("__s().then((m) => m.set({ screen: 'page', pageId: m.state.focusId }))"); await page.sleep(1500); };
const WAYS = {
  'Home, single steps': [() => page.key('ArrowRight', 1500), async () => { for (let i = 0; i < 6; i++) await page.key('ArrowRight', 900); }],
  'Home, held': [() => page.key('ArrowRight', 1500), () => hold('ArrowRight', 30)],
  'Library opens': [null, async () => { await go({ screen: 'library' }); await page.sleep(1200); }],
  'Library, held down': [async () => { await go({ screen: 'library' }); await page.sleep(1200); await page.key('ArrowDown', 500); }, () => hold('ArrowDown', 60)],
  'Library, held right': [async () => { await go({ screen: 'library' }); await page.sleep(1200); await page.key('ArrowDown', 500); }, () => hold('ArrowRight', 60)],
  'Library, wheel': [async () => { await go({ screen: 'library' }); await page.sleep(1200); }, async () => { for (let i = 0; i < 60; i++) { page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: width / 2, y: height * 0.6, deltaX: 0, deltaY: 120 }); await page.sleep(33); } }],
  'Library, back': [async () => { await go({ screen: 'library' }); await page.sleep(1200); await page.key('ArrowDown', 500); }, () => page.key('Escape', 1200)],
  'game page opens': [() => page.key('ArrowRight', 1500), async () => { await page.js("__s().then((m) => m.set({ screen: 'page', pageId: m.state.focusId }))"); await page.sleep(1500); }],
  'its info opens': [onPage, () => page.key('ArrowDown', 1500)],
  'info, held down': [async () => { await onPage(); await page.key('ArrowDown', 1500); }, () => hold('ArrowDown', 30)],
  'game page, back': [onPage, () => page.key('Escape', 1200)],
  'menu of a game': [() => page.key('ArrowRight', 1500), async () => { await page.key('ContextMenu', 700); for (let i = 0; i < 4; i++) await page.key('ArrowDown', 120); await page.key('Escape', 700); }],
  'Start opens': [null, async () => { await go({ overlay: 'settings' }); await page.sleep(1200); }],
  'Start, held down': [async () => { await go({ overlay: 'settings' }); await page.sleep(1200); }, () => hold('ArrowDown', 30)],
  'Start, back': [async () => { await go({ overlay: 'settings' }); await page.sleep(1200); }, () => page.key('Escape', 1200)],
  'Store opens': [null, async () => { await go({ screen: 'store' }); await page.sleep(1800); }],
  'Store, held down': [async () => { await go({ screen: 'store' }); await page.sleep(2500); await page.key('ArrowDown', 500); }, () => hold('ArrowDown', 40)],
  'Store, back': [async () => { await go({ screen: 'store' }); await page.sleep(2500); }, () => page.key('Escape', 1200)],
  'search opens': [null, async () => { await go({ overlay: 'search' }); await page.sleep(1000); }],
  'search, typing': [async () => { await go({ overlay: 'search' }); await page.sleep(1200); }, async () => { for (const c of 'dark star') { await type(c); await page.sleep(140); } await page.sleep(500); }],
};
const type = (c) => page.js(`(() => { const i = document.querySelector('#search input'); i.value += ${JSON.stringify(c)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const chosen = () => Object.entries(WAYS).filter(([n]) => !opt.only || opt.only.split(',').some((x) => n.toLowerCase().includes(x.toLowerCase())));
const atHome = async () => {
  for (let k = 0; k < 4 && !await page.js("__s().then((m) => !m.state.overlay && m.state.screen === 'home' && !document.querySelector('#menu:not([hidden])'))"); k++) await page.key('Escape', 150);
  await page.js("__s().then((m) => m.set({ overlay: null, screen: 'home', libFocusId: null, focusId: m.homeGames()[0].id }))"); await page.sleep(1500);
};

/** Every way in numbers. A new page for every round. The work is CPU time of the main thread, as if it were not slowed: other load on the PC hardly moves it, as it does the frames. */
async function ways(answers) {
  await page.send('Performance.disable'); await page.send('Performance.enable', { timeDomain: 'threadTicks' });
  const rows = uis.map(() => []);
  for (let i = 0; i < runs; i++) for (let u = 0; u < uis.length; u++) {
    const v = i % 2 ? uis.length - 1 - u : u, r = {};
    await open(v, answers[v], cpu); await page.js(HOOK); await page.sleep(9000);
    for (const [name, [before, act]] of chosen()) {
      await atHome(); if (before) await before();
      await page.js('__p.long.length = 0');
      const a = await metrics(), t = await frames(act), b = await metrics();
      r[name + ': CPU, ms'] = (b.TaskDuration - a.TaskDuration) * 1000;
      r[name + ': frames p95, ms'] = at(t, 0.95); r[name + ': style and layout, ms'] = (b.RecalcStyleDuration + b.LayoutDuration - a.RecalcStyleDuration - a.LayoutDuration) * 1000; r[name + ': longest, ms'] = Math.max(...t);
      r[name + ': late frames'] = t.reduce((n, x) => n + Math.max(0, Math.round(x / 16.67) - 1), 0);
      r[name + ': tasks over 50 ms'] = await page.js('__p.long.length');
    }
    rows[v].push(r);
  }
  console.log(`ways, ${games} games, ${width}x${height}, CPU / ${cpu}, median of ${runs} (min-max)\n`);
  table(rows);
}

/** Where the time of the main thread goes on each of these ways: events, functions, who forces a layout, the longest tasks. */
async function trace(answers) {
  for (let v = 0; v < uis.length; v++) {
    await open(v, answers[v], cpu); await page.js(HOOK); await page.sleep(9000);
    for (const [name, [before, act]] of chosen()) {
      await atHome(); if (before) await before();
      const events = [], off = page.on('Tracing.dataCollected', (p) => { for (const e of p.value) events.push(e); });
      await page.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'disabled-by-default-devtools.timeline.stack', 'toplevel', '__metadata'] } });
      await page.send('Profiler.enable'); await page.send('Profiler.setSamplingInterval', { interval: 500 }); await page.send('Profiler.start');
      await page.sleep(300);
      const t = await frames(act);
      const prof = (await page.send('Profiler.stop')).result.profile;
      await page.send('Profiler.disable');
      await new Promise((ok) => { const o = page.on('Tracing.tracingComplete', () => { o(); ok(); }); page.send('Tracing.end'); }); off();
      if (opt.out) fs.writeFileSync(path.join(opt.out, `${uis[v][0]}-${name.replace(/\W+/g, '-')}.json`), JSON.stringify({ traceEvents: events }));
      report(`${uis[v][0]}: ${name}`, events, prof, t);
    }
  }
}
const odd = (e) => e.inside.has('Receive mojo message');   // the orders of this tool
function report(title, events, prof, t) {
  const count = new Map(), by = new Map(), forced = new Map(), tasks = [], open = [], self = new Map(), native = new Map();
  for (const e of events) if (['UpdateLayoutTree', 'Layout', 'FunctionCall'].includes(e.name)) { const k = e.pid + ':' + e.tid; count.set(k, (count.get(k) || 0) + 1); }
  const key = [...count].sort((a, b) => b[1] - a[1])[0]?.[0], list = events.filter((e) => e.ph === 'X' && e.pid + ':' + e.tid === key).sort((a, b) => a.ts - b.ts || (b.dur || 0) - (a.dur || 0));
  const add = (m, k, x) => m.set(k, (m.get(k) || 0) + x);
  for (const e of list) {
    e.dur ||= 0; e.self = e.dur;
    while (open.length && open.at(-1).ts + open.at(-1).dur <= e.ts) open.pop();
    if (open.length) open.at(-1).self -= e.dur; else { e.inside = new Map(); tasks.push(e); }
    e.task = open[0] || e;
    if ((e.name === 'Layout' || e.name === 'UpdateLayoutTree') && open.some((o) => ['FunctionCall', 'EvaluateScript', 'RunMicrotasks'].includes(o.name))) {
      const f = (e.args.beginData?.stackTrace || []).slice(0, 3).map((x) => `${x.functionName || '?'}@${x.url.split('/').pop()}:${x.lineNumber}`).join(' < ') || '?', c = forced.get(f) || [0, 0];
      c[0]++; c[1] += e.dur; forced.set(f, c);
    }
    open.push(e);
  }
  for (const e of list) { add(e.task.inside, e.name, e.self / 1000); }
  for (const e of list) if (!odd(e.task)) add(by, e.name, e.self / 1000);
  const styles = list.filter((e) => e.name === 'UpdateLayoutTree'), layouts = list.filter((e) => e.name === 'Layout');
  const nodes = new Map(prof.nodes.map((n) => [n.id, n.callFrame]));
  prof.samples.forEach((id, i) => { const f = nodes.get(id), ms = prof.timeDeltas[i] / 1000; if (f.url) add(self, `${f.functionName || '(anonymous)'}@${f.url.split('/').pop()}:${f.lineNumber + 1}`, ms); else if (!/^\((idle|program|root)/.test(f.functionName)) add(native, f.functionName, ms); });
  const top = (m, n) => [...m].sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, x]) => `${k} ${x.toFixed(0)}`).join(', ');
  console.log(`\n### ${title}\nframes: p50 ${at(t, 0.5).toFixed(0)}, p95 ${at(t, 0.95).toFixed(0)}, longest ${Math.max(...t).toFixed(0)} ms; work ${tasks.filter((e) => !odd(e)).reduce((n, e) => n + e.dur / 1000, 0).toFixed(0)} ms, tasks over 50 ms: ${tasks.filter((e) => e.dur > 50000 && !odd(e)).length}`);
  console.log(`time in: ${top(by, 14)}\nstyle ${styles.length}x for ${styles.reduce((n, e) => n + (e.args.elementCount || 0), 0)} elements, layout ${layouts.length}x for ${layouts.reduce((n, e) => n + (e.args.beginData?.dirtyObjects || 0), 0)} objects\nfunctions: ${top(self, 16)}\nbuilt in: ${top(native, 8)}`);
  for (const [f, [n, us]] of [...forced].sort((a, b) => b[1][1] - a[1][1]).slice(0, 7)) console.log(`forced ${n}x ${(us / 1000).toFixed(0)} ms: ${f}`);
  for (const e of tasks.filter((e) => !odd(e)).sort((a, b) => b.dur - a.dur).slice(0, 3)) console.log(`task of ${(e.dur / 1000).toFixed(0)} ms: ${top(e.inside, 7)}`);
}

let code = 0;
try {
  page = await launch({ browser: 'edge', width, height, args: ['--hide-scrollbars'] });
  await page.send('Performance.enable'); await page.send('Network.enable'); await page.send('Network.setCacheDisabled', { cacheDisabled: true });
  const answers = [];
  for (let v = 0; v < uis.length; v++) {
    await open(v, null, 1); await page.sleep(6000);
    const rec = await page.js('__p.rec');
    rec.get_settings = JSON.stringify({ ...JSON.parse(rec.get_settings), language: 'ru', rescanOnStart: false, onboarded: true, setupDone: true });
    rec.get_library = JSON.stringify(library(JSON.parse(rec.get_library), games));
    rec.refresh = 'null';   // the scan at the start found nothing new; the mock would answer with its own few games
    answers.push(rec);
  }
  errors.length = 0;
  await ({ load, screens, hour: soak, walks, leaks, gallery, info, art, ways, trace, taps }[mode] || start)(answers);
  if (errors.length) { console.log('\nerrors of the page:\n' + [...new Set(errors)].slice(0, 10).join('\n')); code = 1; }
} finally { page?.close(); srv.close(); }
setTimeout(() => process.exit(code), 2500);
