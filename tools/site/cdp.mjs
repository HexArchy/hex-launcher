// Development helpers for the public site (tools/build-site.ps1 builds it): a static file server for the built site and a
// headless Chrome (or Edge) driven over the DevTools protocol (screenshots, frame captures, the hero video). Node 22+ (global
// WebSocket and fetch). Nothing here ships with the site or the launcher.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif', '.ico': 'image/x-icon',
  '.woff2': 'font/woff2', '.woff': 'font/woff', '.ttf': 'font/ttf', '.otf': 'font/otf', '.json': 'application/json', '.wasm': 'application/wasm',
  '.mp4': 'video/mp4', '.webm': 'video/webm', '.mp3': 'audio/mpeg', '.ogg': 'audio/ogg', '.flac': 'audio/flac', '.wav': 'audio/wav', '.txt': 'text/plain; charset=utf-8',
  '.xml': 'application/xml', '.webmanifest': 'application/manifest+json',
};

/** Serves `root` under `/<base>/` (like GitHub Pages serves the project site under /hex-launcher/), on a free port unless one is given: `srv.address().port`. */
export function serve(root, { port = 0, base = '/hex-launcher/' } = {}) {
  const top = path.resolve(root);
  const lag = +process.env.HEX_LAG || 0;   // HEX_LAG=<ms>: every file answers this much later, as on a busy CI runner
  const answer = (q, r) => {
    let p;
    try { p = decodeURIComponent(q.url.split('?')[0]); } catch { r.statusCode = 400; r.end(); return; }
    if (!p.startsWith(base)) { r.statusCode = 302; r.setHeader('location', base); r.end(); return; }
    p = p.slice(base.length - 1);
    let f = path.join(top, p);
    if (f !== top && !f.startsWith(top + path.sep)) { r.statusCode = 403; r.end(); return; }
    if (fs.existsSync(f) && fs.statSync(f).isDirectory()) f = path.join(f, 'index.html');
    if (!fs.existsSync(f)) { r.statusCode = 404; const nf = path.join(top, '404.html'); if (fs.existsSync(nf)) { r.setHeader('content-type', MIME['.html']); fs.createReadStream(nf).pipe(r); } else r.end(); return; }
    const st = fs.statSync(f);
    r.setHeader('content-type', MIME[path.extname(f).toLowerCase()] || 'application/octet-stream');
    r.setHeader('content-length', st.size);
    r.setHeader('cache-control', 'no-cache');
    fs.createReadStream(f).pipe(r);
  };
  const srv = http.createServer(lag ? (q, r) => setTimeout(answer, lag, q, r) : answer);
  return new Promise((ok, no) => srv.once('error', no).listen(port, '127.0.0.1', () => ok(srv)));
}

export const BROWSERS = {
  edge: 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  chrome: 'C:/Program Files/Google/Chrome/Application/chrome.exe',
};

/** Is the browser that answers on this port the process started here? Somebody else's may have been there first, and steering that one spoils their run. */
async function isOurs(port, pid) {
  const ws = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl);
  try {
    const m = await new Promise((ok, no) => { ws.onerror = no; ws.onopen = () => ws.send('{"id":1,"method":"SystemInfo.getProcessInfo"}'); ws.onmessage = (e) => ok(JSON.parse(e.data)); });
    return m.result.processInfo.some((x) => x.type === 'browser' && x.id === pid);
  } finally { ws.close(); }
}

/** Starts a headless browser with its own throw-away profile and connects to its first page. It takes a free port unless one is given, and only ever talks to the browser started here. */
export async function launch({ port = 0, width = 1920, height = 1080, scale = 1, browser = 'chrome', mobile = false, args = [] } = {}) {
  const prof = fs.mkdtempSync(path.join(os.tmpdir(), 'hexsite-prof-'));
  // Away from Windows: HEX_BROWSER is the path of a Chrome or Edge to start instead, HEX_UA the user agent to give (the UI takes its wording from the system it names)
  const agent = process.env.HEX_UA && !args.some((a) => a.startsWith('--user-agent=')) ? ['--user-agent=' + process.env.HEX_UA] : [];
  const ch = spawn(process.env.HEX_BROWSER || BROWSERS[browser] || browser, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${prof}`, '--no-first-run', '--no-default-browser-check',
    // a clean throw-away browser: no sign-in, no sync, no extensions (Edge otherwise signs in with the Windows account and syncs them)
    '--disable-sync', '--disable-extensions', '--disable-component-extensions-with-background-pages', '--disable-background-networking', '--disable-features=msImplicitSignin,msEdgeSync,EdgeFirstRunExperience',
    '--hide-scrollbars', '--autoplay-policy=no-user-gesture-required', '--mute-audio', '--enable-gpu-rasterization', '--ignore-gpu-blocklist', `--window-size=${width},${height}`, ...agent, ...args, 'about:blank'], { stdio: 'ignore', windowsHide: true });   // never a window on the desktop
  let failed = null, t = null;
  ch.once('error', (e) => { failed = e; });
  for (let i = 0; i < 80 && !t && !failed; i++) {
    try {
      const at = port || +fs.readFileSync(path.join(prof, 'DevToolsActivePort'), 'utf8').split('\n')[0];   // without a port the browser takes a free one and writes it there
      if (port && !await isOurs(port, ch.pid)) failed = new Error(`port ${port} belongs to another browser`);
      else t = (await (await fetch(`http://127.0.0.1:${at}/json/list`)).json()).find((x) => x.type === 'page');
    } catch { /* not up yet */ }
    if (!t && !failed) await new Promise((r) => setTimeout(r, 250));
  }
  if (!t) { ch.kill(); throw failed || new Error('the browser did not start'); }
  const ws = new WebSocket(t.webSocketDebuggerUrl);
  await new Promise((r) => { ws.onopen = r; });
  let id = 0;
  const pend = new Map();
  const handlers = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && pend.has(m.id)) { pend.get(m.id)(m); pend.delete(m.id); }
    else if (m.method && handlers.has(m.method)) handlers.get(m.method).forEach((fn) => fn(m.params));
  };
  const send = (method, params = {}) => new Promise((res) => { const i = ++id; pend.set(i, res); ws.send(JSON.stringify({ id: i, method, params })); });
  const on = (method, fn) => { if (!handlers.has(method)) handlers.set(method, new Set()); handlers.get(method).add(fn); return () => handlers.get(method).delete(fn); };
  await send('Page.enable');
  await send('Runtime.enable');
  const logs = [];
  on('Runtime.consoleAPICalled', (p) => logs.push(`[${p.type}] ` + p.args.map((a) => a.value ?? a.description ?? '').join(' ')));
  on('Runtime.exceptionThrown', (p) => logs.push('[exception] ' + (p.exceptionDetails.exception?.description || p.exceptionDetails.text)));
  // scripts and styles that are on their way: a screen of the launcher that opens for the first time asks for its module (ui/js/lazy.js)
  const loading = new Map();
  let loads = 0, loadedAt = 0;
  on('Network.requestWillBeSent', (p) => { if (p.type === 'Script' || p.type === 'Stylesheet') { loading.set(p.requestId, p.request.url); loads++; loadedAt = Date.now(); } });
  const loaded = (p) => { if (loading.delete(p.requestId)) loadedAt = Date.now(); };
  on('Network.loadingFinished', loaded);
  on('Network.loadingFailed', loaded);
  on('Page.frameNavigated', (p) => { if (!p.frame.parentId) loading.clear(); });   // what the page before still had on its way is never answered
  await send('Network.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile });
  if (mobile) await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  // HEX_SLOW=<n>: the page runs n times slower, as on a busy CI runner (to find waits that are too short)
  if (+process.env.HEX_SLOW > 1) await send('Emulation.setCPUThrottlingRate', { rate: +process.env.HEX_SLOW });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const js = async (expr) => {
    const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true });
    if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails).slice(0, 600));
    return r.result?.result?.value;
  };
  const go = async (url, settle = 1500) => {
    await send('Page.navigate', { url });
    for (let i = 0; i < 60; i++) { await sleep(150); if (await js('document.readyState').catch(() => '') === 'complete') break; }
    await sleep(settle);
  };
  /** Until no script or style has been on its way for a moment: one module asks for the next. */
  const idle = async (quiet = 200) => {
    for (const end = Date.now() + 30000; loading.size || Date.now() - loadedAt < quiet;) {
      if (Date.now() > end) throw new Error('the files of the page never finished loading: ' + [...loading.values()].slice(0, 3).join(' '));
      await sleep(25);
    }
  };
  /** Opens a page of the launcher's UI and waits until it has started (js/guard.js), then `settle` ms for what a design-time route
   *  does on timers of its own (js/hashstate.js), then for the files that asked for. */
  const boot = async (url, settle) => {
    await go(url, 0);
    for (const end = Date.now() + 30000; !await js('window.__hexIsReady === true').catch(() => false);) {
      if (Date.now() > end) throw new Error('the interface did not start');
      await sleep(50);
    }
    await sleep(settle);
    await idle();
  };
  const VK = { ArrowRight: 39, ArrowLeft: 37, ArrowUp: 38, ArrowDown: 40, Enter: 13, Escape: 27, Tab: 9, Space: 32, ' ': 32, Backspace: 8 };
  const keyDown = (name, autoRepeat = false) => send('Input.dispatchKeyEvent', { type: 'rawKeyDown', autoRepeat, key: name, code: name === ' ' ? 'Space' : name, windowsVirtualKeyCode: VK[name] || name.toUpperCase().charCodeAt(0), nativeVirtualKeyCode: VK[name] || 0 });
  const keyUp = (name) => send('Input.dispatchKeyEvent', { type: 'keyUp', key: name, code: name === ' ' ? 'Space' : name, windowsVirtualKeyCode: VK[name] || name.toUpperCase().charCodeAt(0), nativeVirtualKeyCode: VK[name] || 0 });
  const key = async (name, wait = 400, hold = 60) => { await keyDown(name); await sleep(hold); await keyUp(name); await sleep(wait); };
  const click = async (x, y, wait = 300) => {
    await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
    await sleep(wait);
  };
  const shot = async (file, { clip, format = 'png', quality } = {}) => {
    const p = { format };
    if (quality) p.quality = quality;
    if (clip) p.clip = { ...clip, scale: 1 };
    const r = await send('Page.captureScreenshot', p);
    if (!r.result) throw new Error('capture failed: ' + JSON.stringify(r.error));
    if (file) fs.writeFileSync(file, Buffer.from(r.result.data, 'base64'));
    return r.result.data;
  };
  const close = () => { try { ws.close(); } catch { /* gone */ } try { ch.kill(); } catch { /* gone */ } setTimeout(() => { try { fs.rmSync(prof, { recursive: true, force: true }); } catch { /* locked */ } }, 1500); };
  return { send, on, js, go, boot, idle, loads: () => loads, key, keyDown, keyUp, click, shot, sleep, close, logs, pid: ch.pid };
}
