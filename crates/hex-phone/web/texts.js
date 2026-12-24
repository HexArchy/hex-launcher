// The words of the phone page, Russian and English here, the others in lang/ and fetched when used (docs/languages.md). The PC says which
// language Hex speaks; before pairing the phone's own counts.
const TEXTS = {
  ru: {
    connecting: 'Подключение…',
    pairTitle: 'Код с экрана',
    pairText: 'Откройте на ПК «Настройки», «Телефон» и введите код, который там показан.',
    connect: 'Подключить',
    'err.code': 'Код не подошёл. Проверьте его на экране.',
    'err.over': 'Этот код больше не действует. Покажите на ПК новый.',
    'err.full': 'Подключено слишком много телефонов. Удалите лишний на ПК.',
    'err.wait': 'Слишком много попыток. Подождите минуту.',
    'err.off': 'ПК не отвечает. Проверьте, что телефон в той же сети.',
    'err.format': 'В коде 8 букв и цифр.',
    offTitle: 'Нет связи с ПК',
    offText: 'Hex закрыт, ПК спит или телефон в другой сети.',
    retry: 'Повторить',
    remote: 'Пульт',
    games: 'Игры',
    padHint: 'Проведите, чтобы перейти. Коснитесь, чтобы выбрать.',
    padAway: 'Hex сейчас не на экране ПК',
    padClosed: 'Продолжите на ПК. Отсюда можно только вернуться назад.',
    back: 'Назад',
    volume: 'Громкость',
    mute: 'Звук',
    power: 'Питание',
    playing: 'Сейчас идёт',
    starting: 'Запускается',
    hiddenGame: 'Игра запущена',
    note: 'Заметка',
    search: 'Найти игру',
    installed: 'Установленные',
    all: 'Все',
    noGames: 'Ничего не найдено',
    play: 'Играть на ПК',
    started: 'Запускается на ПК',
    notInstalled: 'Не установлена на ПК',
    played: 'Сыграно: {t}',
    never: 'Ещё не запускали',
    close: 'Закрыть',
    sleep: 'Спящий режим',
    shutdown: 'Выключить ПК',
    askSleep: 'Перевести ПК в сон?',
    askShutdown: 'Выключить ПК?',
    askGameShutdown: 'Игра ещё запущена. Несохранённое пропадёт.',
    askGameSleep: 'Игра ещё запущена. После сна она может не продолжиться.',
    yes: 'Да',
    no: 'Нет',
    leave: 'Забыть этот ПК',
    askLeave: 'Забыть этот ПК?',
    leaveText: 'Чтобы подключиться снова, понадобится новый код.',
    confirmOnPc: 'Введено. Подтвердите на ПК.',
    typeHere: 'Текст появится на ПК',
    'no.game': 'Пока идёт игра, это недоступно',
    'no.away': 'Hex сейчас не на экране ПК',
    'no.closed': 'Продолжите на ПК',
    'no.gone': 'Этого уже нет',
    'no.slow': 'Слишком быстро',
    'no.failed': 'ПК не смог это сделать',
    hm: '{h} ч {m} мин',
    h: '{h} ч',
    m: '{m} мин',
  },
  en: {
    connecting: 'Connecting…',
    pairTitle: 'Code on the screen',
    pairText: 'On the PC open Settings, Phone and enter the code shown there.',
    connect: 'Connect',
    'err.code': 'That code did not work. Check it on the screen.',
    'err.over': 'This code is no longer valid. Show a new one on the PC.',
    'err.full': 'Too many phones are connected. Remove one on the PC.',
    'err.wait': 'Too many tries. Wait a minute.',
    'err.off': 'The PC does not answer. Check that the phone is in the same network.',
    'err.format': 'The code has 8 letters and digits.',
    offTitle: 'No connection to the PC',
    offText: 'Hex is closed, the PC is asleep or the phone is in another network.',
    retry: 'Try again',
    remote: 'Remote',
    games: 'Games',
    padHint: 'Swipe to move. Tap to choose.',
    padAway: 'Hex is not on the screen of the PC right now',
    padClosed: 'Continue on the PC. From here you can only go back.',
    back: 'Back',
    volume: 'Volume',
    mute: 'Sound',
    power: 'Power',
    playing: 'Now playing',
    starting: 'Starting',
    hiddenGame: 'A game is running',
    note: 'Note',
    search: 'Find a game',
    installed: 'Installed',
    all: 'All',
    noGames: 'Nothing found',
    play: 'Play on the PC',
    started: 'Starting on the PC',
    notInstalled: 'Not installed on the PC',
    played: 'Played: {t}',
    never: 'Not played yet',
    close: 'Close',
    sleep: 'Sleep',
    shutdown: 'Shut down the PC',
    askSleep: 'Put the PC to sleep?',
    askShutdown: 'Shut down the PC?',
    askGameShutdown: 'A game is still running. What is not saved will be lost.',
    askGameSleep: 'A game is still running. It may not go on after sleep.',
    yes: 'Yes',
    no: 'No',
    leave: 'Forget this PC',
    askLeave: 'Forget this PC?',
    leaveText: 'You will need a new code to connect again.',
    confirmOnPc: 'Typed. Confirm it on the PC.',
    typeHere: 'The text appears on the PC',
    'no.game': 'Not available while a game runs',
    'no.away': 'Hex is not on the screen of the PC right now',
    'no.closed': 'Continue on the PC',
    'no.gone': 'It is not there any more',
    'no.slow': 'Too fast',
    'no.failed': 'The PC could not do that',
    hm: '{h} h {m} min',
    h: '{h} h',
    m: '{m} min',
  },
};

let now = 'en';
export const ALL = TEXTS;
export const lang = () => now;
const MORE = ['de', 'fr', 'es', 'pt-BR'];
/** True when the words are other ones now. A language that does not load leaves English. */
export async function setLang(l) {
  let next = MORE.includes(l) || l === 'ru' ? l : 'en';
  if (!TEXTS[next]) {
    try { TEXTS[next] = (await import(`./lang/${next}.js`)).default; } catch { next = 'en'; }
  }
  const changed = next !== now;
  now = next;
  return changed;
}
/** The language of the phone, as far as Hex speaks it. */
export const phoneLang = (tag) => { const first = String(tag || '').slice(0, 2).toLowerCase(); return [...MORE, 'ru'].find((l) => l.slice(0, 2) === first) || 'en'; };
export const t = (k, v = {}) => (TEXTS[now][k] ?? TEXTS.en[k] ?? k).replace(/\{(\w+)\}/g, (_, n) => v[n] ?? '');

/** 4320 s -> "1 h 12 min" */
export function span(secs) {
  const m = Math.max(0, Math.floor(secs / 60));
  const h = Math.floor(m / 60);
  return !h ? t('m', { m }) : m % 60 ? t('hm', { h, m: m % 60 }) : t('h', { h });
}
