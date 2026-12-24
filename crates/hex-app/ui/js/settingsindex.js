// The settings by name: the one place that says what a row is called, where it stands, when this system has it and what else people type for
// it. The pages (views/settings.js) take the label and the condition of their rows from here, the search (views/search.js) finds them here.
// A row that is added to a page needs its line here: tests/js/settingsindex.test.mjs compares the two.
import { state, feature, isChild } from './state.js';
import { t } from './i18n.js';
import { normalize } from './util.js';
import { leftRows } from './parts/rows.js';
import { shopSources } from './shop.js';
import { askDisplays, fullScreenChoice } from './displays.js';
import { askPadMouse, padMouseUsable, lightBarPad, readPads } from './pads.js';

const friendsOn = () => !!(state.friendsCfg && state.friendsCfg.enabled);
const shop = () => state.shopSettings || { region: 'RU' };
const catalogue = (k) => (shop().sources || {})[k] !== false;

/**
 * page -> row -> [label, words, condition]. `words`: Russian and English, separated by spaces, only what the label does not say itself.
 * The rows of `root` that start with "nav-" are the pages. `condition`: whether this system has the
 * row right now.
 */
export const ROWS = {
  root: {
    'nav-launchers': ['set.cat.launchers', 'steam epic gog игры games'],
    'nav-accounts': ['set.cat.accounts', 'вход логин войти login sign'],
    'nav-friends': ['set.cat.friends', 'онлайн online'],
    'nav-shop': ['set.cat.shop', 'скидки deals'],
    'nav-addons': ['set.cat.addons', 'плагины расширения моды plugins extensions'],
    'nav-mcp': ['set.cat.mcp', 'claude chatgpt нейросеть', () => feature('mcp')],
    'nav-phone': ['set.cat.phone', 'смартфон пульт android iphone remote', () => feature('phone')],
    'nav-home': ['set.cat.home', 'главный экран ряды порядок rows order'],
    'nav-pictures': ['set.cat.pictures', 'внешний вид appearance'],
    'nav-language': ['set.cat.language', 'english русский перевод translation'],
    'nav-window': ['set.cat.window', 'экран дисплей display screen'],
    'nav-gamepad': ['set.cat.gamepad', 'контроллер джойстик gamepad joystick xbox dualsense'],
    'nav-profiles': ['set.cat.profiles', 'семья родители family parents pin'],
    'nav-data': ['set.cat.data', 'бэкап'],
    update: ['upd.check', 'обновить обновление версия update version upgrade', () => state.updCheck.phase !== 'none'],
    quit: ['set.cat.quit', 'закрыть close quit'],
  },
  launchers: {
    'lib-now': ['set.lib.now', 'сканировать обновить поиск rescan refresh scan'],
    'lib-start': ['set.lib.rescan', 'сканировать refresh scan'],
    hidden: ['set.lib.hidden', 'спрятанные', () => !(state.family && state.family.hidden)],
    outside: ['set.d.outside', 'время слежение track'],
    hltb: ['set.x.hltb', 'hltb howlongtobeat length'],
    report: ['set.l.report', 'не найдена missing'],
  },
  friends: {
    master: ['wz.f.master', 'список list'],
    social: ['soc.set', 'позвать invite', friendsOn],
    'social-card': ['soc.setCard', 'карточка card', () => friendsOn() && state.friendsCfg.social],
  },
  accounts: {
    ach: ['set.x.ach', 'трофеи trophies'],
    profile: ['set.x.profile', ''],
    'steam-key': ['wz.f.key', 'ключ api'],
  },
  pictures: {
    theme: ['set.p.theme', 'тёмная чёрная цвет dark black colour color'],
    accent: ['set.p.accent', 'цвет colour color'],
    wall: ['set.p.wall', 'фон картинка background'],
    idle: ['set.w.idle', 'заставка скринсейвер бездействие screensaver saver'],
    steam: ['set.p.steam', 'картинки арт art images'],
    bytitle: ['set.p.title', 'обложки арт covers art', () => state.settings.downloadArt !== false],
    ai: ['set.p.ai', 'качество upscale ai'],
    comp: ['set.p.net', 'скачать download upscale ai'],
  },
  shop: {
    region: ['set.shop.region', 'страна country'],
    currency: ['set.shop.currency', 'валюта рубли доллары currency'],
    risky: ['set.shop.risky', 'plati ключи keys', () => !!shopSources(shop()).plati],
    gog: ['set.shop.gog', '', () => catalogue('gog')],
    epic: ['set.shop.epic', '', () => catalogue('epic')],
  },
  window: {
    fs: ['set.w.fullscreen', 'полный полноэкранный f11 fullscreen', () => feature('windowed')],
    screen: ['set.w.where', 'монитор телевизор дисплей monitor tv display', () => feature('windowed') && fullScreenChoice().offered],
    auto: ['set.w.autostart', 'автозапуск автозагрузка autostart startup boot', () => feature('windowed')],
    start: ['set.w.start', 'запуск свёрнутым геймпад startup minimized controller', () => feature('windowed')],
    tray: ['set.w.tray', 'закрыть свернуть значок фон close background', () => feature('tray')],
    scale: ['set.w.scale', 'масштаб крупнее мельче scale zoom dpi'],
    edges: ['set.w.edges', 'телевизор обрезает рамка отступ overscan tv crop margin'],
    text: ['set.w.text', 'шрифт буквы крупнее font letters'],
    contrast: ['set.w.contrast', 'зрение яркость accessibility'],
    read: ['set.w.read', 'голос диктор речь voice narrator speech accessibility'],
    motion: ['set.w.motion', 'анимация animation accessibility'],
  },
  gamepad: {
    try: ['ctl.try', 'тест кнопки test buttons'],
    pair: ['pp.row', 'bluetooth блютус pair', () => feature('bluetooth')],
    confirm: ['ctl.confirm', 'крестик кружок поменять swap cross circle'],
    dead: ['ctl.dead', 'дрейф drift'],
    mouse: ['ctl.mouse', 'мышь курсор указатель cursor pointer', padMouseUsable],
    vib: ['set.g.vib', 'отдача haptics rumble', () => feature('haptics')],
    sounds: ['snd.row', 'громкость sound audio volume'],
    light: ['set.g.light', 'цвет led lightbar', () => lightBarPad() || (state.settings.lightBar || 'keep') !== 'keep'],
  },
  notifications: {
    toast: ['set.n.toast', 'всплывающие сообщения popup messages', () => feature('notifications')],
    updates: ['set.n.updates', 'патчи patches'],
  },
  profiles: {
    addchild: ['fam.add.kid', 'родительский контроль ребёнок дети ограничения parental controls child kids limits'],
  },
  data: {
    'bk-make': ['bk.make', 'бэкап сохранить backup save'],
    'bk-restore': ['set.cat.restore', 'вернуть бэкап backup'],
    'bk-sync': ['set.cat.sync', 'облако cloud onedrive icloud dropbox'],
    saves: ['set.d.saves', 'сейвы бэкап backup'],
    'nav-setup': ['set.setup.run', 'мастер wizard'],
    cache: ['set.d.clear', 'место память space'],
    bug: ['bug.report', 'баг поддержка отчёт support'],
  },
};
/** What a child profile keeps of Settings: how Hex looks and feels, its own numbers and the way to other profiles (the backend refuses the rest). */
const CHILD_KEEPS = new Set(['nav-whatplay', 'nav-stats', 'nav-notifications', 'nav-home', 'nav-pictures', 'nav-language', 'nav-window', 'nav-gamepad', 'nav-profiles', 'quit', 'about']);
const CHILD_HAS_NOT = { profiles: ['addchild'], pictures: ['wall', 'steam', 'bytitle', 'ai', 'comp', 'remove'], window: ['auto', 'tray', 'screen'], gamepad: ['mouse', 'pair'], notifications: ['toast', 'updates', 'about'] };
const childKeeps = (page, key) => (page === 'root' ? CHILD_KEEPS.has(key) : !(CHILD_HAS_NOT[page] || []).includes(key));

const entry = (page, key) => (ROWS[page] || {})[key];
/** Whether this system and this profile have the row. A row nobody listed is its page's own business. */
export function has(page, key) {
  const e = entry(page, key);
  return (!isChild() || childKeeps(page, key)) && (!e || !e[2] || !!e[2]());
}
/** The rows of a page as they are shown: named from here, without those this system or profile does not have. */
export const named = (page, rows) => rows.filter((r) => r.kind === 'head' || has(page, r.key)).map((r) => (r.label == null && entry(page, r.key) ? { ...r, label: t(entry(page, r.key)[0]) } : r));

/** What the conditions above need to know about this PC and nobody has asked yet. The pages ask for themselves. */
export const learn = () => Promise.all([askDisplays(), readPads(), isChild() ? null : askPadMouse()]).catch((e) => console.error(e));

const words = (s) => normalize(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
const CJK = /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;

/**
 * The settings that match what was typed, the best first: [{ page, key, label, where }]. Every typed word has to begin a word of the label or
 * of the list above. A name that begins with it comes first, then one that has it, then the words. Less than three letters match too much.
 */
export function findSettings(query, max = 3) {
  const q = words(query), whole = q.join(' ');
  if (whole.length < (CJK.test(whole) ? 2 : 3)) return [];
  const hits = [];
  for (const [page, rows] of Object.entries(ROWS)) for (const { key } of leftRows(Object.keys(rows).map((k) => ({ key: k })))) {
    const [label, extra] = rows[key], name = t(label), own = words(name), all = [...own, ...words(extra)];
    // Chinese and Japanese put no spaces between words
    const begins = (list, w) => list.some((x) => x.startsWith(w) || (CJK.test(w) && x.includes(w)));
    if (!q.every((w) => begins(all, w)) || !has(page, key) || (page !== 'root' && !has('root', 'nav-' + page))) continue;
    hits.push({ page, key, label: name, where: page === 'root' ? '' : t('set.cat.' + page), rank: own.join(' ').startsWith(whole) ? 0 : q.every((w) => begins(own, w)) ? 1 : 2 });
  }
  return hits.sort((a, b) => a.rank - b.rank).slice(0, max).map(({ rank: _, ...x }) => x);
}
