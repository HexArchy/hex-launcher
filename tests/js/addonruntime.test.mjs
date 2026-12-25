// The sandbox runtime against scripts that misbehave. Whole add-ons run in it with `hex-addon test` (crates/hex-addon-cli/tests/cli.rs).
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { sandbox, stopAll } from './helpers/sandbox.mjs';

test.afterEach(stopAll);

const m1 = { apiVersion: 1, version: '1.0.0', permissions: ['games.read', 'storage'], contributes: {} };
const m2 = { ...m1, apiVersion: 2 };
async function boot(m, code, opt) { const box = sandbox(m, code, opt); try { await box.ready(); } catch { /* the test looks at .dead */ } return box; }

test('a broken script does not start, and says why', async () => {
  for (const [code, why] of [['hex.on("home.sections", () => [])', /there is no handler 'home\.sections'\. There is 'home\.section' \(main\.js:1:\d+\)/], ['nope();', /nope is not defined/], ['const x = ;', /Unexpected token/]]) {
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

test('an error names the line of the add-on, whatever its file is called', async () => {
  const code = "hex.on('command.run', () => {\n  return undefined.x;\n});\nhex.on('task.run', () => fetch('https://a.example.com'));\nhex.events.on('game.started', () => {\n  nope();\n});";
  const box = await boot({ ...m2, contributes: { events: ['game.started'] } }, code, { file: 'src/app.js' });
  await assert.rejects(box.invoke('command.run'), (e) => /\(src\/app\.js:2:20\)$/.test(e.where) || assert.fail(e.where));
  await assert.rejects(box.invoke('task.run'), (e) => /fetch is not a function \(.*src\/app\.js:4:/.test(e.where) || assert.fail(e.where));
  box.event('game.started', {});
  await box.ping(); await box.ping();
  assert.match(box.logs[0].text, /nope is not defined \(src\/app\.js:6:3\)/);
  box.stop();
});
