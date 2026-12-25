// Do the mocks answer what the Rust commands answer, and does the page send what they take? tools/contract.mjs compares the three.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readRust } from '../../tools/contract/rust.mjs';
import { check } from '../../tools/contract/shape.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../..');

test('page, mocks and Rust agree', () => {
  const r = spawnSync(process.execPath, [join(ROOT, 'tools/contract.mjs')], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
});

test('a wrong answer is noticed', () => {
  const rust = readRust(ROOT), at = rust.files.find((f) => f.rel === 'crates/hex-app/src/main.rs');
  const told = (v, type) => check(rust, v, type, at).filter((d) => !d.soft).map((d) => d.path);
  const good = { id: 'p1', name: 'Ann', active: true, child: false };
  assert.deepEqual(told(good, 'crate::profiles::ProfileView'), []);
  assert.deepEqual(told({ ...good, active: 1 }, 'crate::profiles::ProfileView'), ['.active']);
  assert.deepEqual(told({ id: 'p1', name: 'Ann', active: true }, 'crate::profiles::ProfileView'), ['.child']);
  assert.deepEqual(told({ ...good, is_child: true }, 'crate::profiles::ProfileView'), ['.is_child']);
  assert.deepEqual(told('no_space', 'hex_core::DownloadIssue'), ['.']);
  assert.deepEqual(told('noSpace', 'hex_core::DownloadIssue'), []);
  assert.deepEqual(told([1.5], 'Vec<u64>'), ['[]']);
});
