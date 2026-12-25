// Runs a script in the real sandbox runtime without a browser (crates/hex-addon-cli/src/runtime.mjs), for the tests of that runtime. Hex is
// a dummy here that answers a few calls: the real gate is tested in Rust, and whole add-ons run in it with `hex-addon test`.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { startFrame, stopAll } from '../../../crates/hex-addon-cli/src/runtime.mjs';

export { stopAll };
export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const FRAME = fs.readFileSync(path.join(ROOT, 'crates/hex-app/ui/addon-runtime/frame.js'), 'utf8');

/** Boots a script. `manifest`: what of its hexaddon.json the runtime is told. */
export function sandbox(manifest, code, { file = 'main.js' } = {}) {
  const logs = [], stored = new Map(), pending = new Map();
  let seq = 0, up, down, pong, dead = null;
  const ready = new Promise((ok, no) => { up = ok; down = no; });
  ready.catch(() => {});

  const answer = (method, q) => {
    if (method === 'log') logs.push(q);
    else if (method === 'storage.set') stored.set(q.key, q.value);
    else if (method === 'storage.get') return stored.has(q.key) ? stored.get(q.key) : null;
    else if (method === 'permissions.list') return manifest.permissions || [];
    return true;
  };
  const frame = startFrame(FRAME, (m, send) => {
    if (m.t === 'frame') send({ t: 'boot', code, api: manifest.apiVersion, events: (manifest.contributes || {}).events || [], dev: true, file });
    else if (m.t === 'ready') up();
    else if (m.t === 'pong') { if (pong) pong(true); }
    else if (m.t === 'fatal') { dead = m.error; down(new Error(m.error)); for (const p of pending.values()) p.no(new Error(m.error)); }
    else if (m.t === 'call') send({ t: 'reply', id: m.id, ok: true, value: answer(m.method, m.params) });
    else if (m.t === 'result') {
      const p = pending.get(m.id);
      pending.delete(m.id);
      if (p && m.ok) p.ok(m.value); else if (p) p.no(Object.assign(new Error(m.error), { where: m.where }));
    }
  });
  const within = (promise, ms, what) => {
    let timer;
    return Promise.race([promise, new Promise((_, no) => { timer = setTimeout(() => no(new Error(what + ': no answer in ' + ms + ' ms')), ms); })]).finally(() => clearTimeout(timer));
  };
  return {
    logs, stored,
    get dead() { return dead; },
    ready: () => within(ready, 6000, 'start'),
    invoke: (method, params = {}) => within(new Promise((ok, no) => { const id = ++seq; pending.set(id, { ok, no }); frame.send({ t: 'invoke', id, method, params: { lang: 'ru', ...params } }); }), 5000, method),
    event: (name, data) => frame.send({ t: 'event', name, data }),
    ping: (ms = 1500) => within(new Promise((ok) => { pong = ok; frame.send({ t: 'ping' }); }), ms, 'ping'),
    stop: frame.stop,
  };
}

/** The manifest of every sample of the repository and of every template of `hex-addon new`: [name, manifest]. */
export const manifests = () => ['examples/addons', 'sdk/templates'].flatMap((d) => fs.readdirSync(path.join(ROOT, d)).map((n) => [n, path.join(ROOT, d, n, 'hexaddon.json')]))
  .filter(([, f]) => fs.existsSync(f)).map(([n, f]) => [n, JSON.parse(fs.readFileSync(f, 'utf8'))]);
