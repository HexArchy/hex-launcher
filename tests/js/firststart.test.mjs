// The first start for people whose computers differ: no launcher at all, one, several. Every way must lead on. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
const { setInterval: every } = globalThis; globalThis.setInterval = (...a) => every(...a).unref();
const { app } = await import('./helpers/dom.mjs');
const proto = Object.getPrototypeOf(app);
proto.animate = () => ({ cancel() {}, finish() {} });
proto.getAnimations = () => [];
location.hash = '#wizard&only=none&few=0&noplaynite';
const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
const { state, set } = await import('../../crates/hex-app/ui/js/state.js');
const { launcherOffers } = await import('../../crates/hex-app/ui/js/parts/nolauncher.js');
const { mountWizard } = await import('../../crates/hex-app/ui/js/views/wizard.js');

const settings = await api.getSettings();
Object.assign(state, { settings: { ...settings, setupDone: false }, ...(await api.getLibrary()), screen: 'home', dlStores: [] });
const root = document.createElement('div');
app.append(root);
const wizard = mountWizard(root);
const keys = () => root.querySelectorAll('.wz-f').map((e) => e.dataset.k);
const here = () => { const e = root.querySelectorAll('.wz-f').find((x) => x.classList.contains('is-focus')); return e && e.dataset.k; };
const until = async (what, ok) => { for (let i = 0; i < 300; i++) { if (ok()) return; await new Promise((r) => setTimeout(r, 10)); } assert.fail(what); };
/** What the scan answers from now on. */
let found = [];
const launcher = (source, gameCount = 3, more = {}) => ({ source, name: source, installed: true, gameCount, installedCount: gameCount, enabled: true, error: null, ...more });
api.detectLaunchers = async () => found.map((l) => ({ ...l }));
async function start(list, over = {}) {
  set({ overlay: null }); found = list;
  set({ settings: { ...state.settings, setupDone: false }, launchers: [], games: [], input: 'kbd', fullscreen: false, wizardStart: null, wizardFrom: null, wizardMore: false, ...over });
  set({ overlay: 'wizard' });
  await new Promise((r) => setTimeout(r, 30));
}

test('no launcher at all: the setup offers to install one or to add a game, never only to look again', async () => {
  await start([]);
  wizard.command('accept');
  assert.deepEqual(keys(), ['nl-install', 'nl-add', 'back', 'rescan', 'next']);
  assert.equal(here(), 'nl-install');
});

test('after an install the search starts by itself, once for one change', async () => {
  let scans = 0;
  const scan = api.detectLaunchers;
  api.detectLaunchers = (...a) => { scans++; return scan(...a); };
  found = [launcher('steam', 0)];
  set({ launchers: [launcher('steam', 0)], libVer: state.libVer + 1 });
  await until('the new launcher is on the page', () => keys().includes('l-steam'));
  assert.equal(here(), 'next');
  await start([]);
  wizard.command('accept');
  found = [launcher('steam', 5)];
  set({ launchers: found, libVer: state.libVer + 1 });
  await until('one launcher with games keeps the page it was installed on', () => keys().includes('l-steam'));
  found = [];
  await start([]);
  wizard.command('accept'); scans = 0;
  for (let i = 0; i < 4; i++) { set({ launchers: [launcher('epic')], libVer: state.libVer + 1 }); await new Promise((r) => setTimeout(r, 20)); }
  assert.equal(scans, 1);   // the scan does not find what the library has: no endless search
  api.detectLaunchers = scan;
});

test('one launcher with games: two presses to Home, its step is left out', async () => {
  await start([launcher('steam')]);
  assert.match(root.querySelector('.wz-step').textContent, /2/);
  wizard.command('accept');
  assert.deepEqual(keys(), ['finish']);
  wizard.command('accept');
  assert.equal(state.overlay, null);
});

test('one launcher, "Next" before the search ended: the wait goes on to the last step', async () => {
  const scan = api.detectLaunchers;
  let end;
  api.detectLaunchers = () => new Promise((r) => { end = () => r([launcher('steam')]); });
  await start([]);
  wizard.command('accept');
  assert.deepEqual(keys(), ['back', 'next']);
  end();
  await until('the last step', () => keys().join() === 'finish');
  api.detectLaunchers = scan;
});

test('the step stays where there is something to choose or to see', async () => {
  for (const list of [[launcher('steam'), launcher('epic')], [launcher('steam', 0)], [launcher('steam', 3, { error: 'x' })]]) {
    await start(list);
    wizard.command('accept');
    assert.ok(keys().includes('l-steam') && here() === 'next');
  }
});

test('full screen is asked only of a person with a gamepad, and is on', async () => {
  const asked = [];
  api.windowSetFullscreen = async (on) => { asked.push(on); };
  const last = async (over) => { await start([launcher('steam')], over); wizard.command('accept'); return keys().join(); };
  assert.equal(await last({ input: 'kbd' }), 'finish');
  wizard.command('accept');
  assert.equal(await last({ input: 'pad', fullscreen: true }), 'finish');   // a Steam Deck, --big-screen
  wizard.command('accept');
  assert.deepEqual(asked, []);
  assert.equal(await last({ input: 'pad' }), 'sofa,finish');
  assert.equal(here(), 'finish');
  set({ input: 'mouse' });
  assert.equal(keys().join(), 'sofa,finish');   // the row does not run away from the pointer
  wizard.command('accept');
  assert.deepEqual(asked, [true]);
  set({ settings: { ...state.settings, startFullscreen: false } });
  await last({ input: 'pad' });
  wizard.command('up'); wizard.command('accept'); wizard.command('down'); wizard.command('accept');
  assert.deepEqual(asked, [true]);
  assert.equal(state.overlay, null);
});

test('"Finish setup": two pages, one way on, ends on Home; its row stays until the last page was seen', async () => {
  const saved = [];
  api.setSettings = async (s) => { saved.push(s); return { ...state.settings, ...s }; };
  const more = () => start([launcher('steam')], { wizardMore: true, screen: 'library', settings: { ...state.settings, setupDone: true, setupOffer: 'seen' } });
  await more();
  await until('Playnite was looked for', () => root.querySelector('.wz-step').textContent.includes('2'));
  assert.ok(keys().includes('next') && !keys().includes('skip'));
  wizard.command('back');
  assert.equal(state.overlay, 'settings');
  assert.equal(state.settings.setupOffer, 'seen');
  await more();
  wizard.command('accept');
  await until('the row is used up', () => state.settings.setupOffer === '');
  assert.deepEqual(keys().filter((k) => k !== 'back'), ['f-master', 'next']);
  wizard.command('accept');
  assert.deepEqual([state.overlay, state.screen], [null, 'home']);
});

test('the offered launchers: only what is not here, Steam on top, the rare ones apart', async () => {
  const { main, rest } = await launcherOffers();
  assert.equal(main[0].source, 'steam');
  assert.ok(main.length > 4 && rest.every((o) => !main.includes(o)));
  const info = api.launcherSetupInfo;
  api.launcherSetupInfo = async (s) => (s === 'steam' ? { app: 'Steam', here: true, bytes: 1 } : s === 'itch' ? { app: 'itch', here: false, bytes: null } : null);
  assert.deepEqual(await launcherOffers(), { main: [], rest: [{ source: 'itch', app: 'itch' }] });
  api.launcherSetupInfo = info;
});

/** The friends as the backend has them; `sent`: what was saved. */
async function friends(run) {
  const sent = [], was = { friendsGetConfig: api.friendsGetConfig, friendsSetConfig: api.friendsSetConfig, setSettings: api.setSettings };
  const cfg = { enabled: true, platforms: [{ platform: 'steam', connected: true, on: true }] };
  api.friendsGetConfig = async () => structuredClone(cfg);
  api.friendsSetConfig = async (p) => { sent.push(p.enabled); cfg.enabled = p.enabled; return structuredClone(cfg); };
  api.setSettings = async (p) => ({ ...state.settings, ...p });
  const press = (k) => root.querySelectorAll('.wz-f').find((e) => e.dataset.k === k).click();
  const rest = () => new Promise((r) => setTimeout(r, 30));
  await run({ sent, cfg, press, rest, open: async (over) => { sent.length = 0; await start([launcher('steam')], { friendsCfg: null, settings: { ...state.settings, setupDone: true, setupOffer: 'seen' }, ...over }); } });
  Object.assign(api, was);
}

test('the setup never switches the friends off by itself', () => friends(async ({ sent, cfg, press, rest, open }) => {
  for (const connected of [false, true]) {   // false: the sign-in has expired, nobody chose to lose the friends
    cfg.platforms[0].connected = connected;
    await open({ wizardMore: true });
    press('next'); await rest(); press('next');
    await until('Home', () => !state.overlay);
    await rest();
    assert.deepEqual(sent, []);
    await open({ wizardStart: 'friends' });   // the whole setup again
    while (!keys().includes('finish')) { press('next'); await rest(); }
    assert.deepEqual(sent, []);
  }
}));

test('"Finish setup": the switch of the friends counts at once, whichever way the page is left', () => friends(async ({ sent, cfg, press, rest, open }) => {
  await open({ wizardMore: true });
  assert.equal(state.settings.setupOffer, 'seen');   // one page of two
  press('next'); await rest();
  assert.equal(state.settings.setupOffer, '');
  press('f-master'); await rest();
  assert.deepEqual([sent, cfg.enabled], [[false], false]);
  wizard.command('back'); wizard.command('back');
  await rest();
  assert.deepEqual([state.overlay, sent], ['settings', [false]]);
  await open({ wizardMore: true });
  press('next'); await rest(); press('f-master'); await rest(); press('next'); await rest();
  assert.deepEqual([state.overlay, sent, cfg.enabled], [null, [true], true]);   // saved once, not again on the way out
  // opened on its second page only: the first was not seen
  await open({ wizardMore: true, wizardStart: 'friends' });
  assert.equal(state.settings.setupOffer, 'seen');
  press('back'); await rest();
  assert.equal(state.settings.setupOffer, '');
}));

test('the report is offered only when no launcher has a game', async () => {
  await start([launcher('steam', 5), launcher('emulator', 0)]);
  wizard.command('accept');
  await until('the list', () => keys().includes('l-steam'));
  assert.ok(!keys().includes('report'));
  await start([launcher('steam', 0), launcher('epic', 0, { error: 'x' })]);
  wizard.command('accept');
  await until('the list', () => keys().includes('l-steam'));
  assert.ok(keys().includes('report'));
});

test('the end without a game promises nothing: Home says once what to do', async () => {
  await start([launcher('steam', 0), launcher('epic', 0)], { wizardStart: 'prepare' });
  set({ prepare: { phase: 'done', done: 0, total: 0, label: null, offline: false, error: null } });
  await until('the last page', () => keys().includes('finish'));
  assert.deepEqual([keys(), root.querySelectorAll('.wz-text').length, root.querySelectorAll('.wz-note').length], [['finish'], 0, 0]);
});

test('the page of accounts has only stores one can sign in to, and is left out when none is switched on', async () => {
  const cards = () => root.querySelectorAll('.wz-f').map((e) => e.dataset.k).filter((k) => k.startsWith('a-'));
  const all = await api.getAccounts();
  await start([], { accounts: all, wizardMore: true });
  await until('the cards', () => cards().length > 0);
  assert.deepEqual(cards().filter((k) => /riot|battlenet|ubisoft/.test(k)), []);
  await start([], { accounts: all, wizardMore: true, settings: { ...state.settings, disabledSources: all.filter((a) => a.canSignIn).map((a) => a.source) } });
  await until('only the friends', () => keys().includes('f-master'));
  assert.ok(!root.querySelector('.wz-step').textContent.includes('2'), 'the only page');
  // the list comes only while that page is open: the setup goes on to the friends, and the offer in the menu is done with
  const { getAccounts } = api;
  let come;
  api.getAccounts = () => new Promise((r) => { come = r; });
  try {
    await start([], { accounts: [], wizardMore: true, settings: { ...state.settings, setupOffer: 'new' } });
    await until('the page that waits', () => come && !keys().includes('f-master') && keys().includes('next'));
    come(all);
    await until('the friends', () => keys().includes('f-master'));
    await until('the offer is gone', () => state.settings.setupOffer === '');
  } finally { api.getAccounts = getAccounts; }
});
