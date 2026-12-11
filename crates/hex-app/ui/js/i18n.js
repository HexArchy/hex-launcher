// The only place with user-visible strings. t('key', {n: 3}) -> text in the current language (ru / en).
// Language: settings.language ("auto" follows the system), applied once at boot; changing it reloads the UI.

const ru = {
  // top bar / tabs
  'tab.all': 'Все', 'top.search': 'Поиск', 'top.settings': 'Настройки', 'top.fullscreen': 'Во весь экран', 'top.window': 'Оконный режим',
  'top.launchers': 'Лаунчеры', 'win.min': 'Свернуть', 'win.max': 'Развернуть', 'win.restore': 'Восстановить', 'win.close': 'Закрыть',
  // home
  'home.games': 'Игры', 'tile.launcher': 'Лаунчер', 'tile.library': 'Библиотека', 'home.libraryTitle': 'Библиотека игр',
  'home.launchers': 'Лаунчеры', 'home.openApp': 'Открыть {app}', 'home.gamesCount': '{n} {games}', 'home.more': 'Подробнее',
  'home.empty': 'Игры пока не найдены', 'home.emptyHint': 'Откройте библиотеку или запустите мастер настройки в параметрах',
  // play
  'play.play': 'Играть', 'play.install': 'Установить', 'play.launching': 'Запускаю...', 'play.running': 'В игре', 'play.more': 'Ещё',
  // info
  'info.time': 'Время в игре', 'info.last': 'Последний запуск', 'info.size': 'Размер', 'info.folder': 'Папка', 'info.launcher': 'Лаунчер',
  'info.notInstalled': 'Не установлена', 'info.details': 'Сведения',
  'fmt.never': 'Не играли', 'fmt.neverLaunched': 'Ещё не запускали', 'fmt.justNow': 'Только что', 'fmt.minAgo': '{n} мин назад',
  'fmt.min': '{n} мин', 'fmt.hm': '{h} ч {m} мин', 'fmt.h': '{h} ч', 'fmt.yesterday': 'Вчера',
  'fmt.hoursAgo': '{n} {w} назад', 'fmt.daysAgo': '{n} {w} назад', 'fmt.monthsAgo': '{n} {w} назад', 'fmt.yearsAgo': '{n} {w} назад',
  'u.hour': 'час|часа|часов', 'u.day': 'день|дня|дней', 'u.month': 'месяц|месяца|месяцев', 'u.year': 'год|года|лет', 'u.game': 'игра|игры|игр',
  'size.gb': 'ГБ', 'size.mb': 'МБ',
  // menu
  'menu.page': 'Страница игры', 'menu.fav': 'В избранное', 'menu.unfav': 'Убрать из избранного', 'menu.folder': 'Открыть папку игры',
  'menu.hide': 'Скрыть из библиотеки', 'menu.show': 'Показать в библиотеке', 'menu.openApp': 'Открыть {app}',
  // library
  'lib.title': 'Библиотека игр', 'lib.installed': 'Установленные', 'lib.all': 'Все игры', 'lib.favorites': 'Избранное',
  'lib.sort': 'Сортировка', 'lib.launcher': 'Лаунчер', 'lib.allLaunchers': 'Все',
  'sort.recent': 'Недавние', 'sort.name': 'По названию', 'sort.time': 'По времени в игре', 'sort.size': 'По размеру',
  'lib.emptyInstalled': 'Установленных игр пока нет', 'lib.emptyAll': 'Игр не найдено', 'lib.emptyFav': 'В избранном пока ничего нет',
  'lib.notInstalled': 'Не установлена',
  // search
  'search.placeholder': 'Поиск игр', 'search.none': 'Ничего не найдено',
  // settings
  'set.title': 'Настройки', 'set.language': 'Язык', 'set.lang.auto': 'Как в системе', 'set.fullscreen': 'Во весь экран (F11)',
  'set.rescan': 'Обновлять библиотеку при запуске', 'set.hidden': 'Показывать скрытые игры', 'set.motion': 'Уменьшить анимации',
  'set.art': 'Загружать обложки и фоны из Steam', 'set.ai': 'Улучшение фонов нейросетью', 'set.aiInstall': 'Установить улучшение фонов',
  'set.refresh': 'Обновить библиотеку', 'set.scanning': 'Сканирую...', 'set.wizard': 'Мастер настройки', 'set.wizardRun': 'Запустить заново',
  'set.close': 'Закрыть Hex Launcher', 'set.on': 'Вкл', 'set.off': 'Выкл', 'set.remove': 'Удалить компонент улучшения',
  'set.downloading': 'Скачивается {p}%', 'set.failed': 'Не удалось: {e}', 'set.needInstall': 'Не установлено',
  // toast / actions
  'toast.playFail': 'Не удалось запустить «{t}»', 'toast.installOpen': 'Открываю установку «{t}»', 'toast.installFail': 'Не удалось открыть установку «{t}»',
  'toast.launcherFail': 'Не удалось открыть {app}', 'toast.folderFail': 'Папка игры недоступна', 'toast.favFail': 'Не удалось изменить избранное',
  'toast.hidden': '«{t}» скрыта из библиотеки', 'toast.unhidden': '«{t}» снова видна', 'toast.hideFail': 'Не удалось изменить видимость',
  'toast.refreshed': 'Библиотека обновлена', 'toast.refreshFail': 'Не удалось обновить библиотеку', 'toast.saveFail': 'Не удалось сохранить настройки',
  'toast.compFail': 'Не удалось загрузить компонент', 'fatal': 'Не удалось запустить интерфейс:',
  // launchers
  'src.custom': 'Свои игры', 'src.customShort': 'Свои', 'app.custom': 'лаунчер',
  // wizard
  'wz.next': 'Далее', 'wz.back': 'Назад', 'wz.skip': 'Пропустить', 'wz.start': 'Начать', 'wz.step': 'Шаг {i} из {n}',
  'wz.welcome': 'Добро пожаловать в Hex Launcher', 'wz.welcomeText': 'Все ваши игры из Steam, Epic Games, EA, GOG, Riot и других лаунчеров на одном экране. Настроим всё за минуту.',
  'wz.language': 'Язык интерфейса',
  'wz.found': 'Ваши лаунчеры', 'wz.foundText': 'Hex Launcher только читает списки игр. Ничего не запускает и не требует входа в аккаунты.',
  'wz.scanning': 'Ищу...', 'wz.notFound': 'Не найден', 'wz.foundN': 'Найден, {n} {games}', 'wz.foundNone': 'Найден, игр нет',
  'wz.foundNote': 'Лаунчеры, которых нет на этом компьютере, просто не показываются.',
  'wz.art': 'Обложки и фоны', 'wz.artText': 'Чтобы главный экран выглядел красиво, Hex Launcher может загрузить обложки, логотипы и фоны высокого разрешения с серверов Steam. Передаётся только номер игры: ни аккаунта, ни данных о вас.',
  'wz.artYes': 'Загружать арт из Steam (рекомендуется)', 'wz.artNo': 'Только то, что уже есть на компьютере',
  'wz.ai': 'Улучшение фонов', 'wz.aiText': 'Необязательный компонент Real-ESRGAN (ncnn Vulkan) увеличивает фоны низкого разрешения нейросетью прямо на вашей видеокарте. Нужна видеокарта с Vulkan. Файл с GitHub проекта Real-ESRGAN, проверяется по контрольной сумме, занимает около {mb} МБ и в любой момент удаляется в настройках.',
  'wz.aiInstall': 'Скачать и включить', 'wz.aiBusy': 'Скачиваю... {p}%', 'wz.aiReady': 'Установлено и включено', 'wz.aiFail': 'Не удалось скачать: {e}', 'wz.aiRetry': 'Повторить',
  'wz.aiLater': 'Не сейчас. Можно включить позже в настройках.', 'wz.aiOn': 'Включить улучшение', 'wz.aiWithout': 'Без нейросети фоны всё равно слегка улучшаются обычным масштабированием.',
  'wz.done': 'Всё готово', 'wz.doneText': 'Управление: стрелки и Enter, Esc назад, F11 полный экран, просто начните печатать для поиска. Геймпад: A играть, B назад, LB и RB переключают лаунчеры.',
  'wz.doneArt': 'Арт загружается в фоне, главный экран будет хорошеть по мере загрузки.',
  // sources
  'wz.hint': 'Enter, чтобы продолжить',
};

const en = {
  'tab.all': 'All', 'top.search': 'Search', 'top.settings': 'Settings', 'top.fullscreen': 'Full screen', 'top.window': 'Windowed',
  'top.launchers': 'Launchers', 'win.min': 'Minimise', 'win.max': 'Maximise', 'win.restore': 'Restore', 'win.close': 'Close',
  'home.games': 'Games', 'tile.launcher': 'Launcher', 'tile.library': 'Library', 'home.libraryTitle': 'Game Library',
  'home.launchers': 'Launchers', 'home.openApp': 'Open {app}', 'home.gamesCount': '{n} {games}', 'home.more': 'More',
  'home.empty': 'No games found yet', 'home.emptyHint': 'Open the library or run the setup wizard from settings',
  'play.play': 'Play', 'play.install': 'Install', 'play.launching': 'Launching...', 'play.running': 'In game', 'play.more': 'More',
  'info.time': 'Time played', 'info.last': 'Last played', 'info.size': 'Size', 'info.folder': 'Folder', 'info.launcher': 'Launcher',
  'info.notInstalled': 'Not installed', 'info.details': 'Details',
  'fmt.never': 'Never played', 'fmt.neverLaunched': 'Not launched yet', 'fmt.justNow': 'Just now', 'fmt.minAgo': '{n} min ago',
  'fmt.min': '{n} min', 'fmt.hm': '{h} h {m} min', 'fmt.h': '{h} h', 'fmt.yesterday': 'Yesterday',
  'fmt.hoursAgo': '{n} {w} ago', 'fmt.daysAgo': '{n} {w} ago', 'fmt.monthsAgo': '{n} {w} ago', 'fmt.yearsAgo': '{n} {w} ago',
  'u.hour': 'hour|hours|hours', 'u.day': 'day|days|days', 'u.month': 'month|months|months', 'u.year': 'year|years|years', 'u.game': 'game|games|games',
  'size.gb': 'GB', 'size.mb': 'MB',
  'menu.page': 'Game page', 'menu.fav': 'Add to favourites', 'menu.unfav': 'Remove from favourites', 'menu.folder': 'Open game folder',
  'menu.hide': 'Hide from library', 'menu.show': 'Show in library', 'menu.openApp': 'Open {app}',
  'lib.title': 'Game Library', 'lib.installed': 'Installed', 'lib.all': 'All games', 'lib.favorites': 'Favourites',
  'lib.sort': 'Sort', 'lib.launcher': 'Launcher', 'lib.allLaunchers': 'All',
  'sort.recent': 'Recent', 'sort.name': 'By name', 'sort.time': 'By time played', 'sort.size': 'By size',
  'lib.emptyInstalled': 'No installed games yet', 'lib.emptyAll': 'No games found', 'lib.emptyFav': 'No favourites yet',
  'lib.notInstalled': 'Not installed',
  'search.placeholder': 'Search games', 'search.none': 'Nothing found',
  'set.title': 'Settings', 'set.language': 'Language', 'set.lang.auto': 'System default', 'set.fullscreen': 'Full screen (F11)',
  'set.rescan': 'Rescan library on start', 'set.hidden': 'Show hidden games', 'set.motion': 'Reduce motion',
  'set.art': 'Download covers and backgrounds from Steam', 'set.ai': 'AI background enhancement', 'set.aiInstall': 'Install background enhancement',
  'set.refresh': 'Refresh library', 'set.scanning': 'Scanning...', 'set.wizard': 'Setup wizard', 'set.wizardRun': 'Run again',
  'set.close': 'Quit Hex Launcher', 'set.on': 'On', 'set.off': 'Off', 'set.remove': 'Remove enhancement component',
  'set.downloading': 'Downloading {p}%', 'set.failed': 'Failed: {e}', 'set.needInstall': 'Not installed',
  'toast.playFail': 'Could not start "{t}"', 'toast.installOpen': 'Opening the installer for "{t}"', 'toast.installFail': 'Could not open the installer for "{t}"',
  'toast.launcherFail': 'Could not open {app}', 'toast.folderFail': 'The game folder is not available', 'toast.favFail': 'Could not change favourites',
  'toast.hidden': '"{t}" hidden from the library', 'toast.unhidden': '"{t}" is visible again', 'toast.hideFail': 'Could not change visibility',
  'toast.refreshed': 'Library updated', 'toast.refreshFail': 'Could not refresh the library', 'toast.saveFail': 'Could not save settings',
  'toast.compFail': 'Could not download the component', 'fatal': 'The interface could not start:',
  'src.custom': 'My games', 'src.customShort': 'Mine', 'app.custom': 'the launcher',
  'wz.next': 'Next', 'wz.back': 'Back', 'wz.skip': 'Skip', 'wz.start': 'Get started', 'wz.step': 'Step {i} of {n}',
  'wz.welcome': 'Welcome to Hex Launcher', 'wz.welcomeText': 'All your games from Steam, Epic Games, EA, GOG, Riot and other launchers on one screen. Setup takes a minute.',
  'wz.language': 'Interface language',
  'wz.found': 'Your launchers', 'wz.foundText': 'Hex Launcher only reads game lists. It never starts anything and never asks you to sign in.',
  'wz.scanning': 'Looking...', 'wz.notFound': 'Not found', 'wz.foundN': 'Found, {n} {games}', 'wz.foundNone': 'Found, no games',
  'wz.foundNote': 'Launchers that are not on this computer are simply not shown.',
  'wz.art': 'Covers and backgrounds', 'wz.artText': 'To make the home screen look good, Hex Launcher can download high-resolution covers, logos and backgrounds from Steam servers. Only the game number is sent: no account, nothing about you.',
  'wz.artYes': 'Download art from Steam (recommended)', 'wz.artNo': 'Only what is already on this computer',
  'wz.ai': 'Background enhancement', 'wz.aiText': 'The optional Real-ESRGAN (ncnn Vulkan) component upscales low-resolution backgrounds with a neural network on your own graphics card. Needs a Vulkan-capable GPU. The file comes from the Real-ESRGAN GitHub project, is verified by checksum, takes about {mb} MB and can be removed in settings at any time.',
  'wz.aiInstall': 'Download and enable', 'wz.aiBusy': 'Downloading... {p}%', 'wz.aiReady': 'Installed and enabled', 'wz.aiFail': 'Download failed: {e}', 'wz.aiRetry': 'Try again',
  'wz.aiLater': 'Not now. You can enable it later in settings.', 'wz.aiOn': 'Enable enhancement', 'wz.aiWithout': 'Without it, backgrounds still get a mild boost from regular scaling.',
  'wz.done': 'All set', 'wz.doneText': 'Controls: arrows and Enter, Esc to go back, F11 for full screen, just start typing to search. Gamepad: A play, B back, LB and RB switch launchers.',
  'wz.doneArt': 'Art downloads in the background, so the home screen keeps getting prettier.',
  'wz.hint': 'Press Enter to continue',
};

const DICTS = { ru, en };
let current = 'ru';

export function resolveLang(setting) {
  if (setting === 'ru' || setting === 'en') return setting;
  const n = (navigator.language || 'en').toLowerCase();
  return n.startsWith('ru') || n.startsWith('uk') || n.startsWith('be') ? 'ru' : 'en';
}
export function setLang(setting) {
  current = resolveLang(setting);
  document.documentElement.lang = current;
  return current;
}
export const lang = () => current;

/** t('home.openApp', { app: 'Steam' }). A missing key shows the key itself, so gaps are visible. */
export function t(key, vars) {
  let s = (DICTS[current] || ru)[key] ?? ru[key] ?? key;
  if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m));
  return s;
}

/** plural('u.game', 5) -> "игр" / "games". */
export function plural(key, n) {
  const forms = t(key).split('|');
  if (current !== 'ru') return n === 1 ? forms[0] : forms[1];
  const a = Math.abs(n) % 100, b = a % 10;
  if (a > 10 && a < 20) return forms[2];
  if (b > 1 && b < 5) return forms[1];
  if (b === 1) return forms[0];
  return forms[2];
}

export const locale = () => (current === 'ru' ? 'ru-RU' : 'en-US');
