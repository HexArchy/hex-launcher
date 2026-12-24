// Whoever adds a timer, a sleeping loop or a poll says in docs/performance.md, "At rest", when it runs and what it does while Hex is hidden.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const doc = fs.readFileSync(path.join(ROOT, 'docs/performance.md'), 'utf8').replaceAll('\r\n', '\n').split('\n## At rest\n')[1]?.split('\n## ')[0] || '';
const find = (dir, end) => fs.readdirSync(path.join(ROOT, dir), { recursive: true }).map((f) => `${dir}/${f.replaceAll('\\', '/')}`).filter((f) => f.endsWith(end));
const read = (f) => fs.readFileSync(path.join(ROOT, f), 'utf8').replaceAll('\r\n', '\n').split(/\n#\[cfg\(test\)\]\n(?:#\[.*\n)*mod /)[0].replace(/^\s*\/\/.*$/gm, '');
const missing = (files, wait, name) => files.filter((f) => wait.test(read(f))).map(name).filter((n) => !doc.includes('`' + n + '`'));

test('every wait of the Rust side is in the list', () => {
  const crates = fs.readdirSync(path.join(ROOT, 'crates')).filter((c) => !/^hex-(e2e|perf|setup|addon-cli|mcp-dev)$/.test(c) && fs.existsSync(path.join(ROOT, 'crates', c, 'src')));
  const files = crates.flatMap((c) => find(`crates/${c}/src`, '.rs')).filter((f) => !/[/_]tests?(\.rs$|\/)/.test(f));
  const open = missing(files, /thread::sleep\(|park_timeout\(|wait_timeout|recv_timeout\(|time::(sleep|interval)\(|wake::rest\(|pulse::(nap|rest)\(|wait_for_caller\(/, (f) => f.replace(/^crates\/hex-(app\/src\/)?/, '').replace('/src/', '/'));
  assert.deepEqual(open, [], 'docs/performance.md, "At rest": when does it run, how often, what does it do? While Hex is hidden use crate::pulse::nap');
});

/** A function that asks to be called again: setTimeout(NAME) inside of NAME. */
function again(s) {
  for (const m of s.matchAll(/setTimeout\((?:async )?(?:function )?(\w+)/g)) {
    const from = [...s.slice(0, m.index + m[0].length).matchAll(new RegExp(`(?:function |const |let )${m[1]}\\b[^{;]*\\{`, 'g'))].at(-1);
    if (!from) continue;
    let deep = 0, i = from.index + from[0].length - 1;
    for (; i < s.length; i++) { if (s[i] === '{') deep++; else if (s[i] === '}' && !--deep) break; }
    if (s.slice(from.index + from[0].length, i).includes(`setTimeout(${m[1]}`)) return true;
  }
  return false;
}

test('every repeating timer of the page is in the list', () => {
  const files = find('crates/hex-app/ui/js', '.js'), open = missing(files, { test: (s) => /setInterval\(|everySeen\(/.test(s) || again(s) }, (f) => f.replace('crates/hex-app/ui/js/', ''));
  assert.deepEqual(open, [], 'docs/performance.md, "At rest"; what only draws takes everySeen() of parts/quiet.js, which stands still while the window is hidden');
});

test('a timer of the page stands still while the window is hidden and runs once when it is back', async (t) => {
  let shown = () => {}, hidden = false, n = 0;
  globalThis.window ??= globalThis;
  globalThis.document = { documentElement: {}, get hidden() { return hidden; }, addEventListener: (_, f) => { shown = f; }, removeEventListener: () => { shown = () => {}; } };
  globalThis.location ??= { hash: '', search: '' };
  globalThis.localStorage ??= { getItem: () => null, setItem: () => {} };
  globalThis.matchMedia ??= () => ({ matches: false, addEventListener: () => {} });
  globalThis.addEventListener ??= () => {};
  const { everySeen } = await import('../../crates/hex-app/ui/js/parts/quiet.js');
  t.mock.timers.enable({ apis: ['setInterval'] });
  const end = everySeen(() => n++, 1000);
  t.mock.timers.tick(2000);
  assert.equal(n, 2);
  hidden = true; shown(); t.mock.timers.tick(60000);
  assert.equal(n, 2);
  hidden = false; shown();
  assert.equal(n, 3);
  t.mock.timers.tick(1000);
  assert.equal(n, 4);
  end(); t.mock.timers.tick(5000);
  assert.equal(n, 4);
});
