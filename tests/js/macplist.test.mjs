// What macOS says when it asks for a permission: every question has its text in every language, and the languages follow Info.plist.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

const APP = new URL('../../crates/hex-app/', import.meta.url), read = (f) => fs.readFileSync(new URL(f, APP), 'utf8').replaceAll('\r\n', '\n');

test('a game app that is no game itself', () => {
  for (const k of ['GCSupportsGameMode', 'GCSupportsControllerUserInteraction', 'GCDisableInferringGameMetadata']) assert.match(read('Info.plist'), new RegExp(`<key>${k}</key>\\s*<true/>`));
});

test('each permission question speaks every language', () => {
  const asked = [...read('Info.plist').matchAll(/<key>(NS\w+UsageDescription)<\/key>\s*<string>(.+)<\/string>/g)].map((m) => [m[1], m[2]]);
  assert.ok(asked.length > 5);
  const files = Object.values(JSON.parse(read('tauri.macos.conf.json')).bundle.macOS.files);
  assert.deepEqual(files.map((f) => f.split('/')[1]).sort(), fs.readdirSync(new URL('macos/', APP)).filter((d) => d.endsWith('.lproj')).sort());
  for (const f of files) {
    const own = new Map(read(f).trim().split('\n').map((l) => l.match(/^"(\w+)" = "([^"]+)";$/)?.slice(1) ?? [l, '']));
    assert.deepEqual([...own.keys()].sort(), asked.map(([k]) => k).sort(), f);
    if (f.includes('/en.')) for (const [k, text] of asked) assert.equal(own.get(k), text);
  }
});
