// What people type into the search and where it has to lead: "query -> place", the place first; "~>" among the first three. The words are in
// js/searchwords.js, the screens and actions in js/searchplaces.js. A new way to say something goes here first. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
location.hash = '#home&screens&nonotes';
const { api } = await import(ui + 'ipc.js');
const { state } = await import(ui + 'state.js');
const { setLang, i18nTables } = await import(ui + 'i18n.js');
const { learn, ROWS } = await import(ui + 'settingsindex.js');
const { findPlaces: findSettings } = await import(ui + 'searchfind.js');
const { WORDS, nameIn } = await import(ui + 'searchwords.js');
const { PLACES, ACTIONS } = await import(ui + 'searchplaces.js');

const [settings, library, env, platform, shopSettings] = await Promise.all([api.getSettings(), api.getLibrary(), api.getEnvironment(), api.platformCapabilities(), api.shopGetSettings()]);
Object.assign(state, { settings, games: library.games, launchers: library.launchers || [], env, platform, shopSettings, screen: 'home', focusId: null, dlStores: await api.downloadsStores() });
await learn();

// the twenty tasks of the audit, in the words people use for them
const TASKS = `
установить hades -> hades/install
как удалить игру ~> place/storage
перенести игру на другой диск ~> place/storage
выключить лаунчер ~> root/nav-stores
подключить геймпад ~> root/nav-gamepad
ограничить ребёнка -> root/nav-profiles
крупный текст -> screen/size
скрытые игры -> place/hidden
сохранения cyberpunk -> cyberpunk/saves
обложка elden ring -> elden/look
войти в epic -> root/nav-stores
подключить телефон ~> devices/nav-phone
два компьютера ~> devices/nav-sync
трофеи -> place/trophies
освободить место -> place/storage
параметры запуска cyberpunk -> cyberpunk/opts
выключить после загрузки -> place/shutdown
обновить ~> system/update
активировать ключ -> place/redeem
где скриншоты -> place/media
`;
const RU = `
шрифт -> screen/size
мелкий шрифт -> screen/size
увеличить буквы -> screen/size
масштаб -> screen/size
контраст -> screen/contrast
анимация -> screen/motion
автозапуск -> start/auto
трей -> start/tray
полный экран ~> screen/fs
монитор ~> screen/fs
телевизор обрезает края -> screen/edges
экранный диктор -> screen/read
тёмная тема -> pictures/theme
обои -> pictures/wall
сменить фон ~> pictures/wall
сортировка -> place/filters
сортировать -> place/filters
фильтр -> place/filters
фильтры -> place/filters
игры на двоих -> place/filters
кооператив -> place/filters
вход -> root/nav-stores
логин -> root/nav-stores
заставка ~> pictures/idle
язык -> region/lang
английский язык -> region/lang
джойстик ~> root/nav-gamepad
блютуз -> gamepad/pair
bluetooth -> gamepad/pair
вибрация -> gamepad/vib
мышь -> gamepad/mouse
дрейф стиков ~> gamepad/try
звук ~> pictures/sounds
громкость -> place/volume
наушники -> place/output
родительский контроль -> root/nav-profiles
дети -> root/nav-profiles
профиль -> root/nav-profiles
бэкап ~> backups/bk-make
резервная копия ~> backups/bk-make
синхронизация -> devices/nav-sync
облако -> devices/nav-sync
очистить кэш -> place/temp
сообщить об ошибке -> system/bug
сон -> place/sleep
уснуть -> place/sleep
спящий режим -> place/sleep
выключить компьютер -> place/shutdown
перезагрузка -> place/restart
обновление -> system/update
версия -> system/update
промокод -> place/redeem
ключ steam ~> place/redeem
скриншот -> place/media
видео -> place/media
загрузки -> place/downloads
место на диске -> place/storage
удалить игру -> place/storage
статистика -> place/stats
сколько часов наиграл ~> place/stats
достижения ~> place/trophies
друзья ~> place/friends
во что поиграть -> place/whatplay
избранное -> place/favorites
все игры ~> place/owned
библиотека ~> place/installed
добавить игру -> place/add
папка с играми -> place/folder
качество картинок ~> pictures/ai
нейросеть ~> pictures/ai
скачивать обложки -> net/art
во весь экран ~> screen/fs
ключ steam ~> store-steam/steam-key
playnite -> place/playnite
скидки -> place/deals
бесплатные игры ~> place/free
желаемое -> place/wishlist
уведомления -> menu/nav-notifications
телефон -> devices/nav-phone
аккаунты -> root/nav-stores
войти в steam -> root/nav-stores
валюта -> region/currency
удалить hades -> hades/uninstall
удали elden ring -> elden/uninstall
переместить cyberpunk -> cyberpunk/move
моды cyberpunk -> cyberpunk/mods
скрыть cyberpunk -> cyberpunk/hide
проверить файлы cyberpunk -> cyberpunk/verify
папка cyberpunk -> cyberpunk/open
cyberpunk достижения -> cyberpunk/trophies
pder ~> pictures/sounds
`;
// what the settings of Hex 0.4.9 were called
const OLD_RU = `
диагностика -> system/bug
сохранить диагностику -> system/bug
мастер настройки -> root/nav-stores
дополнительные данные -> store-steam/ach
vibepollo -> root/nav-devices
журнал обращений -> addons/nav-mcp
загрузить копию ~> backups/folder
окно и запуск -> system/nav-start
данные и копии -> system/nav-backups
`;
const OLD_EN = `
diagnostics -> system/bug
save diagnostics -> system/bug
setup wizard -> root/nav-stores
extra data -> store-steam/ach
activity log -> addons/nav-mcp
load a backup ~> backups/folder
window and startup ~> system/nav-start
data and backup -> system/nav-backups
`;
const EN = `
font -> screen/size
larger text -> screen/size
fullscreen -> screen/fs
picture quality ~> pictures/ai
neural network ~> pictures/ai
steam key ~> store-steam/steam-key
autostart -> start/auto
start with windows ~> start/auto
sort -> place/filters
filters -> place/filters
co-op -> place/filters
sign in -> root/nav-stores
login -> root/nav-stores
overscan -> screen/edges
narrator -> screen/read
dark theme -> pictures/theme
wallpaper -> pictures/wall
screensaver ~> pictures/idle
language -> region/lang
controller -> root/nav-gamepad
pair controller -> gamepad/pair
rumble -> gamepad/vib
parental controls -> root/nav-profiles
kids -> root/nav-profiles
backup ~> backups/bk-make
cloud sync -> devices/nav-sync
clear cache -> place/temp
report a bug -> system/bug
sleep -> place/sleep
shut down -> place/shutdown
reboot -> place/restart
check for updates -> system/update
update -> system/update
redeem code -> place/redeem
screenshots -> place/media
downloads -> place/downloads
free up space -> place/storage
uninstall a game -> place/storage
trophies -> place/trophies
achievements ~> place/trophies
friends ~> place/friends
favorites -> place/favorites
hidden games -> place/hidden
wishlist -> place/wishlist
add a game -> place/add
sign in to epic -> root/nav-stores
turn off steam ~> root/nav-stores
headphones -> place/output
currency -> region/currency
uninstall hades -> hades/uninstall
install control -> control/install
move elden ring to another drive -> elden/move
cyberpunk launch options -> cyberpunk/opts
elden ring cover -> elden/look
restore save cyberpunk -> cyberpunk/saves
`;
state.updCheck = { ...state.updCheck, phase: 'idle' };   // a build that updates itself has the row
const parse = (s) => s.trim().split('\n').map((l) => { const [, q, how, to] = /^(.+) ([-~])> (\S+)$/.exec(l); return [q, how === '~' ? 3 : 1, to]; });
const nameOf = (r) => {
  if (!r.page.startsWith('game:')) return r.page + '/' + r.key;
  return state.games.find((g) => 'game:' + g.id === r.page).title.toLowerCase().split(/[^a-z]/)[0] + '/' + r.key;
};
const ids = (q) => findSettings(q, 5).map(nameOf);

function check(lang, list) {
  setLang(lang);
  const missed = list.filter(([q, n, to]) => !ids(q).slice(0, n).includes(to)).map(([q, n, to]) => `${q} ${n > 1 ? '~' : '-'}> ${to}, found: ${ids(q).join(', ') || 'nothing'}`);
  console.log(`# ${lang}: ${list.length - missed.length} of ${list.length}`);
  return missed;
}

test('the twenty tasks lead where they are done', () => assert.deepEqual(check('ru', parse(TASKS)), []));
test('Russian words', () => assert.deepEqual(check('ru', parse(RU)), []));
test('English words', () => assert.deepEqual(check('en', parse(EN)), []));
test('the names of 0.4.9 still lead somewhere', () => assert.deepEqual([...check('ru', parse(OLD_RU)), ...check('en', parse(OLD_EN))], []));

test('every line has its words, and the table has no line of its own', () => {
  const labels = new Set([...Object.values(ROWS).flatMap((rows) => Object.values(rows).map((r) => r[0])), ...Object.values(PLACES).map((p) => p[0]), ...Object.values(ACTIONS).map((a) => a[0])]);
  assert.deepEqual(Object.keys(WORDS).filter((k) => !labels.has(k)), []);
  assert.deepEqual([...labels].filter((k) => !(k in WORDS) && !Object.values(ROWS).some((rows) => Object.values(rows).some((r) => r[0] === k && typeof r[1] === 'string'))), []);
  const { ru, en } = i18nTables();
  for (const k of labels) assert.ok(ru[k] && en[k], k);
});

test('a title is no setting, and an action names its game', () => {
  setLang('en');
  for (const q of ['dark souls', 'half-life', 'elden ring', 'stardew valley', 'red dead', 'ведьмак 3', 'portal 2', 'hello neighbor', '', '  ', 'e', '123']) assert.deepEqual(ids(q), [], q);
  const [r] = findSettings('uninstall elden ring');
  assert.deepEqual([r.where, r.named, typeof r.run], ['ELDEN RING', true, 'function']);
  assert.deepEqual(ids('install elden ring').filter((x) => x === 'elden/install'), [], 'it is installed');
  for (const q of ['game', 'steam', 'игры', 'screen', 'show']) assert.ok(findSettings(q).length <= 5, q);
  assert.deepEqual(['play hades', 'как установить the witcher', 'hades', 'играть', 'buy'].map(nameIn), ['hades', 'witcher', '', '', '']);
});

test('a place says when its own name was typed: games that only sound like it give way (views/search.js)', () => {
  setLang('ru');
  assert.deepEqual(['аккаунт', 'логин', 'шрифт', 'аккаунт дота'].map((q) => !!findSettings(q)[0]?.exact), [true, true, false, false]);
});

test('without a name it is the game the search was opened over', () => {
  const g = state.games.find((x) => x.title === 'Cyberpunk 2077');
  Object.assign(state, { screen: 'page', pageId: g.id });
  assert.ok(ids('launch options').includes('cyberpunk/opts'));
  assert.equal(findSettings('launch options')[0].named, false);
  Object.assign(state, { screen: 'home', pageId: null });
  assert.deepEqual(ids('launch options').filter((x) => x.endsWith('/opts')), []);
});

test('a result opens the right place and does nothing itself', async () => {
  setLang('ru');
  const { overlay, manageId } = state, asked = [];
  const real = { ...api };
  for (const k of Object.keys(api)) if (/uninstall|remove|install|hide|power|quit|sleep/i.test(k)) api[k] = async () => { asked.push(k); };
  const go = async (q) => { findSettings(q)[0].run({ q, id: '' }); await new Promise((r) => setTimeout(r, 200)); };
  await go('трофеи cyberpunk');
  await go('моды cyberpunk');
  assert.equal(state.overlay, 'manage');
  assert.equal(state.games.find((g) => g.id === state.manageId).title, 'Cyberpunk 2077');
  await go('скрыть elden ring'); await go('удалить elden ring');
  assert.deepEqual([state.overlay, asked], ['manage', []]);
  assert.ok(!state.games.find((g) => g.title === 'ELDEN RING').hidden);
  await go('скрытые игры');
  assert.deepEqual([state.screen, state.segment], ['library', 'hidden']);
  Object.assign(api, real);
  Object.assign(state, { overlay, manageId, screen: 'home' });
});

test('a child finds what it may open', () => {
  const { family } = state;
  state.family = { ...(family || {}), child: true };
  for (const q of ['удалить elden ring', 'сохранения cyberpunk', 'скидки', 'желаемое', 'место на диске', 'друзья', 'промокод', 'обновление', 'родительский контроль для steam', 'выключить лаунчер', 'войти в steam', 'моды cyberpunk', 'установить hades'])
    assert.ok(!findSettings(q).some((r) => r.page.startsWith('game:') || (r.page === 'root' && !['nav-profiles', 'nav-window', 'quit', 'nav-notifications', 'nav-gamepad'].includes(r.key))
      || (r.page === 'place' && !['whatplay', 'stats', 'media', 'installed', 'owned', 'favorites', 'hidden', 'sleep', 'shutdown', 'restart', 'quit', 'volume', 'output'].includes(r.key))), q + ': ' + ids(q));
  assert.equal(ids('статистика')[0], 'place/stats');
  assert.equal(ids('шрифт')[0], 'screen/size');
  state.family = family;
});

test('a build without updates leads to its version line', () => {
  const was = state.updCheck;
  state.updCheck = { ...was, phase: 'none' };
  try { assert.equal(ids('check for updates')[0], 'system/about'); assert.ok(!ids('check for updates').includes('system/update')); } finally { state.updCheck = was; }
});
