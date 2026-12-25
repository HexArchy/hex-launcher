// Asks the mock of the interface (ui/mock.js) every command and gives back what it answered and sent. Runs in a worker of its own:
// the mocks read the design switches of the address (`#...&acc=out`) while they load, so every set of switches needs fresh modules.
import { isMainThread, parentPort, workerData } from 'node:worker_threads';
import { Worker } from 'node:worker_threads';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { join } from 'node:path';

/** @returns {Promise<{ answers: { cmd, args, value?, error? }[], events: { name, payload }[] }>} */
export const ask = (root, hash, plan) => new Promise((yes, no) => {
  const w = new Worker(fileURLToPath(import.meta.url), { workerData: { root, hash, plan } });
  w.once('message', (m) => { w.terminate(); yes(m); }); w.once('error', no);
});

const setIntervalReal = globalThis.setInterval;
if (!isMainThread && workerData?.plan) {
  const { root, hash, plan } = workerData, put = (k, v) => Object.defineProperty(globalThis, k, { value: v, configurable: true, writable: true });
  // enough of a browser to load the modules; nothing is drawn
  const any = () => new Proxy(function () {}, { get: (t, k) => (k === Symbol.toPrimitive ? () => '' : k === Symbol.iterator ? function* () {} : k === 'then' ? undefined : k === 'matches' ? false : k === 'length' ? 0 : any()), set: () => true, apply: () => any(), construct: () => any() });
  put('window', globalThis); put('document', any());
  put('location', { hash: '#' + hash, search: '', href: 'http://localhost/index.html', pathname: '/index.html', origin: 'http://localhost', reload() {} });
  put('navigator', { language: 'en', languages: ['en'], userAgent: 'Mozilla/5.0 (Windows NT 10.0)', onLine: true, getGamepads: () => [] });
  put('localStorage', { getItem: () => null, setItem() {}, removeItem() {} }); put('sessionStorage', globalThis.localStorage);
  for (const k of ['matchMedia', 'getComputedStyle', 'requestAnimationFrame', 'cancelAnimationFrame', 'addEventListener', 'removeEventListener', 'dispatchEvent', 'Image', 'Audio']) put(k, any());
  // nobody waits for what the mocks play: a second is a moment here
  const real = globalThis.setTimeout, clear = globalThis.clearTimeout, live = new Set();
  put('setTimeout', (f, ms = 0, ...a) => { const h = real(f, Math.min(ms / 200, 100), ...a); return h; });
  put('setInterval', (f, ms, ...a) => { const h = setIntervalReal(f, Math.max(ms / 200, 5), ...a); live.add(h); return h; });
  const events = [], answers = [];
  process.on('unhandledRejection', () => {});
  process.on('uncaughtException', (e) => answers.push({ cmd: 'later', args: null, error: 'JS: ' + String(e.stack).split('\n').slice(0, 2).join(' ') }));
  console.log = console.info = console.warn = () => {};
  const { mockInvoke, mockListen } = await import(pathToFileURL(join(root, 'crates/hex-app/ui/mock.js')).href);
  const json = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));
  for (const name of plan.events) await mockListen(name, (e) => events.push({ name, payload: json(e.payload), envelope: !!e && 'payload' in e }));
  // `{ from, at }`: a value another command gave before
  const last = new Map(), given = (v) => (v && v.from ? v.at.reduce((x, k) => x?.[k], last.get(v.from)) ?? null : v);
  for (const { cmd, args: raw } of plan.calls) {
    const args = Object.fromEntries(Object.entries(raw).map(([k, v]) => [k, given(v)]));
    let t;
    try {
      const r = await Promise.race([mockInvoke(cmd, structuredClone(args)), new Promise((_, no) => { t = real(() => no('HUNG'), 5000); })]);
      last.set(cmd, json(r)); answers.push({ cmd, args, value: json(r) });
    } catch (e) { answers.push({ cmd, args, error: typeof e === 'string' ? e : e instanceof Error ? 'JS: ' + e.stack.split('\n').slice(0, 2).join(' ') : json(e) }); } finally { clear(t); }
  }
  await new Promise((r) => real(r, 150));
  parentPort.postMessage({ answers, events });
}
