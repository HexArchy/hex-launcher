// Addon sandbox frame. Served by the hexaddon:// protocol inside <iframe sandbox="allow-scripts"> (opaque origin: no cookies, no storage, no
// access to the launcher page, no Tauri IPC; the response CSP also forbids every network request). The addon's own code runs one level
// deeper, in a Worker made from a blob, so a busy loop in it can never freeze the launcher: the host just drops the frame.
//
// This file only relays messages between the host page (parent) and the worker. The worker side (`workerMain`) defines the `hex` object.
'use strict';

function workerMain(boot) {
  const post = self.postMessage.bind(self);
  const handlers = new Map();
  const pending = new Map();
  const listeners = new Map();   // event name -> Set of functions
  let seq = 0;
  const HOST_METHODS = ['home.section', 'game.action', 'library.games', 'tile.activate', 'provider.library', 'provider.launch', 'provider.art', 'provider.storeData',
    'game.panel', 'store.data', 'metadata.get', 'launch.before', 'launch.after', 'command.run', 'task.run',
    'store.library', 'store.launch', 'store.install', 'store.update', 'store.uninstall', 'store.pause', 'store.resume', 'store.cancel', 'store.move', 'store.downloads'];
  /** The names that begin like the wrong one, or all of them. */
  const meant = (name, all) => { const s = String(name), near = all.filter((x) => s.startsWith(x) || x.startsWith(s) || x.split('.')[0] === s.split('.')[0]); return "'" + (near.length ? near : all).join("', '") + "'"; };
  let lang = 'en';   // the UI language, as the host last told it (every invoke carries it)

  const call = (method, params) => new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject, method });
    try { post({ t: 'call', id, method, params: params === undefined ? {} : params }); }
    catch (e) { pending.delete(id); reject(Object.assign(new Error('hex.' + method + ': only plain data can be sent (' + e.message + ')'), { code: 'bad_params', method })); }
  });

  // A position in the blob is a position in this file plus the addon's script: say it in lines of the addon's own file.
  const place = (text) => String(text).replace(/(?:blob:)?[^\s()@]*[0-9a-f-]{36}:(\d+)(:\d+)?/g, (all, line, col) => (+line > boot.offset ? boot.file + ':' + (line - boot.offset) + (col || '') : 'hex'));
  const explain = (e) => {
    if (!e || typeof e !== 'object') return String(e);
    const at = e.stack ? place(e.stack).split('\n').find((l) => l.includes(boot.file + ':')) : '';
    return String(e.message || e) + (at ? ' (' + at.trim().replace(/^at /, '') + ')' : '');
  };
  const show = (v) => {
    if (typeof v === 'string') return v;
    if (v instanceof Error) return explain(v);
    try { const s = JSON.stringify(v); return s === undefined ? String(v) : s; } catch (e) { return String(v); }
  };
  let lines = 0, second = 0;
  // more than 200 lines a second are lost here: Hex keeps far fewer, and a talkative add-on must not look like a flood
  const quiet = () => { const s = Math.floor(Date.now() / 1000); if (s !== second) { second = s; lines = 0; } return ++lines > 200; };
  const write = (level) => (...args) => { if (boot.dev && !quiet()) call('log', { level, text: args.map(show).join(' ').slice(0, 600) }).catch(() => {}); };
  for (const [name, level] of [['log', 'info'], ['info', 'info'], ['debug', 'debug'], ['warn', 'warn'], ['error', 'error']]) {
    const old = console[name].bind(console), log = write(level);
    console[name] = (...args) => { old(...args); log(...args); };
  }

  // Network-ish globals are removed as a second layer; the real barrier is the CSP of the frame (connect-src 'none').
  for (const n of ['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource', 'importScripts', 'indexedDB', 'caches', 'BroadcastChannel', 'SharedWorker', 'Worker']) {
    try { Object.defineProperty(self, n, { value: undefined, configurable: false, writable: false }); } catch (e) { /* already fixed */ }
  }

  // What came with API 2 answers an API 1 add-on with the fix. (`hex.apiVersion` tells which one it runs under.)
  const since2 = (name, fn) => (boot.api >= 2 ? fn : () => { throw Object.assign(new Error('hex.' + name + ' needs API 2: write "apiVersion": 2 in hexaddon.json'), { code: 'api_version' }); });

  const hex = Object.freeze({
    apiVersion: boot.api,
    /** hex.on('home.section', async ({ section }) => ({ items: [...] })): handlers for what the host asks. */
    on(name, fn) {
      if (!HOST_METHODS.includes(name)) throw new Error("hex.on: there is no handler '" + name + (boot.events.includes(name) ? "', it is an event: use hex.events.on" : "'. There is " + meant(name, HOST_METHODS)));
      if (typeof fn !== 'function') throw new Error('hex.on: the second argument must be a function');
      handlers.set(name, fn);
    },
    /** hex.events.on('game.started', ({ game }) => ...): things that happen. Each name must be listed in contributes.events. */
    events: Object.freeze({
      on: since2('events.on', (name, fn) => {
        if (!boot.events.includes(name)) throw new Error('hex.events.on: ' + name + ' is not listed in "contributes.events" of hexaddon.json');
        if (typeof fn !== 'function') throw new Error('hex.events.on: the second argument must be a function');
        if (!listeners.has(name)) listeners.set(name, new Set());
        listeners.get(name).add(fn);
        return () => { listeners.get(name).delete(fn); };
      }),
    }),
    log: Object.freeze({ debug: since2('log.debug', write('debug')), info: since2('log.info', write('info')), warn: since2('log.warn', write('warn')), error: since2('log.error', write('error')) }),
    refresh: since2('refresh', () => call('refresh')),
    permissions: Object.freeze({
      list: since2('permissions.list', () => call('permissions.list')),
      has: since2('permissions.has', (name) => call('permissions.list').then((l) => l.includes(name))),
    }),
    info: () => call('host.info'),
    /** hex.i18n.t('key', { name: 'x' }): a text from the addon's own language files (contributes.locales), in the UI language. */
    i18n: Object.freeze({
      t: (key, vars) => call('i18n.t', { key, vars: vars || {}, lang }),
      get lang() { return lang; },
    }),
    storage: Object.freeze({
      get: (key, fallback) => call('storage.get', { key }).then((v) => (v === null && fallback !== undefined && boot.api >= 2 ? fallback : v)),
      set: (key, value) => call('storage.set', { key, value }),
      remove: (key) => call('storage.remove', { key }),
      keys: () => call('storage.keys'),
    }),
    settings: Object.freeze({ get: () => call('settings.get') }),
    toast: (text) => call('toast', { text }),
    notify: (title, body) => call('notify', { title, body }),
    games: Object.freeze({ list: () => call('games.list'), get: since2('games.get', (id) => call('games.get', { id })) }),
    net: Object.freeze({
      /** hex.net.fetch(url, { method, headers, body }) -> { status, ok, text, json() }. Only hosts declared as net:<host> permissions. */
      fetch: (url, opts) => call('net.fetch', Object.assign({ url }, opts || {})).then((r) => Object.freeze({ ...r, json: () => JSON.parse(r.text) })),
    }),
  });
  Object.defineProperty(self, 'hex', { value: hex, writable: false, configurable: false });

  self.addEventListener('message', async (e) => {
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.t === 'reply') {
      const p = pending.get(m.id);
      if (!p) return;
      pending.delete(m.id);
      if (m.ok) p.resolve(m.value);
      else { const err = new Error((m.error && m.error.message) || 'failed'); err.code = m.error && m.error.code; err.method = p.method; p.reject(err); }
    } else if (m.t === 'ping') {
      post({ t: 'pong' });   // a worker stuck in a loop cannot get here: the host's watchdog notices the silence
    } else if (m.t === 'invoke') {
      if (m.params && typeof m.params.lang === 'string' && m.params.lang.length <= 5) lang = m.params.lang;
      const fn = handlers.get(m.method);

      if (!fn) { post({ t: 'result', id: m.id, ok: false, error: 'no handler for ' + m.method + ": add hex.on('" + m.method + "', async (request) => ...)" }); return; }
      try { post({ t: 'result', id: m.id, ok: true, value: await fn(m.params || {}) }); }
      catch (err) { post({ t: 'result', id: m.id, ok: false, error: String((err && err.message) || err), where: explain(err) }); }
    } else if (m.t === 'event') {
      for (const fn of listeners.get(m.name) || []) Promise.resolve().then(() => fn(m.data)).catch((e) => write('error')('hex.events.on ' + m.name + ':', e));
    }
  });
  self.addEventListener('unhandledrejection', (e) => { write('error')('a promise failed and nobody caught it:', e.reason); });
  return explain;
}

(() => {
  const toHost = (m) => parent.postMessage(m, '*');
  let worker = null;

  // What a worker sends is relayed only while it stays reasonable. A flood would keep the launcher's page busy although the worker itself
  // still answers, so the watchdog would see nothing wrong.
  const MAX_PER_SECOND = 1000, MAX_ANSWER = 16 * 1024 * 1024;
  const KINDS = ['call', 'result', 'ready', 'pong', 'fatal'];
  let count = 0, since = 0;

  function stop(error) {
    worker.onmessage = worker.onerror = null;
    worker.terminate();
    toHost({ t: 'fatal', error });
  }
  function relay(d) {
    const now = Date.now();
    if (now - since >= 1000) { since = now; count = 0; }
    if (++count > MAX_PER_SECOND) return stop('more than ' + MAX_PER_SECOND + ' messages in one second');
    if (!d || typeof d !== 'object' || !KINDS.includes(d.t)) return;
    if (d.t === 'result' || d.t === 'call') {
      let size;
      try { size = (JSON.stringify(d) || '').length; } catch (e) { size = Infinity; }
      if (size > MAX_ANSWER) return stop('an answer larger than 16 MB, or not plain data');
    }
    toHost(d);
  }

  function start(m) {
    if (worker) return;
    const boot = { api: m.api || 1, events: m.events || [], file: m.file || 'main.js', dev: !!m.dev, offset: 0 };
    const main = workerMain.toString();
    // API 1 scripts run as they always did. From API 2 on the script may use `await` at the top level: "ready" waits for it.
    const open = boot.api >= 2 ? '(async () => { try {\n' : 'try {\n';
    const close = '\n} catch (e) { self.postMessage({ t: "fatal", error: __hexExplain(e) }); return_ }\nself.postMessage({ t: "ready" });\n';
    boot.offset = main.split('\n').length + 1;
    const src = 'const __hexExplain = (' + main + ')(' + JSON.stringify(boot) + ');\n' + open + m.code
      + (boot.api >= 2 ? close.replace('return_', 'return;') + '})();\n' : close.replace('return_', ''));
    try {
      worker = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
    } catch (e) { toHost({ t: 'fatal', error: 'could not start: ' + String((e && e.message) || e) }); return; }
    worker.onmessage = (ev) => relay(ev.data);
    const last = m.code.split('\n').length;
    worker.onerror = (ev) => {
      ev.preventDefault && ev.preventDefault();
      const line = (ev.lineno || 0) - boot.offset;
      // a brace that is open to the end is noticed only behind the script, in a line the file does not have
      const at = line > last ? ' (' + boot.file + ' ends inside something: a bracket, a brace or a quote is not closed)' : line > 0 ? ' (' + boot.file + ':' + line + ')' : '';
      toHost({ t: 'fatal', error: String(ev.message || 'script error') + at });
    };
  }

  window.addEventListener('message', (e) => {
    if (e.source !== parent) return;
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.t === 'boot' && typeof m.code === 'string') start(m);
    else if (worker && (m.t === 'reply' || m.t === 'invoke' || m.t === 'ping' || m.t === 'event')) worker.postMessage(m);
  });
  toHost({ t: 'frame' });
})();
