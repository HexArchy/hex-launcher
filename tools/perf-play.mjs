// From Play to the launch screen in numbers, on the page of a Steam game: the mock UI in a headless Edge, every call to the backend made as slow as asked.
//
//   node tools/perf-play.mjs [--ui=<dir>] [--base=<other ui dir>] [--runs=5] [--only=again,window]
//
// "sign": the press until something on the page changes. "screen": until the launch screen is there. In milliseconds, the median of the runs.
// With --base both folders take turns, so that other load on the PC meets both. Compare the numbers of one call only. TEMP decides where the
// browser profile goes. Nothing is started: the page has no backend but the mock.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch } from './site/cdp.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const opt = Object.fromEntries(process.argv.slice(2).map((a) => { const [k, v = '1'] = a.replace(/^--/, '').split(/=(.*)/s); return [k, v]; }));
const uis = [['new', path.resolve(opt.ui || path.join(here, '../crates/hex-app/ui'))]];
if (opt.base) uis.unshift(['base', path.resolve(opt.base)]);
const runs = +(opt.runs || 5), only = opt.only ? opt.only.split(',') : null;
const median = (a) => { const s = [...a].sort((x, y) => x - y); return s.length % 2 ? s[s.length >> 1] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2; };

/** `all`: every call takes so long; `slow`: one of them does. `over`: the game has just closed, its end is told so many ms later. `win`: the
 *  window is no full screen yet. `other`: a game whose picture is not on the screen. */
const CASES = {
  quick: { say: 'answers at once', all: 0 },
  usual: { say: '50 ms per call', all: 50 },
  busy: { say: '500 ms per call', all: 500 },
  saves: { say: 'saves_ready 3 s', all: 50, slow: ['saves_ready', 3000] },
  again: { say: 'again 1 s after the game', all: 50, over: 7000 },
  window: { say: 'window, not full screen', all: 50, win: true },
  other: { say: 'window, picture not shown', all: 50, win: true, other: true },
};

const TYPE = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp', '.woff2': 'font/woff2', '.json': 'application/json' };
// stands before the mock: waits as long as the case says, and plays the part of the tracker
const WRAP = `export * from './mock.js?real';
import { mockInvoke as real } from './mock.js?real';
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export async function mockInvoke(cmd, args) {
  const p = window.__p;
  if (!p) return real(cmd, args);
  p.calls.push([cmd, Math.round(performance.now() - p.t0)]);
  await wait(p.slow && p.slow[0] === cmd ? p.slow[1] : p.all);
  if (cmd === 'stage_begin' && p.win) { window.__grow(''); await new Promise((r) => { addEventListener('resize', r, { once: true }); }); }
  if (cmd === 'game_end_now' && p.over) { p.over(); return true; }
  return real(cmd, args);
}`;
const srv = http.createServer((q, r) => {
  const url = new URL(q.url, 'http://x'), root = uis[+q.headers.host.split('.')[0].slice(1)]?.[1] || uis[0][1];
  const file = path.join(root, decodeURIComponent(url.pathname === '/' ? '/index.html' : url.pathname));
  if (url.pathname === '/mock.js' && !url.search) { r.writeHead(200, { 'content-type': TYPE['.js'], 'cache-control': 'no-store' }); r.end(WRAP); return; }
  if (!file.startsWith(root + path.sep) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { r.writeHead(404); r.end(); return; }
  r.writeHead(200, { 'content-type': TYPE[path.extname(file)] || 'application/octet-stream', 'cache-control': 'no-store', 'access-control-allow-origin': '*' });
  r.end(fs.readFileSync(file));
});
await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
const port = srv.address().port;

/* eslint-disable no-undef -- runs in the page */
async function press(c) {
  const { state, set } = await import('/js/state.js'), { play } = await import('/js/actions.js');
  const shown = state.pageId || state.focusId, g = c.other ? state.games.find((x) => x.installed && x.source === 'steam' && x.id !== shown && !x.hidden) : state.games.find((x) => x.id === shown);
  const p = window.__p = { all: c.all, slow: c.slow, win: c.win, calls: [], t0: 0 };
  // a page that fills the screen is what the app usually is
  if (!c.win) set({ fullscreen: true });
  if (c.over) {
    set({ running: { ...state.running, [g.id]: 'closing' } });
    p.over = () => { p.over = null; const r = { ...state.running }; delete r[g.id]; set({ running: r }); };
    setTimeout(() => p.over && p.over(), c.over);
  }
  await new Promise((r) => { setTimeout(r, 300); });
  const btn = document.querySelector('.screen.active .play'), at = {};
  const seen = (k) => { at[k] ??= performance.now() - p.t0; };
  const mo = new MutationObserver(() => {
    seen('sign');
    if (document.getElementById('stage')) seen('screen');
  });
  mo.observe(document.body, { childList: true });
  mo.observe(btn, { childList: true, subtree: true, attributes: true });
  p.t0 = performance.now();
  if (c.other) play(g.id); else btn.click();
  for (let i = 0; i < 700 && !('screen' in at); i++) await new Promise((r) => { setTimeout(r, 20); });
  mo.disconnect();
  return { ...at, id: g.id, calls: p.calls };
}
/* eslint-enable no-undef */

// a port nobody listens on: with a fixed one a second run would steer the browser of the first
const free = await new Promise((ok) => { const s = http.createServer().listen(0, '127.0.0.1', () => { const n = s.address().port; s.close(() => ok(n)); }); });
const b = await launch({ port: free, width: 1920, height: 1080, browser: 'edge' });
const size = (w, h) => b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, screenWidth: 1920, screenHeight: 1080, deviceScaleFactor: 1, mobile: false });
await b.send('Runtime.addBinding', { name: '__grow' });
b.on('Runtime.bindingCalled', () => size(1920, 1080));
const got = {};
let failed = false;
try {
  for (let run = 0; run < runs; run++) for (const [name, c] of Object.entries(CASES)) {
    if (only && !only.includes(name)) continue;
    for (let u = 0; u < uis.length; u++) {
      await size(...(c.win ? [1280, 720] : [1920, 1080]));
      await b.go('about:blank', 0);
      await b.go(`http://u${u}.localhost:${port}/#page/steam:578080`, 1500);
      const r = await b.js(`(${press})(${JSON.stringify(c)})`);
      if (opt.verbose && !run) console.log(uis[u][0], name, JSON.stringify(r));
      const list = ((got[name] ||= {})[uis[u][0]] ||= []);
      list.push([r.sign ?? NaN, r.screen ?? NaN]);
    }
  }
} catch (e) { console.error(e); failed = true; } finally { b.close(); srv.close(); }
const mid = (l, i) => { const v = l.map((x) => x[i]).filter(Number.isFinite); return v.length === l.length ? String(Math.round(median(v))) : 'never'; };
console.log('case'.padEnd(28) + uis.map(([n]) => `${n}: sign`.padStart(12) + 'screen'.padStart(9)).join(''));
for (const [name, r] of Object.entries(got)) console.log(CASES[name].say.padEnd(28) + uis.map(([n]) => (mid(r[n] || [], 0)).padStart(12) + mid(r[n] || [], 1).padStart(9)).join(''));
const errors = b.logs.filter((l) => /^\[(exception|error)\]/.test(l));
if (errors.length) console.log('errors on the page:\n' + [...new Set(errors)].slice(0, 5).join('\n'));
setTimeout(() => process.exit(failed ? 1 : 0), 2000);
