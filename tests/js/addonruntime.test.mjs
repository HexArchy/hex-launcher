// Every sample add-on and the template run in the real sandbox runtime and answer everything their manifest promises. Then the sandbox
// against add-ons that misbehave. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { sandbox, samples, stopAll } from './helpers/sandbox.mjs';
import { askAll, useStore } from './helpers/answers.mjs';

test.afterEach(stopAll);

for (const s of samples()) {
  test('sample ' + s.name + ' runs', { skip: !s.code && 'no code in it' }, async () => {
    const box = sandbox(s.manifest, s.code, { texts: s.texts });
    try {
      await box.ready();
      await askAll(box, s.manifest);
      await box.ping();   // everything sent before it has arrived
      assert.deepEqual(box.refused, [], 'calls the gate would refuse');
      assert.deepEqual(box.logs.filter((l) => l.level === 'error'), []);
      assert.equal(box.dead, null);
      for (const st of (s.manifest.contributes || {}).stores || []) await useStore(box, st);
    } finally { box.stop(); }
  });
}

// ---------------------------------------------------------------- add-ons that misbehave

const m1 = { apiVersion: 1, version: '1.0.0', permissions: ['games.read', 'storage'], contributes: {} };
const m2 = { ...m1, apiVersion: 2 };
async function boot(m, code, opt) { const box = sandbox(m, code, opt); try { await box.ready(); } catch { /* the test looks at .dead */ } return box; }

test('a broken script does not start, and says why', async () => {
  for (const [code, why] of [['hex.on("home.sections", () => [])', /unknown handler home\.sections/], ['nope();', /nope is not defined/], ['const x = ;', /Unexpected token/]]) {
    const box = await boot(m2, code);
    assert.match(String(box.dead), why);
    box.stop();
  }
});

test('API 2 calls tell an API 1 add-on what to change', async () => {
  const code = `hex.on('command.run', async ({ command }) => {
    const f = { refresh: () => hex.refresh(), get: () => hex.games.get('steam:10'), log: () => hex.log.info('x'), perms: () => hex.permissions.has('storage'), on: () => hex.events.on('game.started', () => {}) }[command];
    try { await f(); return { toast: 'worked' }; } catch (e) { return { toast: e.code + ': ' + e.message }; }
  });
  hex.on('task.run', async () => ({ kept: await hex.storage.get('none', 5), api: hex.apiVersion }));`;
  const box = await boot(m1, code);
  for (const command of ['refresh', 'get', 'log', 'perms', 'on']) assert.match((await box.invoke('command.run', { command })).toast, /^api_version: hex\..* needs API 2: write "apiVersion": 2/, command);
  assert.deepEqual(await box.invoke('task.run'), { kept: null, api: 1 }, 'what 0.4.9 answered');
  box.stop();
  const two = await boot(m2, code);
  for (const command of ['refresh', 'get', 'log', 'perms']) assert.equal((await two.invoke('command.run', { command })).toast, 'worked', command);
  assert.deepEqual(await two.invoke('task.run'), { kept: 5, api: 2 });
  two.stop();
});

test('an endless loop stops answering the watchdog, the host stays alive', async () => {
  const box = await boot(m2, 'hex.on("command.run", () => { for (;;); });');
  assert.equal(await box.ping(), true);
  box.invoke('command.run', { command: 'a' }).catch(() => {});
  await assert.rejects(box.ping(500), /no answer/);
  box.stop();
});

test('a flood of messages and a huge answer end the add-on', async () => {
  const flood = await boot(m2, 'hex.on("command.run", () => { for (let i = 0; i < 5000; i++) self.postMessage({ t: "pong" }); });');
  await assert.rejects(flood.invoke('command.run', { command: 'a' }), /messages in one second/);
  const huge = await boot(m2, 'hex.on("command.run", () => "x".repeat(20 * 1024 * 1024));');
  await assert.rejects(huge.invoke('command.run', { command: 'a' }), /16 MB/);
  const chatty = await boot(m2, 'hex.on("command.run", () => { for (let i = 0; i < 5000; i++) console.log(i); return { toast: "alive" }; });');
  assert.equal((await chatty.invoke('command.run', { command: 'a' })).toast, 'alive');
  assert.ok(chatty.logs.length <= 400);
  chatty.stop();
});

test('no way to the network, and no message kinds of its own', async () => {
  const box = await boot(m2, `hex.on('command.run', () => { self.postMessage({ t: 'frame' }); self.postMessage({ t: 'boot', code: '1' }); return [typeof fetch, typeof XMLHttpRequest, typeof WebSocket, typeof Worker, typeof importScripts]; });`);
  assert.deepEqual(await box.invoke('command.run', { command: 'a' }), Array(5).fill('undefined'));
  assert.equal(box.dead, null);
  box.stop();
});
