// Keeps the public demo in step with the launcher: every backend command the interface can call (`call('name'...)` in ui/api.js)
// must be answered by the demo (site/demo/mock.js: `own`), left to the launcher's mock on purpose (`CORE`) or listed as out of
// reach (`HIDDEN`). Fails with the names when one is missing, listed twice, or listed although it is gone.
// Usage: node tools/site/check-demo.mjs          (needs nothing but Node; no browser, no network)
import { cpSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const ui = join(root, 'crates', 'hex-app', 'ui'), demo = join(root, 'site', 'demo');
const dir = mkdtempSync(join(tmpdir(), 'hex-demo-'));
let failed = false;
process.on('unhandledRejection', (e) => { failed = true; console.error(e); });
const fail = (what, names) => { if (names.length) { failed = true; console.error(`${what}:\n  ${names.join('\n  ')}`); } };

try {
  // the same staging as tools/build-site.ps1: the launcher's mock becomes mock-core.js, the demo's files go over the interface
  for (const f of readdirSync(ui)) if (/\.js$/.test(f)) cpSync(join(ui, f), join(dir, f));
  cpSync(join(ui, 'js'), join(dir, 'js'), { recursive: true });
  renameSync(join(dir, 'mock.js'), join(dir, 'mock-core.js'));
  cpSync(demo, dir, { recursive: true });
  writeFileSync(join(dir, 'package.json'), '{"type":"module"}');

  // enough of a browser to load the modules; nothing is drawn
  const any = () => new Proxy(function () {}, { get: (t, k) => (k === Symbol.toPrimitive ? () => '' : k === Symbol.iterator ? function* () {} : k === 'then' ? undefined : k === 'matches' ? false : k === 'length' ? 0 : any()), set: () => true, apply: () => any(), construct: () => any() });
  const put = (k, v) => Object.defineProperty(globalThis, k, { value: v, configurable: true, writable: true });
  put('window', globalThis);
  put('document', any());
  put('location', { hash: '', search: '', href: 'http://localhost/app/index.html', pathname: '/app/index.html', origin: 'http://localhost', reload() {} });
  put('navigator', { language: 'en', languages: ['en'], userAgent: 'Mozilla/5.0 (Windows NT 10.0)', onLine: true, getGamepads: () => [] });
  put('localStorage', { getItem: () => null, setItem() {}, removeItem() {} });
  put('sessionStorage', globalThis.localStorage);
  for (const k of ['matchMedia', 'getComputedStyle', 'requestAnimationFrame', 'cancelAnimationFrame', 'addEventListener', 'removeEventListener', 'dispatchEvent', 'Image', 'Audio', 'ResizeObserver', 'MutationObserver', 'IntersectionObserver']) if (!(k in globalThis) || /Listener|dispatch/.test(k)) put(k, any());

  const calls = [...new Set([...readFileSync(join(ui, 'api.js'), 'utf8').matchAll(/\bcall\(\s*['"`]([a-z0-9_]+)['"`]/g)].map((m) => m[1]))].sort();
  if (calls.length < 50) throw new Error(`only ${calls.length} commands found in api.js: has its form changed?`);
  const { own, CORE, HIDDEN } = await import(pathToFileURL(join(dir, 'mock.js')).href);
  const known = new Set([...Object.keys(own), ...CORE, ...HIDDEN]);
  fail('the interface calls these, the demo neither answers nor hides them (site/demo/mock.js)', calls.filter((c) => !known.has(c)));
  fail('listed in CORE or HIDDEN, but the interface does not call them any more', [...CORE, ...HIDDEN].filter((c) => !calls.includes(c)));
  fail('listed in CORE or HIDDEN although the demo answers them', [...CORE, ...HIDDEN].filter((c) => own[c]));
  await new Promise((r) => setTimeout(r, 50));   // what the module still does by itself
  const res = await own.get_library();
  if (!res.games.length || !res.launchers.length) { failed = true; console.error('the demo library is empty'); }
  if (!failed) console.log(`demo: ${calls.length} commands, ${calls.filter((c) => own[c]).length} answered, ${CORE.length} left to the launcher's mock, ${HIDDEN.length} hidden`);
} catch (e) {
  failed = true;
  console.error(e);
} finally {
  rmSync(dir, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
