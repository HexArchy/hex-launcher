// The trophy screens: which categories a list has, and how the day of a trophy is written. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { catsOf } = await import('../../crates/hex-app/ui/js/views/gametro.js');
const { dayOf, trophiesOf } = await import('../../crates/hex-app/ui/js/trophies.js');
const { api } = await import('../../crates/hex-app/ui/js/ipc.js');

test('categories only while they show something different, so none of them is ever empty', () => {
  const list = (...on) => on.map((unlocked) => ({ unlocked }));
  assert.deepEqual(catsOf(list(true, false)), ['all', 'earned', 'locked']);
  assert.deepEqual(catsOf(list(true, true)), []);
  assert.deepEqual(catsOf(list(false)), []);
  assert.deepEqual(catsOf([]), []);
});

test('the answers of the games looked at last are kept, an evening through a large library is not', async () => {
  const asked = [], real = api.getTrophies;
  api.getTrophies = async (id) => { asked.push(id); return { id }; };
  try {
    for (let i = 0; i < 70; i++) { await trophiesOf('g' + i); await trophiesOf('g0'); }
    assert.equal(asked.length, 70, 'the one that is looked at again and again is asked for once');
    await trophiesOf('g69'); await trophiesOf('g20');
    assert.equal(asked.length, 70);
    await trophiesOf('g1');
    assert.equal(asked.length, 71, 'the oldest went');
  } finally { api.getTrophies = real; }
});

test('the year stands with the day only when it is another one', () => {
  const now = new Date(2026, 11, 24), at = (y, m, d) => new Date(y, m, d, 12).getTime() / 1000;
  assert.doesNotMatch(dayOf(at(2026, 1, 3), 'long', now), /2026/);
  assert.match(dayOf(at(2026, 1, 3), 'long', now), /3/);
  assert.match(dayOf(at(2025, 11, 31), 'short', now), /2025/);
});

test('a hidden trophy says what it is only when asked, and only until the screen is left', async () => {
  const { app } = await import('./helpers/dom.mjs');
  const { setInterval: every } = globalThis;
  globalThis.setInterval = (...a) => every(...a).unref();
  Object.getPrototypeOf(app).animate = () => ({ cancel() {} });
  const { set } = await import('../../crates/hex-app/ui/js/state.js');
  const { t } = await import('../../crates/hex-app/ui/js/i18n.js');
  const { menuCommand, closeMenu, isMenuOpen } = await import('../../crates/hex-app/ui/js/parts/menu.js');
  const { mountGameTrophies, openGameTrophies } = await import('../../crates/hex-app/ui/js/views/gametro.js');
  const layer = document.createElement('div'), was = document.getElementById, wait = () => new Promise((r) => { setTimeout(r, 5); });
  layer.after = () => {};
  document.getElementById = (id) => (id === 'menu' ? layer : was.call(document, id));
  const one = (id, more) => ({ id, name: '', desc: '', icon: null, hidden: true, unlocked: false, at: null, rarity: 3, tier: 'ultraRare', ...more });
  const real = { ...api };
  Object.assign(api, {
    getTrophies: async () => ({ unlocked: 0, total: 3, percent: 0, platinum: false, items: [one('a', { canShow: true }), one('b'), one('c', { canShow: true })] }),
    getTrophyPins: async () => [], showTrophy: async (_, x) => (x === 'a' ? { name: 'The end', desc: 'Finish it' } : null),
  });
  try {
    const root = document.createElement('div');
    app.append(root);
    const view = mountGameTrophies(root), rows = () => root.querySelectorAll('.gtro-r'), items = () => layer.querySelectorAll('.menu-item').map((x) => x.textContent);
    const open = async () => { openGameTrophies('steam:9'); await wait(); };
    await open();
    assert.match(rows()[0].textContent, new RegExp(t('tro.showHint')));
    assert.match(rows()[1].textContent, new RegExp(t('tro.hiddenHint')));
    view.command('right'); view.command('accept');
    assert.equal(isMenuOpen(), false, 'nobody knows this one: a row to read');
    view.command('left'); view.command('accept');
    assert.deepEqual(items(), [t('tro.show')]);
    menuCommand('accept'); await wait();
    assert.match(rows()[0].textContent, /The end.*Finish it/);
    assert.match(rows()[2].textContent, new RegExp(t('tro.showHint')), 'the others stay hidden');
    view.command('accept');
    assert.deepEqual(items(), [t('help.trophy')], 'no pin: its name would leave this screen');
    closeMenu();
    set({ overlay: null }); await wait(); await open();
    assert.doesNotMatch(rows()[0].textContent, /The end/);
    set({ overlay: null });
  } finally { Object.assign(api, real); document.getElementById = was; }
});
