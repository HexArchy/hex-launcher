// The pages below "Manage game" on the mocks: where a menu starts, what stands first, what is said while Hex works.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/';
location.hash = '#home/0&mods=warn&syncon';
const { api, onLibraryChanged } = await import(ui + 'js/ipc.js');
const { state, set, setLibrary } = await import(ui + 'js/state.js');
const { t } = await import(ui + 'js/i18n.js');
const { closeMenu, menuCommand } = await import(ui + 'js/parts/menu.js');

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
Object.getPrototypeOf(app).animate = () => ({});
Object.assign(state, { settings: await api.getSettings(), platform: await api.platformCapabilities(), env: await api.getEnvironment(), steamAcc: await api.steamAccounts() });
setLibrary(await api.getLibrary());
const menu = document.createElement('div');
menu.setAttribute('id', 'menu');
menu.after = () => {};
app.append(menu);

/** One page of its own; `command` is what a key does there. */
async function page(name, mount) {
  const root = document.createElement('div');
  app.append(root);
  const view = (await import(`${ui}js/views/${name}.js`))[mount](root);
  const row = (key) => root.querySelectorAll('.st-row').find((r) => r.dataset.key === key);
  return {
    root, row, command: view.command,
    keys: () => root.querySelectorAll('.st-row').map((r) => r.dataset.key),
    lines: () => [...root.querySelectorAll('.st-info'), ...root.querySelectorAll('.st-head')].map((r) => r.textContent),
    focused: () => root.querySelectorAll('.st-row').find((r) => r.classList.contains('on'))?.dataset.key,
    text: (key, cls) => { const e = row(key).querySelector(cls); return e.hidden ? '' : e.textContent; },
    open: async (id, ms = 500) => { closeMenu(); set({ overlay: null }); set({ manageId: id, overlay: name }); await wait(ms); },
  };
}
const item = () => menu.querySelectorAll('.menu-item').find((r) => r.classList.contains('on'));
const steam = state.games.find((g) => g.source === 'steam' && g.installed && !g.away);
const saves = await page('saves', 'mountSaves'), manage = await page('manage', 'mountManage');

test('a menu that shows a choice starts on it: a second press changes nothing', async () => {
  await manage.open(state.games.find((g) => g.rating && g.rating < 5 || !g.rating).id, 100);
  manage.row('rating').click();
  assert.equal(item().getAttribute('aria-checked'), 'true');
  closeMenu();
});

test('a GOG game with several starts: chosen by name, the user\'s own arguments stay', async () => {
  const id = state.games.find((g) => g.source === 'gog' && g.installed && !g.away && g.installDir).id;
  const values = () => [manage.text('exe', '.st-v'), manage.text('args', '.st-v')], none = t('lo.none');
  const choose = async (label) => {
    manage.row('exe').click();
    const items = menu.querySelectorAll('.menu-item'), named = items.map((r) => { const desc = r.querySelector('small'), all = r.querySelector('.menu-lbl').textContent; return desc ? all.slice(0, -desc.textContent.length) : all; });
    items[named.indexOf(label)].click();
    await wait(30);
    return named;
  };
  await manage.open(id, 100);
  manage.row('opts').click();
  const o = await api.getLaunchOptions(id);
  assert.deepEqual(values(), [t('lo.auto'), none]);
  await api.setLaunchOptions(id, '-mine', null, false);
  await manage.open(id, 100);
  if (manage.row('opts')) manage.row('opts').click();
  const list = await choose('DirectX 12');
  assert.deepEqual(list.slice(0, 3), [t('lo.auto'), 'DirectX 12', 'Settings']);
  assert.ok(!list.includes(o.exes[0]) && list.includes(o.exes[1]) && new Set(list).size === list.length, String(list));
  assert.deepEqual(values(), ['DirectX 12', '-dx12 -mine']);
  await choose('DirectX 12');
  assert.deepEqual(values(), ['DirectX 12', '-dx12 -mine'], 'not twice');
  await choose('Settings');
  assert.deepEqual(values(), ['Settings', '-mine']);
  await choose('DirectX 12');
  manage.row('exe').click();
  assert.equal(item().getAttribute('aria-checked'), 'true');
  assert.ok(item().textContent.includes('DirectX 12') && item().textContent.includes('-dx12'));
  closeMenu();
  await choose(o.exes[1]);
  assert.deepEqual(values(), [o.exes[1], '-mine']);
  await choose('DirectX 12');
  await choose(t('lo.auto'));
  assert.deepEqual(values(), [t('lo.auto'), '-mine']);
  assert.deepEqual([(await api.getLaunchOptions(id)).exe, (await api.getLaunchOptions(id)).args], [null, '-mine']);
  await api.setLaunchOptions(id, '', null, false);
});

test('the warning about mods does not open on the row that removes it for good', async () => {
  const mods = await page('mods', 'mountMods');
  await mods.open(steam.id, 700);
  assert.equal(mods.focused(), 'play');
  assert.equal(mods.keys().at(-1), 'seen');
  assert.equal(mods.root.querySelectorAll('.st-head').at(-1).textContent, t('mods.warning'), 'it is no mod');
});

test('saves: the copies stand before the folders, and a restore shows on its copy', async () => {
  await saves.open('gog:1207658924');
  assert.deepEqual(saves.keys().slice(0, 4), ['now', 'auto', 'travel', 'b-3-auto']);
  assert.ok(!saves.row('keep'), 'how many are kept is for all games: Settings > Backups');
  const at = (k) => saves.keys().findIndex((x) => x.startsWith(k));
  assert.ok(at('dir') < at('p-') && saves.keys().at(-1) === 'add', String(saves.keys()));
  for (const all of [false, true]) {
    if (all) saves.row('all').click();
    saves.row('b-3-auto').click();
    menuCommand('accept');   // Restore
    menu.querySelectorAll('.menu-item')[1].click();   // Yes
    await wait(50);
    assert.equal(saves.text('b-3-auto', '.st-v'), t('sv.restoring'));
    if (!all) assert.equal(saves.text('now', '.st-v'), '');
    await wait(1500);
    assert.equal(saves.text('b-3-auto', '.st-v'), '', 'over');
  }
});

test('saves: a folder the store names says so, and a game whose saves Xbox keeps has nothing to do', async () => {
  await saves.open('gog:1207658924');
  assert.ok(saves.text(saves.keys().find((k) => k.startsWith('p-')), '.st-d').includes(t('sv.by.gog')));
  const xbox = state.games.find((g) => g.source === 'xbox').id, shown = () => saves.root.querySelector('.st-list').hidden !== true;
  await saves.open(xbox);
  assert.ok(saves.root.textContent.includes(t('sv.xbox')) && saves.root.textContent.includes(t('sv.xboxHint')) && !shown(), saves.root.textContent);
  // a copy from before: the page lists it, and says the same where the folders stand
  const ask = api.savesInfo;
  for (const [change, title, lines] of [[{ backups: [{ id: '1-auto', at: 1, kind: 'auto', bytes: 1, files: 1 }] }, '', 'sv.xbox'], [{ cloud: { name: 'Xbox', sure: false } }, 'sv.none', '']]) {
    api.savesInfo = async (id) => ({ ...await ask(id), ...change });
    try { await saves.open(xbox); } finally { api.savesInfo = ask; }
    if (title) { const said = saves.root.querySelector('.empty-page').textContent; assert.ok(said.includes(t(title)) && !said.includes(t('sv.xbox')), said); }
    if (lines) assert.ok(shown() && saves.lines().some((l) => l.includes(t(lines))), String(saves.lines()));
  }
});

test('screen and sound: what is worth turning on stands in its own row', async () => {
  const screen = await page('gamescreen', 'mountGameScreen');
  await screen.open(steam.id, 100);
  assert.deepEqual(screen.lines(), [t('gs.about')]);
  assert.deepEqual(screen.keys(), ['screen', 'mode', 'hdr', 'sound', 'plan']);
  assert.equal(screen.text('hdr', '.st-d'), t('gs.tip.hdrHint'));
  screen.row('hdr').click();
  await wait(50);
  assert.equal(screen.text('hdr', '.st-d'), t('gs.hdrHint'));
  assert.deepEqual(screen.lines(), [t('gs.about')]);
  // everything back at once: only after a question that starts on "Cancel"
  const pref = async () => (await api.displayInfo(steam.id)).pref;
  screen.row('reset').click();
  assert.equal(item().textContent, t('ask.cancel'));
  menuCommand('accept');
  await wait(50);
  assert.equal((await pref()).hdr, true);
  screen.row('reset').click();
  menu.querySelectorAll('.menu-item')[1].click();
  await wait(50);
  assert.ok(!screen.row('reset') && !((await pref()) || {}).hdr);
});

test('launch arguments are cleared where they are typed', async () => {
  const { isAskOpen } = await import(ui + 'js/parts/ask.js');
  await manage.open(steam.id, 300);
  manage.row('opts').click();
  const type = async (text) => {
    manage.row('args').click();
    await wait(20);
    const field = app.querySelector('input');
    field.value = text;
    app.querySelector('.ask-ok').click();
    await wait(300);
    assert.equal(isAskOpen(), false);
  };
  await type('-windowed');
  assert.equal(manage.text('args', '.st-v'), '-windowed');
  assert.equal(manage.row('reset'), undefined);
  await type('');
  assert.equal(manage.text('args', '.st-v'), t('lo.none'));
});

test('a game with two versions has a row that names their stores, the others keep joining behind "More..."', async () => {
  await manage.open(state.games.find((g) => g.copies && g.installed).id, 300);
  assert.equal(manage.text('copies', '.st-l'), t('cp.row'));
  assert.equal(manage.text('copies', '.st-v'), 'Steam, GOG');
  await manage.open(steam.id, 300);
  assert.ok(!manage.row('copies'));
  assert.ok(!manage.text('more', '.st-d').startsWith(t('cp.join').slice(0, 5)));
});

test('a version shown as a game of its own comes back with one key, and the chosen one still starts', async () => {
  const copies = await page('copies', 'mountCopies');
  onLibraryChanged(setLibrary);
  const tile = state.games.find((g) => g.copies && g.installed && g.copies.every((c) => c.installed));
  const [front, other] = tile.copies.map((c) => c.id);
  const now = async () => (await api.gameCopies(front)).map((c) => [c.id, c.front, c.preferred]);
  for (const [chosen, leaves] of [[null, front], [null, other], [other, other], [other, front]]) {
    if (chosen) await api.setPreferredCopy(chosen, true);
    await copies.open(front, 100);
    const was = await now(), n = state.games.length;
    copies.row('c-' + leaves).querySelector('.st-more').click();
    menu.querySelectorAll('.menu-item').find((r) => r.textContent === t('cp.separate')).click();
    await wait(50);
    assert.equal(state.games.length, n + 1);
    assert.equal(state.overlay, 'manage', 'nothing to choose from any more');
    assert.ok(state.undo);
    manage.command('undo');
    await wait(50);
    assert.equal(state.games.length, n);
    assert.deepEqual(await now(), was);
  }
});

test('Back from the mods leads to where they were opened', async () => {
  const mods = await page('mods', 'mountMods'), { openMods } = await import(ui + 'js/views/mods.js');
  set({ overlay: null });
  const { launchHelp } = await import(ui + 'js/actions.js');
  const failed = () => { launchHelp(steam.id, true, 'the chosen mod setup is not there'); assert.equal(item().textContent, t('mods.title')); menuCommand('accept'); };
  failed();
  assert.equal(state.overlay, 'mods');
  failed();   // once more, on that very screen: Back still leaves it
  mods.command('back');
  assert.equal(state.overlay, null);
  openMods(steam.id);
  mods.command('back');
  assert.equal(state.overlay, 'manage');
  set({ overlay: null });
});
