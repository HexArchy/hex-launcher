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

test('every repeating timer of the page is in the list', () => {
  const open = missing(find('crates/hex-app/ui/js', '.js'), /setInterval\(|everySeen\(/, (f) => f.replace('crates/hex-app/ui/js/', ''));
  assert.deepEqual(open, [], 'docs/performance.md, "At rest"; what only draws takes everySeen() of parts/quiet.js, which stands still while the window is hidden');
});
