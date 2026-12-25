// The system menu: Exit asks like its neighbours, outputs are called by the device, and the info row of Home. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home&nonotes';
const { api } = await import(ui + 'ipc.js');
const { h } = await import(ui + 'dom.js');
const { state, placeNow, knowsPlace } = await import(ui + 'state.js');
const { setLang } = await import(ui + 'i18n.js');
const { openCouch, couchCommand, couchHints, isCouchOpen, outputNames } = await import(ui + 'parts/couch.js');
const { mountGameHelp, openGameHelp } = await import(ui + 'views/gamehelp.js');
const { quitGame } = await import(ui + 'actions.js');
const { createInfoCard } = await import(ui + 'parts/infocard.js');
Object.assign(Object.getPrototypeOf(app), { animate: () => ({ cancel() {} }), scrollIntoView() {}, contains: () => false });
Object.assign(state, { settings: await api.getSettings(), games: (await api.getLibrary()).games });
setLang('ru');
let now = 1000;
performance.now = () => now;
const rows = () => app.querySelectorAll('.cm-row').map((x) => x.textContent.trim());
const title = () => app.querySelector('.cm-title')?.textContent;
const settle = () => new Promise((r) => setTimeout(r, 20));

test('Exit asks first, and a double press never answers', async () => {
  let quit = 0;
  const was = { couchStatus: api.couchStatus, quitApp: api.quitApp };
  Object.assign(api, { couchStatus: async () => ({ audio: null, power: { sleep: true, restart: true, shutdown: true } }), quitApp: async () => { quit++; } });
  state.running = { [state.games[0].id]: 'running' };   // Hex goes, the game stays: no warning
  openCouch();
  await settle();
  const at = rows().indexOf('Выйти из Hex Launcher');
  couchCommand('first');
  for (let i = 0; i < at; i++) couchCommand('down');
  couchCommand('accept');
  assert.equal(title(), 'Выйти из Hex Launcher?');
  assert.deepEqual(rows(), ['Отмена', 'Выйти из Hex Launcher']);
  assert.equal(app.querySelector('.cm-warn'), null);
  couchCommand('down');
  couchCommand('accept');
  assert.deepEqual([quit, isCouchOpen()], [0, true]);
  now += 800;
  couchCommand('back');
  assert.equal(title(), undefined);
  couchCommand('accept');   // the focus came back to the row that asked
  now += 800;
  couchCommand('down');
  couchCommand('accept');
  assert.deepEqual([quit, isCouchOpen()], [1, false]);
  Object.assign(api, was);
  state.running = {};
});

test('the rows go round for a press, and stop at the ends while the arrow is held', async () => {
  const was = api.couchStatus;
  api.couchStatus = async () => ({ audio: null, power: { sleep: true, restart: true, shutdown: true } });
  openCouch();
  await settle();
  const on = () => app.querySelectorAll('.cm-row').findIndex((x) => x.names.has('on')), last = rows().length - 1;
  couchCommand('first');
  couchCommand('up', true);
  assert.equal(on(), 0);
  couchCommand('up');
  assert.equal(on(), last);
  couchCommand('down', true);
  assert.equal(on(), last);
  couchCommand('down');
  assert.equal(on(), 0);
  couchCommand('back');
  api.couchStatus = was;
});

test('the volume says that Left and Right change it', async () => {
  const was = api.couchStatus;
  api.couchStatus = async () => ({ audio: { volume: 40, muted: false, outputs: [] }, power: {} });
  openCouch();
  await settle();
  assert.deepEqual(couchHints()[0], ['move', 'hint.change']);
  couchCommand('back');
  api.couchStatus = was;
});

test('a game that is being closed has no way back in the system menu', async () => {
  const was = { couchStatus: api.couchStatus, quitGame: api.quitGame, gameWindow: api.gameWindow }, id = state.games[0].id;
  let done;
  Object.assign(api, { couchStatus: async () => ({ audio: null, power: {} }), gameWindow: async () => true, quitGame: () => new Promise((r) => { done = r; }) });
  Object.assign(state, { running: { [id]: 'running' }, gameWindows: { [id]: true } });
  openCouch();
  await settle();
  assert.equal(app.querySelector('.cm-n').textContent, state.games[0].title, 'and says into which game');
  assert.match(rows()[0], /^Вернуться в игру/);
  const quit = quitGame(id);
  await settle();
  assert.deepEqual(rows(), ['Выйти из Hex Launcher']);
  state.running = {};
  done(1);
  await quit;
  couchCommand('back');
  Object.assign(api, was);
  state.gameWindows = {};
});

test('Left on the running game leaves the menu, Right opens what else can be done with it', async () => {
  const was = { couchStatus: api.couchStatus, gameWindow: api.gameWindow }, id = state.games[0].id;
  Object.assign(api, { couchStatus: async () => ({ audio: { volume: 5, muted: false, outputs: [] }, power: {} }), gameWindow: async () => true, couchVolume: async () => {} });
  Object.assign(state, { running: { [id]: 'running' }, gameWindows: { [id]: true } });
  openCouch();
  await settle();
  assert.match(app.querySelector('.cm-go').innerHTML + app.querySelector('.cm-go').className, /cm-more/, 'the row acts at once: no arrow');
  couchCommand('left', true);
  assert.ok(isCouchOpen(), 'a held Left never leaves');
  couchCommand('right');
  assert.equal(title(), state.games[0].title);
  couchCommand('left');
  assert.deepEqual([title(), isCouchOpen()], [undefined, true], 'one step back');
  couchCommand('down');
  for (let i = 0; i < 3; i++) couchCommand('left');
  assert.ok(isCouchOpen(), 'the volume keeps Left, also at 0');
  couchCommand('up');
  couchCommand('left');
  assert.equal(isCouchOpen(), false);
  Object.assign(api, was);
  Object.assign(state, { running: {}, gameWindows: {} });
});

test('guides opened over a screen lead back to it, and to the game it was about', async () => {
  const place = { overlay: 'manage', at: { opts: true, keep: true, line: 'saves' } }, other = state.games[1].id;
  knowsPlace(() => (state.overlay ? place : null));
  const view = mountGameHelp(h('div'));
  Object.assign(state, { overlay: 'manage', manageId: other });
  openGameHelp(state.games[0].id, placeNow());
  await settle();
  assert.deepEqual([state.overlay, state.manageId], ['gamehelp', state.games[0].id]);
  view.command('back');
  assert.deepEqual([state.overlay, state.manageId, state.overlayAt], ['manage', other, place.at]);
  openGameHelp(other);   // from the menu of the game: to where that was
  await settle();
  view.command('back');
  assert.equal(state.overlay, null);
  openGameHelp(other);
  await settle();
  const asked = [], { helpPlaces } = api;
  api.helpPlaces = async (id) => { asked.push(id); return { places: [], partial: false }; };
  openGameHelp(state.games[0].id, { overlay: 'gamehelp', at: {} });
  await settle();
  assert.deepEqual(asked, [state.games[0].id], 'the page that is open turns to the other game');
  api.helpPlaces = helpPlaces;
  view.command('back');
  assert.equal(state.overlay, null);
  knowsPlace(() => null);
});

test('an output is called by its device, the driver only where two would read the same', () => {
  assert.deepEqual(outputNames(['LG TV SSCR2 (NVIDIA High Definition Audio)', 'Speakers (Realtek(R) Audio)', 'USB DAC', '(Generic)']), ['LG TV SSCR2', 'Speakers', 'USB DAC', '(Generic)']);
  assert.deepEqual(outputNames(['Speakers (Realtek(R) Audio)', 'Speakers (USB Audio)', 'Headphones (WH-1000XM5)']), ['Speakers (Realtek(R) Audio)', 'Speakers (USB Audio)', 'Headphones']);
});

test('the info row of Home has no cell without an answer', () => {
  const card = createInfoCard(), base = { id: 'steam:1', source: 'steam', title: 'x', installed: false, playtimeSecs: 0, lastPlayed: null, sizeBytes: null };
  const shown = (g) => { card.update({ ...base, ...g }); return card.el.hidden ? null : card.el.children.filter((c) => !c.hidden).map((c) => c.children[1].textContent); };
  assert.equal(shown({}), null);
  assert.equal(shown({ playtimeSecs: 7200 }).length, 1);
  assert.equal(shown({ installed: true, sizeBytes: 5e9 }).length, 2, 'time and size, no "never started"');
  assert.equal(shown({ installed: true, sizeBytes: 5e9, playtimeSecs: 7200, lastPlayed: 1700000000 }).length, 3);
  assert.deepEqual(shown({ installed: true, away: true }).at(-1), 'Диск отключён');
});
