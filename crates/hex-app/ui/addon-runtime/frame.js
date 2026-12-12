// Addon sandbox frame. Served by the hexaddon:// protocol inside <iframe sandbox="allow-scripts"> (opaque origin: no cookies, no storage, no
// access to the launcher page, no Tauri IPC; the response CSP also forbids every network request). The addon's own code runs one level
// deeper, in a Worker made from a blob, so a busy loop in it can never freeze the launcher: the host just drops the frame.
//
// This file only relays messages between the host page (parent) and the worker. The worker side (`workerMain`) defines the `hex` object.
'use strict';

function workerMain() {
  const post = self.postMessage.bind(self);
  const handlers = new Map();
  const pending = new Map();
  let seq = 0;
  const HOST_METHODS = ['home.section', 'game.action', 'library.games', 'tile.activate', 'provider.library', 'provider.launch', 'provider.art', 'provider.storeData',
    'game.panel', 'store.data', 'metadata.get', 'launch.before', 'launch.after', 'command.run', 'task.run'];
  let lang = 'en';   // the UI language, as the host last told it (every invoke carries it)

  const call = (method, params) => new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject });
    post({ t: 'call', id, method, params: params === undefined ? {} : params });
  });

  // Network-ish globals are removed as a second layer; the real barrier is the CSP of the frame (connect-src 'none').
  for (const n of ['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource', 'importScripts', 'indexedDB', 'caches', 'BroadcastChannel', 'SharedWorker', 'Worker']) {
    try { Object.defineProperty(self, n, { value: undefined, configurable: false, writable: false }); } catch (e) { /* already fixed */ }
  }

  const hex = Object.freeze({
    apiVersion: 1,
    /** hex.on('home.section', async ({ section }) => ({ items: [...] })): handlers for what the host asks. */
    on(name, fn) {
      if (!HOST_METHODS.includes(name) || typeof fn !== 'function') throw new Error('hex.on: unknown handler ' + name);
      handlers.set(name, fn);
    },
    info: () => call('host.info'),
    /** hex.i18n.t('key', { name: 'x' }): a text from the addon's own language files (contributes.locales), in the UI language. */
    i18n: Object.freeze({
      t: (key, vars) => call('i18n.t', { key, vars: vars || {}, lang }),
      get lang() { return lang; },
    }),
    storage: Object.freeze({
      get: (key) => call('storage.get', { key }),
      set: (key, value) => call('storage.set', { key, value }),
      remove: (key) => call('storage.remove', { key }),
      keys: () => call('storage.keys'),
    }),
    settings: Object.freeze({ get: () => call('settings.get') }),
    toast: (text) => call('toast', { text }),
    notify: (title, body) => call('notify', { title, body }),
    games: Object.freeze({ list: () => call('games.list') }),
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
      else { const err = new Error((m.error && m.error.message) || 'failed'); err.code = m.error && m.error.code; p.reject(err); }
    } else if (m.t === 'ping') {
      post({ t: 'pong' });   // a worker stuck in a loop cannot get here: the host's watchdog notices the silence
    } else if (m.t === 'invoke') {
      if (m.params && typeof m.params.lang === 'string' && m.params.lang.length <= 5) lang = m.params.lang;
      const fn = handlers.get(m.method);

      if (!fn) { post({ t: 'result', id: m.id, ok: false, error: 'no handler for ' + m.method }); return; }
      try { post({ t: 'result', id: m.id, ok: true, value: await fn(m.params || {}) }); }
      catch (err) { post({ t: 'result', id: m.id, ok: false, error: String((err && err.message) || err) }); }
    }
  });
}

(() => {
  const toHost = (m) => parent.postMessage(m, '*');
  let worker = null;

  function start(code) {
    if (worker) return;
    const src = '(' + workerMain.toString() + ')();\n'
      + 'try {\n' + code + '\n} catch (e) { self.postMessage({ t: "fatal", error: String((e && e.message) || e) }); }\n'
      + 'self.postMessage({ t: "ready" });\n';
    try {
      worker = new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
    } catch (e) { toHost({ t: 'fatal', error: 'could not start: ' + String((e && e.message) || e) }); return; }
    worker.onmessage = (ev) => { const d = ev.data; if (d && typeof d === 'object') toHost(d); };
    worker.onerror = (ev) => { ev.preventDefault && ev.preventDefault(); toHost({ t: 'fatal', error: String(ev.message || 'script error') }); };
  }

  window.addEventListener('message', (e) => {
    if (e.source !== parent) return;
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.t === 'boot' && typeof m.code === 'string') start(m.code);
    else if (worker && (m.t === 'reply' || m.t === 'invoke' || m.t === 'ping')) worker.postMessage(m);
  });
  toHost({ t: 'frame' });
})();
