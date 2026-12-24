// Updates of add-ons in the interface: the first start of a new version decides whether it stays, and what the user is asked before.
// The rules about whose update it is live in crates/hex-addons/src/attacks.rs. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

const addon = (id, more = {}) => ({ id, name: id, version: '1.0.0', apiVersion: 2, enabled: true, hasEntry: true, permissions: [], contributes: { homeSections: [], librarySources: [], themes: [], settings: [] }, ...more });
const x = (globalThis.hexUpd = { calls: [], toasts: [], frames: [], list: [], answers: {}, state: { addons: [], addonSections: {}, providers: [], baseGames: [], addonVer: 0, libVer: 0, addonUpdates: { on: true, catalog: false, ready: [], trials: [] } } });
let onMessage;
const frame = () => { const f = { setAttribute() {}, remove() {}, contentWindow: { sent: [], postMessage(m) { this.sent.push(m); } } }; x.frames.push(f); return f; };
Object.assign(globalThis, {
  location: { protocol: 'tauri:' }, window: { addEventListener: (n, f) => { if (n === 'message') onMessage = f; } },
  document: { createElement: frame, body: { append() {} }, documentElement: { style: { removeProperty() {}, setProperty() {} }, classList: { contains: () => false } } },
});
const none = (...names) => names.map((n) => `export const ${n} = () => {};`).join('');
const G = 'const x = globalThis.hexUpd;';
const STUBS = {
  './ipc.js': G + `export const isTauri = true; export const api = new Proxy({}, { get: (_, k) => async (...a) => {
    if (k === 'addonsList') return x.list;
    x.calls.push([k, ...a]);
    return k in x.answers ? x.answers[k](...a) : ['addonsBroken', 'addonsWarnings', 'addonsProviders'].includes(k) ? [] : k === 'addonsUpdates' ? x.state.addonUpdates : null; } });`,
  './state.js': G + 'export const state = x.state; export const set = (p) => Object.assign(x.state, p);' + none('gameById', 'composeGames', 'registerHomeRows', 'isAddonRow'),
  './edits.js': none('storeTitle'),
  './i18n.js': 'export const lang = () => "en"; export const t = (k, v) => k + (v && v.n ? "(" + v.n + ")" : "");',
  './parts/toast.js': G + 'export const toast = (m) => x.toasts.push(m);',
  './parts/quiet.js': 'export const everySeen = () => () => {};',
  './parts/menu.js': G + 'export const openMenu = (at, list, o) => { x.menu = { title: o.title, labels: list.map((i) => i.label), pick: (n) => { if (o.onclose) o.onclose(); if (n !== null) list[n].run(); } }; };',
  './addonstores.js': 'export const storesOf = () => [];' + none('storeGames', 'activateStoreGame', 'forgetStores'),
  './addonevents.js': none('bindAddonEvents'),
  './addondev.js': none('bootDev'),
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && /\/js\/addon(s|updates)\.js$/.test(ctx.parentURL || '') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { firstStart, loadAddons, stopText, replaceWith, giveBack } = await import('../../crates/hex-app/ui/js/addons.js');
const { lookNow, update, updateAll, withYes } = await import('../../crates/hex-app/ui/js/addonupdates.js');
const tick = () => new Promise((r) => setTimeout(r, 5));
const say = (m) => onMessage({ source: x.frames.at(-1).contentWindow, data: m });
const results = () => x.calls.filter((c) => c[0] === 'addonsUpdateResult').map((c) => c.slice(1));
test.beforeEach(() => { x.calls = []; x.toasts = []; x.frames = []; x.answers = {}; x.menu = null; x.state.addonUpdates.ready = []; x.state.addonUpdates.trials = []; });

test('one yes to replacing an integration allows it, turns the add-on on and chooses it; what fails leaves nothing behind', async () => {
  const perm = (granted) => ({ name: 'override:ea', key: 'override', host: 'ea', granted }), a = (more) => (x.list = [addon('dev.t.ea', { overrides: ['ea'], hasEntry: false, ...more })])[0];
  const done = () => x.calls.filter((c) => /Permission|Enabled|Override/.test(c[0]));
  await replaceWith('ea', a({ enabled: false, permissions: [perm(false)] }));
  assert.deepEqual(done(), [['addonsSetPermission', 'dev.t.ea', 'override:ea', true], ['addonsSetEnabled', 'dev.t.ea', true], ['addonsSetOverride', 'ea', 'dev.t.ea', true]]);
  x.calls = [];
  await giveBack('ea', 'dev.t.ea');
  assert.deepEqual(done(), [['addonsClearOverride', 'ea'], ['addonsSetPermission', 'dev.t.ea', 'override:ea', false]]);
  x.calls = []; x.answers.addonsSetOverride = () => { throw 'no'; };
  await assert.rejects(replaceWith('ea', a({ enabled: true, permissions: [perm(false)] })));
  assert.deepEqual(done().at(-1), ['addonsSetPermission', 'dev.t.ea', 'override:ea', false]);
  assert.ok(!done().some((c) => c[0] === 'addonsSetEnabled'), 'it was on before and stays on');
  x.calls = [];
  await assert.rejects(replaceWith('ea', a({ enabled: false, permissions: [perm(true)] })));
  assert.deepEqual(done().slice(-1), [['addonsSetEnabled', 'dev.t.ea', false]]);
  assert.ok(!done().some((c) => c[0] === 'addonsSetPermission'), 'allowed before and stays allowed');
});

test('a new version that starts stays', async () => {
  x.list = [addon('dev.t.a')];
  const p = firstStart('dev.t.a');
  await tick();
  say({ t: 'ready' });
  assert.equal(await p, true);
  assert.deepEqual(results(), [['dev.t.a', true]]);
});

test('one that does not start is put back, without a strike against the old one', async () => {
  x.list = [addon('dev.t.b', { version: '2.0.0' })];
  x.answers.addonsUpdateResult = (id, started) => { if (!started) x.list = [addon('dev.t.b')]; return !started; };
  const p = firstStart('dev.t.b');
  await tick();
  say({ t: 'fatal', error: 'nope is not defined' });
  assert.equal(await p, false);
  assert.deepEqual(results(), [['dev.t.b', false]]);
  assert.ok(!x.calls.some((c) => c[0] === 'addonsStrike'));
  assert.equal(x.state.addons[0].version, '1.0.0');
});

test('an update of an add-on that is off waits for its first start, whenever that is', async () => {
  x.list = [addon('dev.t.c', { enabled: false })];
  assert.equal(await firstStart('dev.t.c'), true);
  assert.deepEqual(results(), []);
  // later it is switched on, and Hex knows from the backend that this start counts
  x.list = [addon('dev.t.c')];
  x.answers.addonsUpdates = () => ({ on: true, catalog: false, ready: [], trials: x.done ? [] : ['dev.t.c'] });
  x.answers.addonsUpdateResult = (id, started) => { x.done = true; return !started; };
  const p = loadAddons('dev.t.c');
  await tick();
  say({ t: 'fatal', error: 'x' });
  await p;
  assert.deepEqual(results(), [['dev.t.c', false]]);
  assert.deepEqual(x.toasts, ['adu.back(dev.t.c)']);
});

test('what an update newly asks for is said before it is taken', async () => {
  x.list = [addon('dev.t.d', { hasEntry: false })];
  const perm = (name, key = name) => ({ name, key });
  const r = { id: 'dev.t.d', name: 'D', from: '1.0.0', to: '2.0.0', asks: [perm('games.read'), perm('launch.exe')] };
  update(r, (p) => p.name);
  assert.match(x.menu.title, /games\.read[\s\S]*launch\.exe[\s\S]*adu\.alone/);
  assert.deepEqual(x.menu.labels, ['ask.cancel', 'adu.allow', 'adu.without']);
  assert.ok(!x.calls.some((c) => c[0] === 'addonsUpdate'));
  x.menu.pick(2);
  await tick();
  assert.deepEqual(x.calls.find((c) => c[0] === 'addonsUpdate'), ['addonsUpdate', 'dev.t.d', ['games.read', 'launch.exe'], false]);
  update({ ...r, asks: [perm('launch.exe')] }, (p) => p.name);
  assert.deepEqual(x.menu.labels, ['ask.cancel', 'adu.do'], 'nothing that "allow" could mean');
});

test('"Update all" leaves out what asks for more', async () => {
  x.list = [addon('dev.t.e', { hasEntry: false }), addon('dev.t.f', { hasEntry: false })];
  x.state.addonUpdates.ready = [{ id: 'dev.t.e', name: 'E', to: '2.0.0', asks: [] }, { id: 'dev.t.f', name: 'F', to: '2.0.0', asks: [{ name: 'storage', key: 'storage' }] }];
  await updateAll();
  assert.deepEqual(x.calls.filter((c) => c[0] === 'addonsUpdate').map((c) => c[1]), ['dev.t.e']);
});

test('another author or an older version needs a yes, and each question is asked once', async () => {
  const tries = [];
  const run = async (older, other) => { tries.push([older, other]); if (!other) throw 'ask:other_author:dev.t.a'; if (!older) throw 'ask:older:dev.t.a:2.0.0'; return { id: 'dev.t.a' }; };
  let p = withYes(run);
  await tick(); assert.match(x.menu.title, /^adu\.other\(/); x.menu.pick(1);
  await tick(); assert.match(x.menu.title, /^adu\.older\(/); x.menu.pick(1);
  assert.deepEqual(await p, { id: 'dev.t.a' });
  assert.deepEqual(tries, [[false, false], [false, true], [true, true]]);
  p = withYes(run); await tick(); x.menu.pick(null);
  assert.equal(await p, null);
  await assert.rejects(withYes(async () => { throw 'the size is wrong'; }), (e) => e === 'the size is wrong');
});

test('a stopped add-on is switched off at once, with one line that says why', async () => {
  x.list = [addon('dev.t.g', { enabled: false, stopped: 'stolen-key' })];
  x.answers.addonsLook = () => ({ asked: 1, problems: [], stopped: ['dev.t.g'] });
  x.answers.addonsWarnings = () => [{ kind: 'stopped', message: 'dev.t.g:stolen-key' }];
  await lookNow();
  await tick();
  assert.equal(x.state.addons[0].enabled, false);
  assert.deepEqual(x.toasts, ['dev.t.g. adu.stop.stolen-key']);
  await loadAddons();
  await tick();
  assert.equal(x.toasts.length, 1, 'said once');
  assert.equal(stopText('a-later-word'), 'adu.stop.other');
});
