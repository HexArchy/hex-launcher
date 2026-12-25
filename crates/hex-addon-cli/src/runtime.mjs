// The sandbox script of Hex (crates/hex-app/ui/addon-runtime/frame.js) in Node.js: the frame gets a small `window`, and its worker is a
// worker thread with the globals of a web worker. What a browser adds on top (the opaque origin, the CSP) is not here.
// Used by `hex-addon test` (bridge.mjs) and by the tests of the sandbox (tests/js/helpers/sandbox.mjs).
import vm from 'node:vm';
import { Worker as Thread } from 'node:worker_threads';

// The name a script made from a blob has in a browser: the sandbox script turns places in it into lines of the add-on's own file.
const NAME = 'blob:hex/00000000-0000-0000-0000-000000000000';
const PRELUDE = `{
  const { parentPort: port, workerData: source } = require('node:worker_threads'), run = require('node:vm').runInThisContext, proc = process;
  globalThis.self = globalThis;
  self.postMessage = (m) => port.postMessage(m);
  self.addEventListener = (n, fn) => {
    if (n === 'message') port.on('message', (data) => fn({ data }));
    else if (n === 'unhandledrejection') proc.on('unhandledRejection', (reason) => fn({ reason }));
  };
  // Buffer stays: parts of Node.js that load late want it. The WebSocket of Node.js 22 wants `global`, so it loads now
  void globalThis.WebSocket;
  for (const n of ['process', 'require', 'module', 'exports', '__filename', '__dirname', 'global', 'setImmediate', 'clearImmediate']) delete globalThis[n];
  for (const n of ['log', 'info', 'debug', 'warn', 'error']) console[n] = () => {};
  run(source, { filename: '${NAME}' });
}`;

const threads = new Set();
/** Ends every worker: one left behind would keep Node.js waiting for ever. */
export const stopAll = () => { for (const t of threads) t.terminate(); threads.clear(); };

class WebWorker {
  constructor(source) {
    this.thread = new Thread(PRELUDE, { eval: true, workerData: source });
    threads.add(this.thread);
    this.thread.on('message', (data) => this.onmessage && this.onmessage({ data }));
    // a script that cannot be read has its line only at the top of the stack
    this.thread.on('error', (e) => this.onerror && this.onerror({ message: String((e && e.message) || e), lineno: +((/^\S.*:(\d+)$/m.exec(String((e && e.stack) || '')) || [])[1] || 0) }));
  }
  postMessage(m) { this.thread.postMessage(m); }
  terminate() { threads.delete(this.thread); this.thread.terminate(); }
}

/** Starts the frame. `onPost(message, send)` gets what it says to Hex, `send` speaks to it like Hex. */
export function startFrame(source, onPost) {
  let toFrame, worker = null;
  const send = (data) => { const copy = structuredClone(data); queueMicrotask(() => toFrame({ source: page, data: copy })); };
  const page = { postMessage: (m) => onPost(m, send) };
  vm.runInNewContext(source, {
    window: { addEventListener: (name, fn) => { if (name === 'message') toFrame = fn; } }, parent: page,
    Blob: class { constructor(parts) { this.source = parts.join(''); } }, URL: { createObjectURL: (b) => b.source },
    Worker: class extends WebWorker { constructor(src) { super(src); worker = this; } },
  });
  return { send, stop: () => { if (worker) worker.terminate(); } };
}
