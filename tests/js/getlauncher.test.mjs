// "Install the launcher": every state and every failure the backend can name has words in both languages.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import './helpers/dom.mjs';
const { setInterval: every } = globalThis; globalThis.setInterval = (...a) => every(...a).unref();

const words = (await import('../../crates/hex-app/ui/js/i18n.js')).dlwake;
const { state } = await import('../../crates/hex-app/ui/js/state.js');
const { setupRow, lacksLauncher, askLauncher } = await import('../../crates/hex-app/ui/js/getlauncher.js');
const { topDownloads, describe, progressText, setSetupRow, retryAction, launcherOf } = await import('../../crates/hex-app/ui/js/downloads.js');

const rust = fs.readFileSync(new URL('../../crates/hex-downloads/src/clients/service.rs', import.meta.url), 'utf8');
const names = (e) => [...rust.split(`pub enum ${e} {`)[1].split('\n}')[0].matchAll(/^\s{4}([A-Z]\w+),/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1));

test('every phase and every issue has words', () => {
  assert.deepEqual(names('Phase'), ['downloading', 'checking', 'ready', 'open', 'done', 'failed']);
  assert.ok(names('Issue').length > 6);
  for (const dict of [words.ru, words.en]) {
    for (const p of names('Phase').filter((x) => x !== 'failed')) assert.ok(dict['gl.s.' + p], p);
    for (const i of names('Issue')) assert.ok(dict['gl.i.' + i], i);
  }
});

test('the setup is a row of the downloads and counts in the top bar while it needs time or an answer', () => {
  setSetupRow(setupRow);
  const at = (phase, issue = null) => { state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase, issue, bytesDone: 63 * 1024 ** 2, bytesTotal: 252 * 1024 ** 2, startedAt: 1, finishedAt: null }; return setupRow(); };
  assert.match(describe(at('downloading')), /63 из 252/);
  assert.equal(progressText(at('downloading')), '25%');
  assert.equal(topDownloads().part, 0.25);
  assert.equal(progressText(at('checking')), '');
  at('ready'); assert.equal(topDownloads().n, 1);
  assert.equal(at('failed', 'signature').state, 'failed');
  assert.equal(topDownloads().n, 0);
  state.launcherSetup = null;
  assert.equal(setupRow(), null);
});

test('a failure leads with what helps, and a wrong signature never with "again"', () => {
  const of = (issue) => { state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase: 'failed', issue, bytesDone: 0, bytesTotal: 1, startedAt: 1, finishedAt: 2 }; return retryAction(setupRow()).label; };
  assert.equal(of('space'), 'Освободить место');
  assert.notEqual(of('space'), of('network'));
  assert.equal(of('address'), 'Официальная страница');
  assert.equal(of('signature'), '');
  state.launcherSetup = null;
});

test('the row of a failed setup does what it says; its menu has the rest', async () => {
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  const { isMenuOpen } = await import('../../crates/hex-app/ui/js/parts/menu.js');
  const asked = [], was = api.launcherSetupStart;
  api.launcherSetupStart = async (s) => { asked.push(s); };
  const at = (issue) => { state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase: 'failed', issue, bytesDone: 0, bytesTotal: 1, startedAt: 1, finishedAt: 2 }; return retryAction(setupRow()); };
  const again = at('network');
  again.run();
  assert.deepEqual([asked, isMenuOpen()], [['epic'], false]);
  assert.ok(again.more && !again.page);
  assert.ok(at('space').page, 'opens Disk space: the arrow of a page');
  assert.ok(at('signature').opens && !at('signature').more);
  api.launcherSetupStart = was;
  state.launcherSetup = null;
});

test('the Play button of the game that waits shows how far its launcher is', async () => {
  setSetupRow(setupRow);
  const g = { id: 'epic:1', source: 'epic' };
  const at = (phase, bytesTotal = 252 * 1024 ** 2, issue = null) => { state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase, issue, bytesDone: 63 * 1024 ** 2, bytesTotal, startedAt: 1, finishedAt: null }; return launcherOf(g)?.label; };
  assert.equal(at('downloading'), undefined);   // nobody asked for a game
  await askLauncher('epic', { id: g.id, act: 'play' });
  assert.equal(at('downloading'), 'Лаунчер: 25%');
  assert.equal(at('downloading', 2 * 1024 ** 2), 'Ждём лаунчер…');   // a small setup loads the rest itself: its size says nothing
  assert.equal(at('checking'), 'Ждём лаунчер…');
  assert.equal(at('open'), 'Ждём лаунчер…');
  assert.equal(at('ready'), 'Продолжить');
  assert.equal(at('failed', 1, 'network'), undefined);
  at('downloading');
  assert.equal(launcherOf({ id: 'epic:2', source: 'epic' }), null);
  assert.equal(launcherOf({ id: 'epic:1', source: 'steam' }), null);
  state.launcherSetup = null;
});

test('the settings offer it only where games wait for it', () => {
  state.launchers = [{ source: 'epic', installed: false, gameCount: 3 }, { source: 'gog', installed: false, gameCount: 0 }, { source: 'steam', installed: true, gameCount: 9 }];
  state.launcherOffers = { epic: { app: 'Epic Games Launcher' }, gog: { app: 'GOG GALAXY' }, steam: { app: 'Steam' } };
  assert.deepEqual(['epic', 'gog', 'steam', 'riot'].map(lacksLauncher), [true, false, false, false]);
});

test('a launcher that came another way ends the setup that waits, and the game can be started', async () => {
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  const done = [], was = { info: api.launcherSetupInfo, open: api.launcherSetupOpen, cancel: api.launcherSetupCancel };
  api.launcherSetupInfo = async () => ({ app: 'Epic Games Launcher', here: true, bytes: 1 });
  api.launcherSetupOpen = async () => { done.push('open'); };
  api.launcherSetupCancel = async () => { done.push('cancel'); };
  setSetupRow(setupRow);
  state.launcherSetup = { source: 'epic', app: 'Epic Games Launcher', phase: 'ready', issue: 'notFinished', bytesDone: 1, bytesTotal: 1, startedAt: 1, finishedAt: null };
  await askLauncher('epic', { id: 'epic:1', act: 'play' });
  await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(done, ['cancel']);
  assert.equal(launcherOf({ id: 'epic:1', source: 'epic' }), null);   // the Play button is the game's own again
  Object.assign(api, { launcherSetupInfo: was.info, launcherSetupOpen: was.open, launcherSetupCancel: was.cancel });
  state.launcherSetup = null;
});

test('the choice of a launcher does not open over another screen, nor twice', async () => {
  const { api } = await import('../../crates/hex-app/ui/js/ipc.js');
  const { installLauncher } = await import('../../crates/hex-app/ui/js/parts/nolauncher.js');
  const { isMenuOpen, closeMenu } = await import('../../crates/hex-app/ui/js/parts/menu.js');
  const { app } = await import('./helpers/dom.mjs');
  const menu = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
  Object.getPrototypeOf(app).animate = () => ({});
  document.getElementById = (id) => (id === 'menu' ? menu : byId(id));
  const was = api.launcherSetupInfo;
  api.launcherSetupInfo = async (s) => ({ app: s, here: false, bytes: 1 });
  state.screen = 'home';
  const gone = installLauncher();
  state.screen = 'library';
  await gone;
  assert.equal(isMenuOpen(), false);
  await installLauncher();
  assert.equal(isMenuOpen(), true);
  closeMenu();
  api.launcherSetupInfo = was;
  document.getElementById = byId;
});
