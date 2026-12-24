// Runs an add-on in the real sandbox runtime (crates/hex-app/ui/addon-runtime/frame.js) without a browser: the frame gets a small `window`,
// and its worker is a node worker thread with the few globals a web worker has. What a browser adds on top (the opaque origin, the CSP) is
// not tested here.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
import { Worker as Thread } from 'node:worker_threads';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const FRAME = fs.readFileSync(process.env.HEX_FRAME || path.join(ROOT, 'crates/hex-app/ui/addon-runtime/frame.js'), 'utf8');   // HEX_FRAME: `hex-addon test`

// one line, so that line numbers stay those of the frame's own script
const PRELUDE = `{ const { parentPort: p } = require('node:worker_threads'), proc = process; globalThis.self = globalThis; self.postMessage = (m) => p.postMessage(m);
  self.addEventListener = (n, fn) => { if (n === 'message') p.on('message', (data) => fn({ data })); else if (n === 'unhandledrejection') proc.on('unhandledRejection', (reason) => fn({ reason })); };
  delete globalThis.process; delete globalThis.require; for (const n of ['log', 'info', 'debug', 'warn', 'error']) console[n] = () => {}; } `.replace(/\n\s*/g, ' ');

class WebWorker {
  constructor(source) {
    this.thread = new Thread(PRELUDE + source, { eval: true });
    running.add(this.thread);
    this.thread.on('message', (data) => this.onmessage && this.onmessage({ data }));
    this.thread.on('error', (e) => this.onerror && this.onerror({ message: String(e.message), lineno: +((/^\S.*:(\d+)$/m.exec(String(e.stack || '')) || [])[1] || 0) }));   // a script that cannot be read has its line only there
  }
  postMessage(m) { this.thread.postMessage(m); }
  terminate() { this.thread.terminate(); }
}

const METHODS = {   // what the host's gate asks for, as in crates/hex-addons/src/perms.rs (tests/js/addonsdk.test.mjs compares the two)
  'storage.get': 'storage', 'storage.set': 'storage', 'storage.remove': 'storage', 'storage.keys': 'storage', notify: 'notifications', toast: 'notifications',
  'games.list': 'games.read', 'games.get': 'games.read', 'net.fetch': 'net:', 'settings.get': '', log: '', 'host.info': '', 'i18n.t': '', 'permissions.list': '', refresh: '',
};
export const GATE = METHODS;

const running = new Set();
/** Ends every worker: one left behind by a failed test would keep node waiting for ever. */
export const stopAll = () => { for (const t of running) t.terminate(); running.clear(); };

const DAY = 86400, NOW = Math.floor(Date.now() / 1000);
export const LIBRARY = [
  { id: 'steam:10', title: 'Ten', source: 'steam', installed: true, lastPlayed: NOW - 400 * DAY, playtimeSeconds: 100, favorite: false },
  { id: 'epic:two', title: 'Two', source: 'epic', installed: true, lastPlayed: NOW - DAY, playtimeSeconds: 9000, favorite: true },
  { id: 'gog:3', title: 'Three', source: 'gog', installed: false, lastPlayed: null, playtimeSeconds: 0, favorite: false },
];

/** Calls at once and calls per second, as in crates/hex-addons/src/ratelimit.rs (tests/js/addonsdk.test.mjs compares the two). */
export const RATES = { any: [40, 20], write: [20, 5], notify: [3, 0.1], net: [5, 0.5], refresh: [3, 0.1], text: [400, 100] };
function limiter() {
  const left = {};
  const take = (kind) => {
    const [most, perSec] = RATES[kind], b = (left[kind] = left[kind] || { n: most, at: Date.now() }), now = Date.now();
    b.n = Math.min(most, b.n + (now - b.at) / 1000 * perSec); b.at = now;
    return b.n >= 1 ? (b.n--, true) : false;
  };
  return (method) => method === 'log' || (method === 'i18n.t' ? take('text') : take('any')
    && take({ 'storage.set': 'write', 'storage.remove': 'write', notify: 'notify', toast: 'notify', 'net.fetch': 'net', refresh: 'refresh' }[method] || 'none'));
}
RATES.none = [Infinity, 0];

const inLang = (all, lang) => all[lang] || all[Object.keys(all).find((l) => l.slice(0, 2) === lang.slice(0, 2))] || {};

/** Boots a script. `manifest`: its hexaddon.json; `texts`: its language files, parsed; `lang`: the language of Hex; `limits`: refuse too many
 * calls like Hex; `web`: (url) -> { status, text } or null for "no answer", else every page is `{}`; `onLog`: gets each log line. */
export function sandbox(manifest, code, { texts = {}, dev = true, lang = 'ru', limits = false, web = () => ({ status: 200, text: '{}' }), onLog = () => {} } = {}) {
  const allow = limits ? limiter() : () => true;
  const hosts = (manifest.permissions || []).filter((p) => p.startsWith('net:')).map((p) => p.slice(4));
  const known = (h) => hosts.some((x) => (x.startsWith('*.') ? h.endsWith(x.slice(1)) : x === h));
  const calls = [], refused = [], logs = [], stored = new Map(), pending = new Map();
  const may = (p) => !p || (manifest.permissions || []).some((x) => (p.endsWith(':') ? x.startsWith(p) : x === p));
  let seq = 0, toFrame, up, down, pong, dead = null, worker = null;
  const ready = new Promise((ok, no) => { up = ok; down = no; });
  ready.catch(() => {});

  function answer(method, q) {
    if (!(method in METHODS)) throw { code: 'unknown_method', message: method };
    if (!may(METHODS[method])) throw { code: 'denied', message: 'permission ' + METHODS[method] + ' is not in "permissions" of hexaddon.json' };
    if (!allow(method)) throw { code: 'rate_limited', message: 'too many calls, slow down' };
    switch (method) {
      case 'storage.get': return stored.has(q.key) ? stored.get(q.key) : null;
      case 'storage.set': stored.set(q.key, q.value); return true;
      case 'storage.remove': return stored.delete(q.key);
      case 'storage.keys': return [...stored.keys()];
      case 'games.list': return LIBRARY.map((g) => (may('games.activity') ? g : { id: g.id, title: g.title, source: g.source, installed: g.installed }));
      case 'games.get': return LIBRARY.find((g) => g.id === q.id) || null;
      case 'settings.get': return Object.fromEntries(((manifest.contributes || {}).settings || []).map((f) => [f.key, f.default ?? { toggle: false, number: f.min || 0, text: '', choice: f.options && f.options[0].value }[f.type]]));
      case 'log': logs.push(q); onLog(q); return true;
      case 'host.info': return { apiVersion: manifest.apiVersion, hostApiVersion: 2, version: manifest.version };
      case 'i18n.t': return (inLang(texts, q.lang)[q.key] || (texts.en || {})[q.key] || (Object.values(texts).find((x) => x[q.key]) || {})[q.key] || q.key).replace(/\{(\w+)\}/g, (all, k) => q.vars[k] ?? all);
      case 'permissions.list': return manifest.permissions || [];
      case 'net.fetch': {
        const u = URL.canParse(q.url) ? new URL(q.url) : null;
        if (!u || u.protocol !== 'https:' || !known(u.hostname)) throw { code: 'net_denied', message: (u ? u.hostname : 'the url') + ' is not covered by a net: permission' };
        const a = web(q.url);
        if (!a) throw { code: 'failed', message: 'no answer' };
        return { status: a.status, ok: a.status >= 200 && a.status < 300, text: a.text, truncated: false };
      }
      default: return true;
    }
  }

  const page = {
    postMessage(m) {
      if (m.t === 'frame') toFrame({ t: 'boot', code, api: manifest.apiVersion, events: (manifest.contributes || {}).events || [], dev, file: manifest.entry });
      else if (m.t === 'ready') up();
      else if (m.t === 'pong') { if (pong) pong(true); }
      else if (m.t === 'fatal') { dead = m.error; down(new Error(m.error)); for (const p of pending.values()) p.no(new Error(m.error)); }
      else if (m.t === 'call') {
        calls.push(m.method);
        let r;
        try { r = { ok: true, value: answer(m.method, m.params) }; } catch (e) { refused.push(m.method + ': ' + e.message); r = { ok: false, error: { code: e.code || 'failed', message: String(e.message) } }; }
        toFrame({ t: 'reply', id: m.id, ...r });
      } else if (m.t === 'result') {
        const p = pending.get(m.id);
        pending.delete(m.id);
        if (p && m.ok) p.ok(m.value); else if (p) p.no(new Error(m.error));
      }
    },
  };
  const w = { addEventListener: (name, fn) => { if (name === 'message') toFrame = (data) => queueMicrotask(() => fn({ source: page, data: structuredClone(data) })); } };
  vm.runInNewContext(FRAME, {
    window: w, parent: page, Blob: class { constructor(parts) { this.source = parts.join(''); } }, URL: { createObjectURL: (b) => b.source },
    Worker: class extends WebWorker { constructor(src) { super(src); worker = this; } },
  });

  const within = (promise, ms, what) => {
    let timer;
    return Promise.race([promise, new Promise((_, no) => { timer = setTimeout(() => no(new Error(what + ': no answer in ' + ms + ' ms')), ms); })]).finally(() => clearTimeout(timer));
  };
  return {
    calls, refused, logs, stored,
    get dead() { return dead; },
    ready: () => within(ready, 6000, 'start'),
    invoke: (method, params = {}) => within(new Promise((ok, no) => { const id = ++seq; pending.set(id, { ok, no }); toFrame({ t: 'invoke', id, method, params: { lang, ...params } }); }), 5000, method),
    event: (name, data) => toFrame({ t: 'event', name, data }),
    ping: (ms = 1500) => within(new Promise((ok) => { pong = ok; toFrame({ t: 'ping' }); }), ms, 'ping'),
    stop: () => { if (worker) worker.terminate(); },
  };
}

/** An add-on's folder: its manifest, script and language files. */
export function folder(dir) {
  const read = (f) => fs.readFileSync(path.join(dir, f), 'utf8');
  const manifest = JSON.parse(read('hexaddon.json'));
  const texts = Object.fromEntries(Object.entries((manifest.contributes || {}).locales || {}).map(([k, f]) => [k, JSON.parse(read(f))]));
  return { dir, name: path.basename(dir), manifest, texts, code: manifest.entry ? read(manifest.entry) : null };
}

/** Every sample of the repository and the template of "New add-on…". */
export const samples = () => [...fs.readdirSync(path.join(ROOT, 'examples/addons')).map((d) => path.join(ROOT, 'examples/addons', d)), path.join(ROOT, 'sdk/template')]
  .filter((d) => fs.existsSync(path.join(d, 'hexaddon.json'))).map(folder);
