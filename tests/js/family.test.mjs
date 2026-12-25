// PIN pad, lock screen and the pages of child profiles: what a button does and what is offered. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { state } = await import(ui + 'state.js');
const { t } = await import(ui + 'i18n.js');
const { api } = await import(ui + 'ipc.js');
const pad = await import(ui + 'parts/pinpad.js');
const fam = await import(ui + 'family.js');
const { createFamilyPages } = await import(ui + 'parts/familyrows.js');
const { menuCommand, isMenuOpen } = await import(ui + 'parts/menu.js');
const { askCommand, isAskOpen } = await import(ui + 'parts/ask.js');
Object.getPrototypeOf(app).animate = () => ({});
Object.getPrototypeOf(app).closest = () => null;
const layer = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : byId(id));
const turn = () => new Promise((r) => { setImmediate(r); });
const box = () => app.querySelector('.pin');
const button = (words) => box().querySelectorAll('button').find((b) => b.textContent === words);
const dots = () => box().querySelector('.pin-dots').querySelectorAll('.on').length;
const PEOPLE = [{ id: 'default', name: '', active: true }, { id: 'p1', name: 'Anna', active: false }, { id: 'p2', name: 'Kim', active: false }];
const family = (x) => ({ mode: 'open', child: false, profile: 'default', pins: ['default'], asks: [], children: {}, parent: true, broken: false, folder: 'D:\\hex', wait: 0, ...x });

test('the pad: X erases, Start is "done", Down from the last keys leads to the first link', async () => {
  const typed = [];
  let went = '';
  const done = pad.askPin({ title: 'PIN', run: async (p) => { typed.push(p); return p; }, links: [{ label: 'other', run: () => { went = 'other'; } }, { label: 'forgot', run: () => { went = 'forgot'; } }] });
  state.input = 'pad';
  for (let i = 0; i < 4; i++) pad.pinCommand('accept');   // four times 5
  assert.deepEqual(pad.pinHints().find(([b]) => b === 'settings'), ['settings', 'pin.ok']);
  pad.pinCommand('menu');
  assert.equal(dots(), 3);
  pad.pinCommand('settings');
  assert.deepEqual(typed, []);   // three digits are no PIN
  for (const c of ['right', 'down', 'down', 'down', 'accept']) pad.pinCommand(c);   // from the 6 past "done"
  assert.equal(went, 'other');
  for (const c of ['up', 'up', 'up', 'accept', 'settings']) pad.pinCommand(c);   // 0, 8, 5
  assert.deepEqual([await done, typed], ['5555', ['5555']]);
});

test('a damaged file: the way to reset in place of the keys, another profile only when one does not ask', async () => {
  api.profilesList = async () => PEOPLE;
  state.family = family({ mode: 'locked', pins: [], asks: ['p1', 'p2'], broken: true });
  await fam.showLock();
  assert.equal(box().querySelectorAll('.pin-key').length, 0);
  assert.ok(box().textContent.includes(t('pin.broken')) && box().textContent.includes('D:\\hex'));
  assert.deepEqual(box().querySelectorAll('button').map((b) => b.textContent), [t('exit.quit')]);   // no way on: the first step of the text
  pad.pinCommand('back');   // the menu to close Hex, not the keys
  assert.ok(isMenuOpen() && box().names.has('behind'));
  menuCommand('back');
  assert.ok(!box().names.has('behind'));
  state.family = family({ mode: 'locked', pins: [], asks: ['p1'], broken: true, children: { p2: null } });
  await fam.showLock();
  button(t('pin.other') + '…').click();
  assert.deepEqual(layer.querySelectorAll('.menu-item').map((b) => b.textContent), ['Kim']);
  menuCommand('back');
  // only the rules are damaged: the PIN still works
  state.family = family({ mode: 'locked', asks: ['p1'], broken: true });
  await fam.showLock();
  assert.equal(box().querySelectorAll('.pin-key').length, 12);
});

function pages() {
  const said = [];
  const rl = { el: () => null, focusKey: (k) => said.push('focus ' + k) };
  const p = createFamilyPages({ rl, show: (id) => said.push('page ' + id), back() {}, rerender() {}, confirm: (_a, _q, _do, run) => run() });
  return { p, said };
}
const keys = (rows) => rows.map((r) => r.key);

test('a child profile: name first, then the PIN; whoever leaves leaves nothing behind', async () => {
  state.family = family({ pins: [], parent: false });
  api.familyState = async () => state.family;
  api.profilesList = async () => PEOPLE;
  const did = [];
  api.familyPinSet = async () => { did.push('pin'); };
  api.familyParent = async () => family({ parent: true });
  api.familyChildNew = async (name) => { did.push('child ' + name); return state.family; };
  const { p } = pages();
  await p.load();
  const add = () => p.pages.profiles().find((r) => r.key === 'addchild').run();
  const name = async (v) => { add(); await turn(); assert.ok(isAskOpen()); app.querySelector('.ask-input').value = v; askCommand('right'); askCommand('accept'); await turn(); };
  await name('Sam');
  assert.ok(pad.isPinOpen());
  while (pad.isPinOpen()) pad.pinCommand('back');
  await turn();
  assert.deepEqual(did, []);
  await name('anna');   // there is one: said before a PIN is chosen
  assert.ok(!pad.isPinOpen());
  await name('Sam');
  for (let round = 0; round < 2; round++) { for (let i = 0; i < 4; i++) pad.pinCommand('accept'); pad.pinCommand('settings'); await turn(); }
  await turn();
  assert.deepEqual(did, ['pin', 'child Sam']);
});

test('another name: a child\'s after the PIN, the main one may lose its own again', async () => {
  state.family = family({ child: false, children: { p2: { rules: { games: [], minutes: null, until: null, freeMinutes: null, freeUntil: null, freeDays: 96 }, used: 0, left: null } } });
  api.familyState = async () => state.family;
  api.familyWeek = async () => ({ minutes: 0, games: [], more: false });
  api.profilesList = async () => PEOPLE;
  let told = null;
  api.profileRename = async (...a) => { told = a; return PEOPLE.map((p) => (p.id === a[0] ? { ...p, name: a[1] } : p)); };
  const { p } = pages();
  await p.load();
  const call = async (id, v) => {
    told = null;
    p.pages.profiles().find((r) => r.key === 'pf-' + id).run();
    p.pages.profile().find((r) => r.key === 'name').run();
    await turn();
    assert.ok(isAskOpen());
    app.querySelector('.ask-input').value = v; askCommand('right'); askCommand('accept');
    await turn();
    return told;
  };
  assert.equal(await call('p2', 'anna'), null);   // there is one
  assert.deepEqual(await call('p2', 'Tim'), ['p2', 'Tim', null]);
  assert.equal(p.title(), 'Tim');
  assert.deepEqual(await call('default', 'Mum'), ['default', 'Mum', null]);
  assert.deepEqual(await call('default', ''), ['default', '', null]);
  assert.equal(p.title(), t('prof.main'));
});

test('the pages of profiles: the games first for a parent, a child begins at its own page', async () => {
  const kid = { rules: { games: [], minutes: 60, until: null, freeMinutes: null, freeUntil: null, freeDays: 96 }, used: 5, left: 55, cutAt: null };
  state.family = family({ children: { p2: kid } });
  api.familyState = async () => state.family;
  api.familyChildEnd = async () => family({});
  api.familyWeek = async () => ({ minutes: 310, games: ['Hades', 'Celeste'], more: true });
  const { p, said } = pages();
  await p.load();
  const row = () => p.pages.profiles().find((r) => r.key === 'pf-p2');
  assert.ok(row().desc.startsWith(t('fam.d.child')) && row().desc.includes('55'));   // a known parent compares the children without opening their pages
  state.family = family({ parent: false, children: { p2: null } });
  assert.equal(row().desc, t('fam.d.child'));
  state.family = family({ children: { p2: kid } });
  row().run();
  const rows = p.pages.profile();
  assert.deepEqual(keys(rows), ['games', 'minutes', 'until', 'today', 'pin', 'name', 'switch', 'h-away', 'end', 'delete']);
  const evening = () => p.pages.profile().find((r) => r.key === 'until').desc;
  assert.equal(evening(), '');
  state.family = family({ children: { p2: { ...kid, rules: { ...kid.rules, until: 1260 } } } });
  assert.match(evening(), /6:00/);   // the end of the evening's rest is told where the evening is set
  await turn(); await turn();
  const news = { ...kid, backAt: Date.now() / 1000 - 9e4, cutAt: Date.now() / 1000 - 60 };   // two things happened: the later one is told
  state.family = family({ children: { p2: news } });
  const told = p.pages.profile();
  assert.deepEqual(keys(told).slice(6), ['switch', 'h-report', 'week', 'news', 'h-away', 'end', 'delete']);
  assert.ok(told.find((r) => r.key === 'week').label.endsWith('Hades, Celeste, …') && told.find((r) => r.key === 'news').label.startsWith('Hex'));
  rows.find((r) => r.key === 'end').run();
  await turn();
  assert.equal(said.at(-1), 'focus switch');   // not the last row, which deletes

  api.profilesList = async () => PEOPLE.map((x) => ({ ...x, active: x.id === 'p2' }));
  state.family = family({ child: true, profile: 'p2', parent: false, asks: ['default'], children: { p2: { ...kid, left: null } } });
  const own = pages().p;
  await own.load();
  const list = own.pages.profiles();
  assert.deepEqual(list.map((r) => [r.key, r.kind, !!r.locked]), [['pf-p2', 'item', false], ['pf-default', 'action', true], ['pf-p1', 'action', false]]);
  assert.ok(list[0].desc.includes(t('fam.played', { u: '' }).trim()) && !list[0].run);   // no limit: what there is to tell stands in the row
  state.family = { ...state.family, children: { p2: kid } };
  const mine = own.pages.profiles()[0];
  assert.equal(mine.kind, 'nav');
  mine.run();
  assert.deepEqual(keys(own.pages.profile()), ['used', 'today', 'calm']);
});
