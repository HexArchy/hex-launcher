// The only place with user-visible strings. t('key', {n: 3}) -> text in the current language. Features write Russian and English in the block
// of their area below; the other languages are in lang/ and loaded when used (langs.js), a text they lack is shown in English.
// Language: settings.language ("auto" follows the system), applied once at boot; changing it reloads the UI.

// ==== media
export const media = (() => {
// Strings of the screenshots and clips gallery; i18n.js adds them to its two dictionaries.
const ru = {
  'md.title': 'Скриншоты и клипы',
  'md.count': 'Всего: {n}', 'md.scanning': 'Ищу новые...', 'md.first': 'Ищу скриншоты и клипы...', 'md.truncated': 'показаны первые 50 000',
  'md.byMonth': 'По месяцам', 'md.byGame': 'По играм', 'md.other': 'Другое',
  'md.empty': 'Пока ничего нет', 'md.emptyHint': 'Сделайте скриншот в игре кнопками Steam, Xbox Game Bar или видеокарты: он появится здесь сам', 'md.emptyGame': 'В этой игре скриншотов и клипов пока нет', 'md.all': 'Показать все', 'md.allN': 'Все: {n}',
  'md.fail': 'Не удалось открыть скриншоты и клипы', 'md.rescan': 'Обновить',
  'md.useBg': 'Сделать фоном игры', 'md.pick': 'Выберите фон', 'md.reveal': 'Показать в папке', 'md.copy': 'Скопировать',
  'md.copied': 'Скопировано', 'md.copyFail': 'Не удалось скопировать', 'md.revealFail': 'Не удалось открыть папку', 'md.bgSet': 'Фон игры изменён',
  'md.broken': 'Этот файл не открывается', 'md.brokenVideo': 'Это видео здесь не воспроизводится', 'md.prev': 'Предыдущий', 'md.next': 'Следующий', 'md.seek': 'Перемотка',
  'md.brokenHdr': 'Это скриншот HDR, здесь его не показать', 'md.fromFolder': 'Его можно открыть из папки',
  'md.favs': 'Избранное', 'md.fav': 'В избранное', 'md.unfav': 'Убрать из избранного',
  'md.delete': 'Удалить', 'md.deleteAsk': 'Убрать этот файл в корзину?', 'md.deleteAskMac': 'Убрать этот файл в корзину?', 'md.deleteDo': 'В корзину', 'md.deleted': 'Файл в корзине', 'md.deleteFail': 'Не удалось убрать файл в корзину. Он остался на месте',
  'md.trim': 'Обрезать', 'md.piece': 'обрезан', 'tr.title': 'Обрезать клип', 'tr.length': 'Новый клип: {n}', 'tr.start': 'Начало', 'tr.end': 'Конец', 'tr.save': 'Сохранить как новый клип', 'tr.saving': 'Сохраняю...', 'tr.saved': 'Новый клип сохранён. Прежний остался как был',
  'tr.full': 'На диске не хватает места', 'tr.folder': 'В папку этого клипа нельзя записывать', 'tr.fail': 'Не удалось сохранить клип', 'tr.h.move': 'Сдвинуть', 'tr.h.ends': 'Начало и конец', 'tr.h.play': 'Посмотреть', 'tr.h.stop': 'Стоп',
  'md.toPhone': 'На телефон', 'md.sent': 'Отправлено на {name}', 'md.send.big': 'Файл слишком большой для телефона: скриншот до 8 МБ, клип до 200 МБ', 'md.send.kind': 'Телефон не откроет файл такого вида', 'md.send.recording': 'Записи Steam на телефон не отправить. Сначала сохраните её в Steam как MP4', 'md.send.away': 'Телефон отключился. Откройте на нём страницу Hex', 'md.send.other': 'Не удалось отправить на телефон',
  'md.new': '{n} {w}', 'md.newW': 'новый скриншот|новых скриншота|новых скриншотов', 'md.h.view': 'Вид',
  'hint.month': 'Месяц', 'hint.zoom': 'Масштаб', 'hint.playPause': 'Пауза', 'hint.flip': 'Листать',
};
const en = {
  'md.title': 'Screenshots and clips',
  'md.count': 'Total: {n}', 'md.scanning': 'Looking for new ones...', 'md.first': 'Looking for screenshots and clips...', 'md.truncated': 'the first 50,000 are shown',
  'md.byMonth': 'By month', 'md.byGame': 'By game', 'md.other': 'Other',
  'md.empty': 'Nothing here yet', 'md.emptyHint': 'Take a screenshot in a game with the keys of Steam, Xbox Game Bar or your graphics card. It shows up here by itself', 'md.emptyGame': 'No screenshots or clips of this game yet', 'md.all': 'Show all', 'md.allN': 'All: {n}',
  'md.fail': 'Could not open screenshots and clips', 'md.rescan': 'Refresh',
  'md.useBg': 'Use as game background', 'md.pick': 'Choose a background', 'md.reveal': 'Show in folder', 'md.copy': 'Copy',
  'md.copied': 'Copied', 'md.copyFail': 'Could not copy', 'md.revealFail': 'Could not open the folder', 'md.bgSet': 'Game background changed',
  'md.broken': 'This file cannot be shown', 'md.brokenVideo': 'This video cannot be played here', 'md.prev': 'Previous', 'md.next': 'Next', 'md.seek': 'Seek',
  'md.brokenHdr': 'This is an HDR screenshot, it cannot be shown here', 'md.fromFolder': 'You can open it from its folder',
  'md.favs': 'Favourites', 'md.fav': 'Add to favourites', 'md.unfav': 'Remove from favourites',
  'md.delete': 'Delete', 'md.deleteAsk': 'Move this file to the bin?', 'md.deleteAskMac': 'Move this file to the Trash?', 'md.deleteDo': 'Move', 'md.deleted': 'The file is in the bin', 'md.deleteFail': 'The file could not be moved to the bin. It is still where it was',
  'md.trim': 'Trim', 'md.piece': 'trimmed', 'tr.title': 'Trim the clip', 'tr.length': 'New clip: {n}', 'tr.start': 'Start', 'tr.end': 'End', 'tr.save': 'Save as a new clip', 'tr.saving': 'Saving...', 'tr.saved': 'The new clip is saved. The old one stays as it was',
  'tr.full': 'There is not enough space on the disk', 'tr.folder': 'The folder of this clip cannot be written to', 'tr.fail': 'The clip could not be saved', 'tr.h.move': 'Move', 'tr.h.ends': 'Start and end', 'tr.h.play': 'Play', 'tr.h.stop': 'Stop',
  'md.toPhone': 'To the phone', 'md.sent': 'Sent to {name}', 'md.send.big': 'Too big for the phone: a screenshot may have 8 MB, a clip 200 MB', 'md.send.kind': 'The phone cannot open a file of this kind', 'md.send.recording': 'Steam recordings cannot be sent. Save it as an MP4 in Steam first', 'md.send.away': 'The phone is no longer connected. Open the Hex page on it', 'md.send.other': 'Could not send it to the phone',
  'md.new': '{n} {w}', 'md.newW': 'new screenshot|new screenshots', 'md.h.view': 'View',
  'hint.month': 'Month', 'hint.zoom': 'Zoom', 'hint.playPause': 'Pause', 'hint.flip': 'Browse',
};
return { ru, en };
})();

// ==== prompts
export const prompts = (() => {
// Strings of the stores' own questions (js/prompts.js, js/parts/prompt.js); i18n.js adds them to its two dictionaries.
const ru = {
  'pr.k.agreement': '{app} просит принять соглашение', 'pr.k.install': '{app} спрашивает, как установить игру', 'pr.k.uninstall': '{app} просит подтвердить удаление',
  'pr.k.signIn': '{app} просит войти в аккаунт', 'pr.k.cloud': '{app} спрашивает о сохранениях в облаке', 'pr.k.launchChoice': '{app} спрашивает, что запустить',
  'pr.k.arguments': 'Подтвердите запуск в окне {app}', 'pr.k.installer': 'Открылся установщик от {app}', 'pr.k.admin': 'Система просит разрешения администратора',
  'pr.k.window': '{app} ждёт вашего ответа', 'pr.k.silent': '{app} пока ничего не показывает',
  'pr.h.window': 'Ответьте в том окне. Потом Hex вернётся сам.', 'pr.h.agreement': 'Прочитайте и решите в том окне. Потом Hex вернётся сам.',
  'pr.h.signIn': 'Войдите в том окне. Пароль и код видит только {app}.', 'pr.h.admin': 'Решаете только вы. Если окна разрешения не видно, оно мигает среди открытых программ.',
  'pr.h.silent': 'Откройте {app} и проверьте, не нужно ли что-то выбрать.',
  'pr.pad': 'Для того окна нужны мышь или клавиатура: геймпад в нём не работает.',
  'pr.show': 'Показать окно', 'pr.open': 'Открыть {app}', 'pr.stop': 'Не ждать', 'pr.play': 'Нужен ваш ответ',
  'pr.refused': 'Не получилось поднять окно {app}. Переключитесь на него сами', 'pr.died': '{app} закрылся, не дождавшись ответа', 'pr.top': 'Загрузки: магазин ждёт вашего ответа',
  'dl.wait.yourAnswer': 'Нужен ваш ответ в {app}',
  'pr.lic.title': 'Лицензия: {t}', 'pr.lic.hint': 'Автор игры просит принять эти условия перед запуском.', 'pr.lic.yes': 'Принимаю', 'pr.lic.no': 'Не принимаю',
  'pr.lic.asking': 'Открываю лицензию...', 'pr.lic.fail': 'Не удалось показать лицензию, игра не запущена', 'hint.read': 'Читать', 'pr.lic.declined': 'Без согласия с лицензией игра не запустится',
};
const en = {
  'pr.k.agreement': '{app} is asking you to accept an agreement', 'pr.k.install': '{app} is asking how to install the game', 'pr.k.uninstall': '{app} is asking you to confirm the removal',
  'pr.k.signIn': '{app} is asking you to sign in', 'pr.k.cloud': '{app} has a question about your cloud saves', 'pr.k.launchChoice': '{app} is asking what to start',
  'pr.k.arguments': 'Confirm the launch in the {app} window', 'pr.k.installer': 'An installer from {app} is open', 'pr.k.admin': 'The system is asking for administrator permission',
  'pr.k.window': '{app} needs your answer', 'pr.k.silent': '{app} has not shown anything yet',
  'pr.h.window': 'Answer in that window. Hex comes back by itself.', 'pr.h.agreement': 'Read it and decide in that window. Hex comes back by itself.',
  'pr.h.signIn': 'Sign in in that window. Only {app} sees your password and code.', 'pr.h.admin': 'Only you decide. If you cannot see the permission window, it is blinking among the open programs.',
  'pr.h.silent': 'Open {app} and see whether it wants you to choose something.',
  'pr.pad': 'That window needs a mouse or keyboard: a controller does not work in it.',
  'pr.show': 'Show the window', 'pr.open': 'Open {app}', 'pr.stop': 'Stop waiting', 'pr.play': 'Needs your answer',
  'pr.refused': 'Could not bring the {app} window forward. Switch to it yourself', 'pr.died': '{app} closed before it got an answer', 'pr.top': 'Downloads: a store needs your answer',
  'dl.wait.yourAnswer': 'Needs your answer in {app}',
  'pr.lic.title': 'Licence: {t}', 'pr.lic.hint': 'The author of the game asks you to accept these terms before it starts.', 'pr.lic.yes': 'I accept', 'pr.lic.no': 'I do not accept',
  'pr.lic.asking': 'Opening the licence...', 'pr.lic.fail': 'Could not show the licence, the game was not started', 'hint.read': 'Read', 'pr.lic.declined': 'The game does not start unless you accept its licence',
};
return { ru, en };
})();

// ==== update
export const update = (() => {
// Strings of the program's own update (js/parts/update.js) and of the opening before the very first screen (js/parts/opening.js); i18n.js adds them to its two dictionaries.
const ru = {
  'upd.title': 'Вышел Hex {v}', 'upd.sub': 'У вас {v}. Hex закроется, обновится и откроется сам.',
  'upd.yes': 'Обновить', 'upd.no': 'Позже', 'upd.later': 'Обновление ждёт в уведомлениях',
  'upd.now': 'Hex обновляется', 'upd.download': 'Загружается версия {v}.', 'upd.wait': 'Версия {v} готова. Установится, когда закончится игра или перенос.',
  'upd.install': 'Версия {v}. Hex откроется сам.', 'upd.admin': 'Windows один раз спросит разрешение.', 'upd.away': 'Когда версия загрузится, Hex закроется и откроется сам', 'upd.hide': 'Скрыть',
  'upd.refused': 'Обновление отложено', 'upd.refusedText': 'Без разрешения Windows версию {v} не поставить. У вас остался Hex {c}, он работает как раньше.',
  'upd.failed': 'Обновить не получилось', 'upd.failedText': 'У вас остался Hex {c}, он работает как раньше.',
  'upd.again': 'Повторить', 'upd.close': 'Закрыть', 'upd.done': 'Hex обновлён до {v}', 'upd.more': 'И ещё: {n}',
  'upd.moved': 'Кнопка Start теперь открывает «Меню», а настройки рядом, на второй вкладке. Из магазина ведёт «Назад».',
  'upd.elsewhere': 'Что изменилось, написано на странице этой версии.', 'upd.page': 'Открыть страницу',
  'upd.undone': 'Установщик не закончил работу. У вас остался прежний Hex, он работает как раньше.',
  'open.skip': 'Нажмите любую кнопку, чтобы пропустить',
};
const en = {
  'upd.title': 'Hex {v} is out', 'upd.sub': 'You have {v}. Hex closes, updates and opens again by itself.',
  'upd.yes': 'Update', 'upd.no': 'Later', 'upd.later': 'The update waits in the notifications',
  'upd.now': 'Updating Hex', 'upd.download': 'Version {v}. Downloading.', 'upd.wait': 'Version {v} is ready. It installs when the game or the move is over.',
  'upd.install': 'Version {v}. Hex opens by itself.', 'upd.admin': 'Windows asks for permission once.', 'upd.away': 'When it is downloaded, Hex closes and opens again by itself', 'upd.hide': 'Hide',
  'upd.refused': 'The update was put off', 'upd.refusedText': 'Version {v} needs the permission of Windows. You still have Hex {c} and it works as before.',
  'upd.failed': 'The update did not work', 'upd.failedText': 'You still have Hex {c} and it works as before.',
  'upd.again': 'Try again', 'upd.close': 'Close', 'upd.done': 'Hex is updated to {v}', 'upd.more': 'And {n} more',
  'upd.moved': 'The Start button now opens "Menu", and the settings are beside it, on the second tab. Back leads out of the store.',
  'upd.elsewhere': 'What changed is on the page of this version.', 'upd.page': 'Open the page',
  'upd.undone': 'The installer did not finish. You still have the Hex you had and it works as before.',
  'open.skip': 'Press any button to skip',
};
return { ru, en };
})();

// ==== mods
export const mods = (() => {
// Strings of "Моды" of a game (js/views/mods.js); i18n.js adds them to its two dictionaries.
const ru = {
  'mods.title': 'Моды', 'u.mod': 'мод|мода|модов', 'mods.searching': 'Ищу моды...', 'mods.loadFail': 'Не удалось прочитать моды',
  'mods.paused': 'Закройте игру, чтобы увидеть моды', 'mods.nothing': 'Модов у этой игры больше нет', 'mods.nothingHint': 'Поставьте моды снова, и они появятся здесь',
  'mods.with': 'С модами', 'mods.without': 'Без модов', 'mods.play': 'Играть с модами', 'mods.playVia': 'Через {name}. Файлы игры не меняются',
  'mods.start': 'Как запускать', 'mods.startHint': 'Hex запомнит выбор для этой игры. Файлы игры не меняются',
  'mods.redmodHint': 'REDmod. После установки новых модов один раз запустите игру через её лаунчер',
  'mods.gone': 'Выбранной сборки модов больше нет. Выберите, как запускать игру', 'mods.goneShort': 'Выбранной сборки больше нет',
  'mods.always': 'Загружаются при любом запуске: {names}', 'mods.elsewhere': 'С этими модами игра запускается из {name}',
  'mods.found': 'Установлено', 'mods.workshop': 'Мастерская Steam', 'mods.folderMods': 'В папке игры', 'mods.none': 'Модов пока нет', 'mods.onOf': 'включено: {n}',
  'mods.oneThere': 'Отдельные моды включают и выключают там', 'mods.oneOut': 'Чтобы отключить один мод, уберите его из этой папки',
  'mods.openWorkshop': 'Открыть Мастерскую', 'mods.toSteam': 'Открываю в Steam: {name}', 'mods.openFolder': 'Открыть папку с модами',
  'mods.item': 'Предмет {n}', 'mods.itemGone': 'Удалён из Мастерской или скрыт автором', 'mods.off': 'Выключен', 'mods.more': 'И ещё {n}',
  'mods.w.anticheat': 'В папке игры есть и античит {a}, и загрузчик модов {l}. В сетевой игре за моды могут заблокировать аккаунт',
  'mods.w.older': 'Игра обновилась {g}, а {l} не менялся с {o}. Если она не запускается, обновите {l}', 'mods.warning': 'Предупреждение', 'mods.hideWarn': 'Больше не показывать',
  'launch.why.mods': 'Выбранных модов нет на месте', 'mods.sizeIn': 'из них моды: {s}',
};
const en = {
  'mods.title': 'Mods', 'u.mod': 'mod|mods', 'mods.searching': 'Looking for mods...', 'mods.loadFail': 'Could not read the mods',
  'mods.paused': 'Close the game to see its mods', 'mods.nothing': 'This game has no mods any more', 'mods.nothingHint': 'Install mods again and they show up here',
  'mods.with': 'With mods', 'mods.without': 'Without mods', 'mods.play': 'Play with mods', 'mods.playVia': 'Through {name}. The game\'s files stay as they are',
  'mods.start': 'How to start', 'mods.startHint': 'Hex remembers this for the game. The game\'s files stay as they are',
  'mods.redmodHint': 'REDmod. After installing new mods, start the game once from its own launcher',
  'mods.gone': 'The mod setup you chose is gone. Choose how to start the game', 'mods.goneShort': 'The setup you chose is gone',
  'mods.always': 'Loaded on every start: {names}', 'mods.elsewhere': 'With these mods the game starts from {name}',
  'mods.found': 'Installed', 'mods.workshop': 'Steam Workshop', 'mods.folderMods': 'In the game\'s folder', 'mods.none': 'No mods yet', 'mods.onOf': '{n} on',
  'mods.oneThere': 'Single mods are switched on and off there', 'mods.oneOut': 'To switch off one mod, move it out of this folder',
  'mods.openWorkshop': 'Open the Workshop', 'mods.toSteam': 'Opening in Steam: {name}', 'mods.openFolder': 'Open the mods folder',
  'mods.item': 'Item {n}', 'mods.itemGone': 'Removed from the Workshop or hidden by its author', 'mods.off': 'Off', 'mods.more': 'And {n} more',
  'mods.w.anticheat': '{a} and the mod loader {l} are both in the game\'s folder. Playing online with mods can get an account banned',
  'mods.w.older': 'The game was updated on {g}, {l} has not changed since {o}. If the game does not start, update {l}', 'mods.warning': 'Warning', 'mods.hideWarn': 'Do not show again',
  'launch.why.mods': 'The mods you chose are not there', 'mods.sizeIn': 'mods: {s} of it',
};
return { ru, en };
})();

// ==== gamescreen
export const gamescreen = (() => {
// Strings of "Экран и звук" of a game (js/views/gamescreen.js, js/gamescreen.js); i18n.js adds them to its two dictionaries.
const ru = {
  'gs.title': 'Экран и звук', 'gs.asis': 'Не менять', 'gs.hz': 'Гц',
  'gs.about': 'То, что вы выберете здесь, включится перед игрой и вернётся обратно после неё.',
  'gs.s.screen': 'дисплей «{n}»', 'gs.s.sound': 'звук: {n}', 'gs.s.plan': 'питание: {n}',
  'gs.screen': 'Дисплей', 'gs.screenHint': 'Игра откроется на нём', 'gs.screenMain': 'Основной', 'gs.screenHere': 'Где Hex', 'gs.screenN': 'Дисплей {n}',
  'gs.mode': 'Разрешение и частота', 'gs.modeNow': 'Сейчас {m}', 'gs.more': 'Другие режимы…',
  'gs.hdr': 'HDR', 'gs.hdrHint': 'Включать перед игрой', 'gs.hdrOn': 'Сейчас и так включён',
  'gs.sound': 'Звук', 'gs.soundHint': 'Куда выводить звук', 'gs.plan': 'Производительность на время игры',
  'gs.p.performance': 'Производительность', 'gs.p.balanced': 'Сбалансированный', 'gs.p.power-saver': 'Экономия энергии',
  'gs.tip.hdrHint': 'Дисплей умеет HDR, и игра его поддерживает',
  'gs.tip.hzHint': 'Дисплей умеет {hz} Гц, а сейчас работает на {now}',
  'gs.same': 'Как у другой игры', 'gs.sameHint': 'Взять то, что вы уже выбрали для неё',
  'gs.reset': 'Сбросить всё', 'gs.resetAsk': 'Сбросить всё, что выбрано для этой игры?', 'gs.resetYes': 'Сбросить', 'gs.streaming': 'Сейчас с этого компьютера играют на другом устройстве. Экраном и звуком управляет программа трансляции, Hex их не меняет.',
  'gs.gone': 'Не подключено, пока ничего не меняется', 'gs.otherScreen': 'Это разрешение выбрано для другого дисплея и сейчас не включится. Выберите его заново.',
  'gs.ask': 'Через {n} секунд всё вернётся. Видно картинку?', 'gs.askOn': 'Через {n} секунд всё вернётся. Видно картинку на «{d}»?', 'gs.keep': 'Да, выбрать этот режим', 'gs.revert': 'Вернуть как было',
  'gs.back': 'Режим не выбран, экран вернулся как был', 'gs.saved': 'Сохранено', 'gs.off': 'Экран и звук не будут меняться',
  'gs.e.busy': 'Сейчас экраном пользуется игра. Попробуйте после неё', 'gs.e.streaming': 'Сейчас идёт трансляция на другое устройство', 'gs.e.gone': 'Дисплей сейчас этого не предлагает', 'gs.e.failed': 'Этот режим не включился',
  'gs.loadFail': 'Не удалось узнать, что умеет этот компьютер', 'gs.none': 'Выбирать здесь пока нечего', 'gs.noneHint': 'Подключите другой экран или колонки и обновите',
};
const en = {
  'gs.title': 'Screen and sound', 'gs.asis': 'Leave as is', 'gs.hz': 'Hz',
  'gs.about': 'What you choose here is set before the game and put back after it.',
  'gs.s.screen': 'on {n}', 'gs.s.sound': 'sound on {n}', 'gs.s.plan': 'power: {n}',
  'gs.screen': 'Display', 'gs.screenHint': 'The game opens on it', 'gs.screenMain': 'The main one', 'gs.screenHere': 'Where Hex is', 'gs.screenN': 'Display {n}',
  'gs.mode': 'Resolution and refresh rate', 'gs.modeNow': 'Now {m}', 'gs.more': 'Other modes…',
  'gs.hdr': 'HDR', 'gs.hdrHint': 'Turn on before the game', 'gs.hdrOn': 'It is on now anyway',
  'gs.sound': 'Sound', 'gs.soundHint': 'Where the sound goes', 'gs.plan': 'Performance while playing',
  'gs.p.performance': 'Performance', 'gs.p.balanced': 'Balanced', 'gs.p.power-saver': 'Power saver',
  'gs.tip.hdrHint': 'This display can do HDR and the game supports it',
  'gs.tip.hzHint': 'This display can do {hz} Hz and runs at {now} now',
  'gs.same': 'Same as another game', 'gs.sameHint': 'Take what you already chose for it',
  'gs.reset': 'Reset all', 'gs.resetAsk': 'Reset everything chosen for this game?', 'gs.resetYes': 'Reset', 'gs.streaming': 'Somebody is playing from this PC on another device. The streaming program controls the screen and sound, so Hex leaves them alone.',
  'gs.gone': 'Not connected, nothing is changed until it is', 'gs.otherScreen': 'This resolution was chosen for another display and will not be used now. Choose it again.',
  'gs.ask': 'It goes back in {n} seconds. Can you see the picture?', 'gs.askOn': 'It goes back in {n} seconds. Can you see the picture on {d}?', 'gs.keep': 'Yes, use this mode', 'gs.revert': 'Go back',
  'gs.back': 'The mode was not chosen, the screen is as it was', 'gs.saved': 'Saved', 'gs.off': 'The screen and sound will not be changed',
  'gs.e.busy': 'A game is using the screen. Try again after it', 'gs.e.streaming': 'This PC is streaming to another device now', 'gs.e.gone': 'The display does not offer this now', 'gs.e.failed': 'This mode could not be turned on',
  'gs.loadFail': 'Could not read what this PC can do', 'gs.none': 'There is nothing to choose here yet', 'gs.noneHint': 'Connect another display or speakers and refresh',
};
return { ru, en };
})();

// ==== addons
export const addons = (() => {
// Strings of updates, signatures and the catalog of add-ons (js/addonupdates.js, js/parts/addonrows.js); i18n.js adds them to its two dictionaries.
const ru = {
  'set.cat.addonupd': 'Обновления', 'set.cat.addoncat': 'Каталог', 'set.cat.addonmore': 'Подробности',
  'adu.rowHint': 'Новые версии ваших дополнений', 'adu.has': 'Есть версия {v}', 'adu.nothing': 'Новых версий нет.',
  'adu.all': 'Обновить всё', 'adu.do': 'Обновить', 'adu.to': 'Обновить до {v}', 'adu.wants': 'Нужно разрешение', 'adu.working': 'Обновляю…',
  'adu.look': 'Проверить сейчас', 'adu.looking': 'Проверяю…', 'adu.daily': 'Искать раз в день', 'adu.dailyHint': 'Hex спрашивает сайты авторов только о том, есть ли новая версия. О вас не передаётся ничего, а сами обновления ставите вы',
  'adu.none': 'Новых версий нет', 'adu.offline': 'Не удалось узнать о новых версиях: {n}', 'adu.refused': 'Обновление не прошло проверку, Hex его не взял: {n}',
  'adu.fail': 'Не удалось обновить «{n}». Осталась прежняя версия', 'adu.back': '«{n}»: новая версия не запустилась. Снова работает {v}, данные на месте', 'adu.allDone': 'Обновлено дополнений: {n}',
  'adu.asks': 'Обновить «{n}» до {v} и разрешить новое?', 'adu.allow': 'Обновить и разрешить', 'adu.without': 'Обновить без этого', 'adu.alone': 'Запуск программ и работа с магазином вместо Hex включаются отдельно, на странице дополнения.',
  'adu.other': 'Заменить дополнение на другое?\n\nОно называет себя так же, как «{n}», но сделал его не тот автор, которого знает Hex. Если продолжить, установленное дополнение удалится вместе с данными и разрешениями, и новое начнёт с нуля.', 'adu.otherDo': 'Удалить старое и установить',
  'adu.older': 'Установить старую версию?\n\nСейчас стоит «{n}» {v}, а в файле версия старше.', 'adu.olderDo': 'Установить старую',
  'adu.new': 'Что нового', 'adu.by': '{a} · версия {v}',
  'adu.more': 'Подробности', 'adu.moreHint': 'Версия, автор, подпись',
  'adu.authorHint': 'Так автор назвал себя сам. Hex этого не проверяет', 'adu.sign': 'Подпись автора', 'adu.signHint': 'По ней Hex узнаёт, что обновление прислал тот же автор', 'adu.unsigned': 'Нет', 'adu.unsignedHint': 'Hex не сможет отличить обновление от чужого файла и не ищет новые версии сам',
  'adu.unsignedWarn': 'Автор не подписал это дополнение. Кто его сделал, Hex подтвердить не может.', 'adu.from': 'Обновления', 'adu.fromNone': 'Только из файла', 'adu.fromCat': 'Из каталога',
  'adu.catHint': 'Дополнения, которые можно установить отсюда', 'adu.catEmpty': 'В каталоге пока пусто.', 'adu.catLost': 'Каталог не открылся.', 'adu.newLost': 'Дополнение не открылось.', 'adu.catHave': 'Установлено', 'adu.install': 'Установить', 'adu.installHint': 'Сначала оно выключено: разрешения вы дадите на следующем шаге', 'adu.openIt': 'Открыть', 'adu.needs': 'Попросит разрешения',
  'adu.key': 'Подпись автора', 'adu.keyMake': 'Создать подпись автора', 'adu.keyMakeHint': 'Одна на все ваши дополнения. С ней Hex узнаёт ваши обновления', 'adu.keyFile': 'Сделайте копию этого файла и никому его не показывайте: {p}', 'adu.keyMade': 'Подпись создана. Сохраните копию файла в надёжном месте',
  'adu.stop.stolen-key': 'Остановлено: ключ автора украден', 'adu.stop.harmful': 'Остановлено: дополнение вредит', 'adu.stop.unsafe': 'Остановлено: в этой версии опасная ошибка', 'adu.stop.other': 'Остановлено владельцем каталога',
  'adu.stopHint': 'Включить его нельзя. Данные на месте, а удалить его можете только вы.',
  'adu.dailyCat': 'Hex спрашивает сайты авторов и каталог, есть ли новая версия и не остановлено ли дополнение. О вас не передаётся ничего, а сами обновления ставите вы',
  'adu.packed': 'Готово, с подписью: {p}', 'adu.packedBare': 'Готово, без подписи: {p}',
  'addon.state.otherAuthor': 'В папке дополнений одно из них заменили чужим. Оно выключено и начнёт с нуля',
};
const en = {
  'set.cat.addonupd': 'Updates', 'set.cat.addoncat': 'Catalog', 'set.cat.addonmore': 'Details',
  'adu.rowHint': 'New versions of your add-ons', 'adu.has': 'Version {v} is ready', 'adu.nothing': 'No new versions.',
  'adu.all': 'Update all', 'adu.do': 'Update', 'adu.to': 'Update to {v}', 'adu.wants': 'Needs permission', 'adu.working': 'Updating…',
  'adu.look': 'Check now', 'adu.looking': 'Checking…', 'adu.daily': 'Look once a day', 'adu.dailyHint': 'Hex asks the authors\' sites only whether there is a new version. Nothing about you is sent, and you install the updates yourself',
  'adu.none': 'No new versions', 'adu.offline': 'Could not find out about new versions: {n}', 'adu.refused': 'An update did not pass the check and Hex did not take it: {n}',
  'adu.fail': '"{n}" could not be updated. The version before is still there', 'adu.back': '"{n}": the new version did not start. {v} is back, with its data', 'adu.allDone': 'Add-ons updated: {n}',
  'adu.asks': 'Update "{n}" to {v} and allow more?', 'adu.allow': 'Update and allow', 'adu.without': 'Update without it', 'adu.alone': 'Starting programs and handling a store instead of Hex have their own switches on the add-on\'s page.',
  'adu.other': 'Replace the add-on with another one?\n\nIt goes by the same identifier as "{n}", but it is not made by the author Hex knows. If you go on, the installed add-on is removed with its data and permissions, and the new one starts from nothing.', 'adu.otherDo': 'Remove the old one and install',
  'adu.older': 'Install the older version?\n\n"{n}" {v} is installed, and the file holds an older one.', 'adu.olderDo': 'Install the older one',
  'adu.new': 'What\'s new', 'adu.by': '{a} · version {v}',
  'adu.more': 'Details', 'adu.moreHint': 'Version, author, signature',
  'adu.authorHint': 'The name the author chose. Hex does not check it', 'adu.sign': 'Author\'s signature', 'adu.signHint': 'It tells Hex that an update comes from the same author', 'adu.unsigned': 'None', 'adu.unsignedHint': 'Hex cannot tell an update from somebody else\'s file and does not look for new versions',
  'adu.unsignedWarn': 'The author did not sign this add-on. Hex cannot confirm who made it.', 'adu.from': 'Updates', 'adu.fromNone': 'From a file only', 'adu.fromCat': 'From the catalog',
  'adu.catHint': 'Add-ons you can install from here', 'adu.catEmpty': 'The catalog is empty so far.', 'adu.catLost': 'The catalog did not open.', 'adu.newLost': 'The add-on did not open.', 'adu.catHave': 'Installed', 'adu.install': 'Install', 'adu.installHint': 'It is off at first: you allow what it needs in the next step', 'adu.openIt': 'Open', 'adu.needs': 'Will ask for',
  'adu.key': 'Author\'s signature', 'adu.keyMake': 'Create your author\'s signature', 'adu.keyMakeHint': 'One for all your add-ons. With it Hex recognises your updates', 'adu.keyFile': 'Keep a copy of this file and show it to nobody: {p}', 'adu.keyMade': 'The signature is ready. Keep a copy of the file in a safe place',
  'adu.stop.stolen-key': 'Stopped: the author\'s key was stolen', 'adu.stop.harmful': 'Stopped: this add-on does harm', 'adu.stop.unsafe': 'Stopped: this version has a dangerous flaw', 'adu.stop.other': 'Stopped by the owner of the catalog',
  'adu.stopHint': 'It cannot be switched on. Its data is still there, and only you can remove it.',
  'adu.dailyCat': 'Hex asks the authors\' sites and the catalog whether there is a new version and whether an add-on was stopped. Nothing about you is sent, and you install the updates yourself',
  'adu.packed': 'Done, signed: {p}', 'adu.packedBare': 'Done, not signed: {p}',
  'addon.state.otherAuthor': 'One of the add-ons in the add-ons folder was replaced by somebody else\'s. It is off and starts from nothing',
};
return { ru, en };
})();

// ==== signin
export const signin = (() => {
// Strings of the sign-in transfer between the user's computers; i18n.js adds them to its two dictionaries.
const ru = {
  'set.cat.signins': 'Перенос входов', 'sg.rowHint': 'Войти в свои магазины на втором компьютере без лишних шагов', 'sg.on': 'Включён', 'sg.off': 'Выключен', 'sg.asksN': 'Ждёт ответа',
  'sg.intro': 'Новый компьютер показывает код, вы вводите его на том, где уже вошли в магазины, и входы переходят зашифрованными через вашу общую папку. Без кода ничего не отправляется.',
  'sg.switch': 'Переносить входы между моими компьютерами', 'sg.switchHint': 'Включите на обоих. Отдельно от синхронизации библиотеки',
  'sg.folder': 'Общая папка', 'sg.pick': 'Папка, общая для ваших компьютеров', 'sg.folderNone': 'Не выбрана',
  'sg.ask': 'Перенести входы сюда', 'sg.askHint': 'Покажу код. Его нужно ввести в Hex на компьютере, где вы уже вошли',
  'sg.codeHint': 'Введите этот код на другом компьютере, в разделе «Перенос входов». Действует до {d}', 'sg.cancel': 'Отменить перенос',
  'sg.req': '{name} просит входы', 'sg.reqHint': 'Нажмите, чтобы ввести код с его экрана', 'sg.enter': 'Ввести код', 'sg.ignore': 'Не отвечать',
  'sg.codeTitle': 'Код с экрана {name}', 'sg.codeAsk': 'Вводите код только с компьютера, который стоит перед вами: он получит доступ к вашим аккаунтам.', 'sg.send': 'Отправить',
  'sg.sending': 'Прошу магазины об отдельном входе для другого компьютера. Это может занять минуту...',
  'sg.auto': 'Перейдут сами: {list}.', 'sg.hand': 'Там нужно войти вручную: {list}.', 'sg.offer': 'Отсюда на другой компьютер. {text} Если магазин не даст второй отдельный вход, он тоже окажется в списке ручных.', 'sg.sent': 'Отправлено.', 'sg.none': 'Здесь вы пока не вошли ни в один магазин.',
  'sg.got': 'Входы перенесены: {list}', 'sg.gotNone': 'Перенос закончен. Осталось войти вручную, список на странице переноса',
  'sg.todo': 'Осталось войти здесь', 'sg.todoAll': 'Убрать этот список', 'sg.toastReq': '{name} просит входы в магазины. Ответить: раздел «Перенос входов» в настройках',
  'sg.links': 'Связанные компьютеры', 'sg.gave': 'Отправлено туда: {list}  ·  {d}', 'sg.took': 'Получено оттуда: {list}  ·  {d}', 'sg.nothing': 'только список', 'sg.leaving': 'Выйдет из магазинов, когда там откроют Hex',
  'sg.unlink': 'Выйти там из магазинов', 'sg.forget': 'Убрать из списка',
  'sg.unlinkAsk': 'Hex на {name} выйдет, когда его там откроют. Если компьютер украден, смените пароли магазинов. Выйти там?',
  'sg.forgetAsk': 'Входы останутся. Убрать {name} из списка?',
  'sg.note': 'Steam и другие программы магазинов хранят свой вход сами: в них на новом компьютере нужно войти отдельно. Пароли Hex не видит и не переносит.',
  'sg.e.noFolder': 'Папка сейчас недоступна, попробую позже', 'sg.e.noWrite': 'Не получается записать в папку. Проверьте права и свободное место', 'sg.e.noVault': 'Система не даёт сохранить ключи в защищённом хранилище. Разблокируйте его и попробуйте ещё раз',
  'sg.e.wrongCode': 'Код не подходит. Проверьте его и введите ещё раз', 'sg.e.damaged': 'Ответ ещё копируется или повреждён. Жду целый файл', 'sg.e.expired': 'Время вышло, код больше не действует. Начните перенос заново',
  'sg.e.clock': 'Часы на компьютерах расходятся больше чем на день. Проверьте дату', 'sg.e.gone': 'На этот запрос уже ответили, или его отменили. Начните перенос заново', 'sg.e.newer': 'На другом компьютере более новый Hex. Обновите лаунчер здесь',
  'sg.e.nothing': 'Здесь нет входов, которые можно перенести', 'sg.e.network': 'Магазин не ответил. Ничего не отправлено, попробуйте позже', 'sg.e.inHex': 'Это папка самого Hex. Выберите другую', 'sg.e.otherProfile': 'Эту папку использует другой профиль. Выберите другую', 'sg.e.failed': 'Не получилось. Попробуйте ещё раз',
  'wz.b.title': 'Ваш Hex уже есть на {name}', 'wz.b.text': 'Его библиотека лежит в вашей папке {folder}. Перенести её сюда?',
  'wz.b.lib': 'Библиотека и настройки', 'wz.b.libHint': 'Избранное, коллекции, время в играх, желаемое и главный экран станут общими', 'wz.b.sign': 'Входы в магазины', 'wz.b.signHint': 'Покажу код для другого компьютера. Пароли не переносятся',
  'wz.b.go': 'Перенести', 'wz.b.busy': 'Переношу...', 'wz.b.codeTitle': 'Введите этот код на {name}',
  'wz.b.codeText': 'Там откройте в настройках Hex раздел «Перенос входов»: его найдёт и поиск. Включите перенос и ответьте на запрос. Ждать не обязательно: код действует три дня и есть в настройках.',
  'wz.b.doneTitle': 'Готово', 'wz.b.doneText': 'Теперь здесь всё как там, и так и останется.', 'wz.b.todo': 'В остальные магазины нужно войти вручную, в разделе «Лаунчеры и аккаунты».',
};
const en = {
  'set.cat.signins': 'Sign-in transfer', 'sg.rowHint': 'Sign in to your stores on a second computer without the extra steps', 'sg.on': 'On', 'sg.off': 'Off', 'sg.asksN': 'Waiting for you',
  'sg.intro': 'The new computer shows a code, you type it on the one where you are signed in, and the store sign-ins move encrypted through your shared folder. Nothing is sent without the code.',
  'sg.switch': 'Transfer sign-ins between my computers', 'sg.switchHint': 'Turn it on on both. Separate from the library sync',
  'sg.folder': 'Shared folder', 'sg.pick': 'A folder your computers share', 'sg.folderNone': 'Not chosen',
  'sg.ask': 'Bring sign-ins here', 'sg.askHint': 'Shows a code to type in Hex on the computer where you are signed in',
  'sg.codeHint': 'Type this code on the other computer, under "Sign-in transfer". Valid until {d}', 'sg.cancel': 'Cancel the transfer',
  'sg.req': '{name} asks for your sign-ins', 'sg.reqHint': 'Press to type the code from its screen', 'sg.enter': 'Type the code', 'sg.ignore': 'Do not answer',
  'sg.codeTitle': 'Code on the screen of {name}', 'sg.codeAsk': 'Only type a code from a computer in front of you: it gets access to your accounts.', 'sg.send': 'Send',
  'sg.sending': 'Asking the stores for a separate sign-in for the other computer. This can take a minute...',
  'sg.auto': 'Go by themselves: {list}.', 'sg.hand': 'Sign in there by hand: {list}.', 'sg.offer': 'From here to another computer. {text} A store that refuses a second separate sign-in joins the ones by hand.', 'sg.sent': 'Sent.', 'sg.none': 'You are not signed in to any store here yet.',
  'sg.got': 'Sign-ins brought over: {list}', 'sg.gotNone': 'The transfer is done. The stores left to sign in to are on the transfer page',
  'sg.todo': 'Left to sign in to here', 'sg.todoAll': 'Clear this list', 'sg.toastReq': '{name} asks for your store sign-ins. Answer under "Sign-in transfer" in the settings',
  'sg.links': 'Linked computers', 'sg.gave': 'Sent there: {list}  ·  {d}', 'sg.took': 'Received from it: {list}  ·  {d}', 'sg.nothing': 'only the list', 'sg.leaving': 'Signs out of the stores when Hex is next opened there',
  'sg.unlink': 'Sign out of the stores there', 'sg.forget': 'Remove from the list',
  'sg.unlinkAsk': 'Hex on {name} signs out when it is next opened there. If the computer was stolen, change the store passwords. Sign out there?',
  'sg.forgetAsk': 'The sign-ins stay. Remove {name} from the list?',
  'sg.note': 'Steam and the other store apps keep their own sign-in: on a new computer you sign in to them separately. Hex never sees or moves passwords.',
  'sg.e.noFolder': 'The folder is not available now, Hex tries again later', 'sg.e.noWrite': 'Cannot write to the folder. Check the permissions and the free space', 'sg.e.noVault': 'The system does not let Hex keep keys in its protected storage. Unlock it and try again',
  'sg.e.wrongCode': 'The code does not fit. Check it and type it again', 'sg.e.damaged': 'The answer is still being copied or is damaged. Waiting for the whole file', 'sg.e.expired': 'Time is up, the code is no longer valid. Start the transfer again',
  'sg.e.clock': 'The clocks of the computers are more than a day apart. Check the date', 'sg.e.gone': 'This request was answered already or taken back. Start the transfer again', 'sg.e.newer': 'The other computer has a newer Hex. Update the launcher here',
  'sg.e.nothing': 'There are no sign-ins here to transfer', 'sg.e.network': 'A store did not answer. Nothing was sent, try again later', 'sg.e.inHex': 'This is a folder of Hex itself. Choose another one', 'sg.e.otherProfile': 'Another profile uses this folder. Choose another one', 'sg.e.failed': 'That did not work. Try again',
  'wz.b.title': 'Your Hex is already on {name}', 'wz.b.text': 'Its library is in your folder {folder}. Bring it here?',
  'wz.b.lib': 'Library and settings', 'wz.b.libHint': 'Favourites, collections, play time, wishlist and Home become shared', 'wz.b.sign': 'Store sign-ins', 'wz.b.signHint': 'Shows a code for the other computer. Passwords are not moved',
  'wz.b.go': 'Bring over', 'wz.b.busy': 'Bringing it over...', 'wz.b.codeTitle': 'Type this code on {name}',
  'wz.b.codeText': 'Open "Sign-in transfer" in the settings of Hex there; the search finds it too. Turn it on and answer the request. No need to wait: the code is valid for three days and stays in the settings.',
  'wz.b.doneTitle': 'Done', 'wz.b.doneText': 'It is all here now, and stays the same on both.', 'wz.b.todo': 'Sign in to the other stores by hand, under "Launchers and accounts".',
};
return { ru, en };
})();

// ==== places
export const places = (() => {
// Strings of the menu (settings root), the first start in two parts, and the user's own rating and note; i18n.js adds them to its two dictionaries.
const ru = {
  'upd.place': 'Обновление Hex Launcher', 'rk.place': 'Активировать ключ игры', 'rk.placeHint': 'Вставьте ключ сюда, в строку поиска',
  'pl.shots': 'Скриншоты и клипы',
  'wz.w.short': 'Hex Launcher собирает игры из всех ваших лаунчеров на одном экране. Настройка займёт минуту.',
  'wz.r.later': 'Войти в магазины и включить друзей можно позже в настройках (шестерёнка наверху).',
  'wz.finish': 'Готово',
  'wz.f.need': 'Сначала войдите хотя бы в один аккаунт на прошлом шаге', 'wz.f.short': 'Список остаётся на этом ПК. Когда вы зовёте друга, Hex спрашивает у Steam, какие у него игры. Чьих друзей показывать, выбирают в настройках.',
  'wz.r.kids': 'Для детей есть отдельный профиль: «Кто играет» в настройках.',
  'nl.install': 'Установить лаунчер', 'nl.which': 'Какой лаунчер установить?', 'nl.others': 'Другие лаунчеры', 'nl.nothing': 'Для этой системы Hex не может ничего установить', 'nl.have': 'В библиотеке: {n}',
  'nl.signIn': 'Войти в магазин', 'nl.signInHint': 'Купленные игры появятся в библиотеке после входа',
  'so.title': 'Закончить настройку', 'so.hint': 'Вход в магазины и друзья', 'so.never': 'Больше не предлагать',
  'my.rating': 'Моя оценка', 'my.of': '{n} из 5', 'my.none': 'Без оценки', 'my.rated': 'Моя оценка «{t}»: {n} из 5', 'my.unrated': 'Оценка «{t}» убрана',
  'my.note': 'Заметка', 'my.noteAsk': 'Заметка об игре', 'my.noteHint': 'Видна только в Hex. Дополнения и ИИ-ассистенты её не получают. Если включена синхронизация, заметка лежит и в вашей общей папке',
  'my.noteSaved': 'Заметка сохранена', 'my.noteGone': 'Заметка удалена', 'my.noteFail': 'Не удалось прочитать заметку',
  'my.moveHint': 'Выбрать место среди закреплённых игр',
  'lf.rating': 'Моя оценка', 'lf.rateIs': 'Оценка {n}', 'lf.rateFrom': 'Оценка от {n}', 'lf.rateTo': 'Оценка до {n}', 'lf.rateSpan': 'Оценка {a}–{b}',
};
const en = {
  'upd.place': 'Update Hex Launcher', 'rk.place': 'Redeem a game key', 'rk.placeHint': 'Paste the key here, into the search',
  'pl.shots': 'Screenshots and clips',
  'wz.w.short': 'Hex Launcher puts the games from all your launchers on one screen. Setup takes a minute.',
  'wz.r.later': 'You can sign in to stores and turn on friends later in Settings (the gear at the top).',
  'wz.finish': 'Done',
  'wz.f.need': 'Sign in to at least one account on the step before', 'wz.f.short': 'The list stays on this PC. When you invite a friend, Hex asks Steam which games they have. Whose friends to show is chosen in Settings.',
  'wz.r.kids': 'Children get a profile of their own: "Who is playing" in Settings.',
  'nl.install': 'Install a launcher', 'nl.which': 'Which launcher?', 'nl.others': 'Other launchers', 'nl.nothing': 'There is nothing Hex can install on this system', 'nl.have': 'In the library: {n}',
  'nl.signIn': 'Sign in to a store', 'nl.signInHint': 'The games you own show up in the library once you are signed in',
  'so.title': 'Finish setup', 'so.hint': 'Store sign-in and friends', 'so.never': 'Do not offer again',
  'my.rating': 'My rating', 'my.of': '{n} of 5', 'my.none': 'Not rated', 'my.rated': 'My rating of "{t}": {n} of 5', 'my.unrated': 'Rating of "{t}" removed',
  'my.note': 'Note', 'my.noteAsk': 'Note about the game', 'my.noteHint': 'Seen only in Hex. Add-ons and AI assistants never get it. With sync on, the note is in your shared folder too',
  'my.noteSaved': 'Note saved', 'my.noteGone': 'Note removed', 'my.noteFail': 'Could not read the note',
  'my.moveHint': 'Choose its place among the pinned games',
  'lf.rating': 'My rating', 'lf.rateIs': 'Rated {n}', 'lf.rateFrom': 'Rated {n} or more', 'lf.rateTo': 'Rated up to {n}', 'lf.rateSpan': 'Rated {a}–{b}',
};
return { ru, en };
})();

// ==== patchnotes
export const patchnotes = (() => {
// Strings of the update notes on a game's page and of the release dates in the wishlist; i18n.js adds them to its two dictionaries.
const ru = {
  'news.title': 'Что изменилось', 'news.updated': 'обновлена {date}', 'news.cut': 'Это начало длинной заметки. Целиком она есть на странице Steam.', 'news.cutSite': 'Это начало длинной заметки. Целиком она есть на сайте игры.',
  'news.steam': 'Открыть в Steam', 'news.site': 'Открыть на сайте игры', 'news.steamCopy': 'Это заметки к версии игры в Steam. В другом магазине обновление может выйти в другой день.',
  'news.newer': 'Новее', 'news.older': 'Раньше', 'news.hint': 'Листать',
  'rd.today': 'сегодня', 'rd.tomorrow': 'завтра', 'rd.days': 'через {n} {u}', 'rd.year': 'в {y} году', 'rd.quarter': 'в {q} квартале {y}', 'rd.month': '{m} {y}',
  'rd.months': 'в январе|в феврале|в марте|в апреле|в мае|в июне|в июле|в августе|в сентябре|в октябре|в ноябре|в декабре',
  'news.since': '{n} {u} с тех пор, как вы играли', 'news.sinceMany': 'Больше {n} {u} с тех пор, как вы играли', 'news.sinceU': 'обновление|обновления|обновлений', 'news.here': 'Здесь вы играли в последний раз, {date}',
  'store.wsort.best': 'Сначала выгодные', 'store.wsort.release': 'По дате выхода',
  'left.title': 'На чём вы остановились', 'left.last': 'Последний сеанс: {date}, {d}',
  'note.release': 'Вышла игра из желаемого: {title}',
};
const en = {
  'news.title': 'What changed', 'news.updated': 'updated {date}', 'news.cut': 'This is the start of a long post. The whole of it is on its Steam page.', 'news.cutSite': 'This is the start of a long post. The whole of it is on the game\'s site.',
  'news.steam': 'Open in Steam', 'news.site': 'Open on the game\'s site', 'news.steamCopy': 'These notes are for the Steam version. Another store may get the update on another day.',
  'news.newer': 'Newer', 'news.older': 'Older', 'news.hint': 'Browse',
  'rd.today': 'today', 'rd.tomorrow': 'tomorrow', 'rd.days': 'in {n} {u}', 'rd.year': 'in {y}', 'rd.quarter': 'in Q{q} {y}', 'rd.month': '{m} {y}',
  'rd.months': 'in January|in February|in March|in April|in May|in June|in July|in August|in September|in October|in November|in December',
  'store.wsort.best': 'Best offers first', 'store.wsort.release': 'By release date',
  'news.since': '{n} {u} since you last played', 'news.sinceMany': 'More than {n} {u} since you last played', 'news.sinceU': 'update|updates', 'news.here': 'You last played here, {date}',
  'left.title': 'Where you left off', 'left.last': 'Last session: {date}, {d}',
  'note.release': 'A wished game is out: {title}',
};
return { ru, en };
})();

// ==== social
export const social = (() => {
// Strings of writing to a friend, invitations and joining; i18n.js adds them to its two dictionaries. {n} is a friend's name: no word about them may depend on gender.
const ru = {
  'soc.invite': 'Пригласить в игру', 'soc.plays': 'Играет в {g}',
  'soc.writeIn': 'Написать в {p}', 'soc.appOf': 'Открыть {p}', 'soc.appChat': 'Чат внутри приложения',
  'soc.noWrite': 'Написать отсюда нельзя: нет приложения {p}', 'soc.profileIn': 'Профиль в {p}',
  'soc.join': 'Присоединиться', 'soc.can': 'Можно присоединиться',
  'soc.mute': 'Не сообщать, когда можно присоединиться',
  'soc.ask': 'Приглашения', 'soc.askText': 'Hex подготовит текст и откроет чат, а отправите его вы сами.',
  'soc.askData': 'Hex спросит у Steam, какие игры есть у друга и открыта ли сессия для друзей, а у PCGamingWiki, есть ли кроссплей: туда уходит только название или номер игры.',
  'soc.askOn': 'Включить',
  'soc.games': 'Во что позвать', 'soc.for': 'Для: {n}', 'soc.find': 'Найти игру', 'soc.findNow': 'Поиск: {q}', 'soc.findAll': 'Показать все игры',
  'soc.here': 'Эта игра', 'soc.now': 'Сейчас играет', 'soc.both': 'Есть у вас обоих', 'soc.mine': 'Ваши игры', 'soc.loading': 'Смотрю общие игры...', 'soc.none': 'Подходящих игр нет', 'soc.noneHint': 'Нужна игра из магазина, где есть друзья: своих игр и itch.io здесь нет',
  'soc.private': 'Steam не показывает игры этого друга, поэтому общие отметить не получилось', 'soc.moreGames': 'Показаны последние {n}. Остальные найдёт поиск',
  'soc.checking': 'Проверяю, получится ли играть вместе...',
  'soc.v.together': 'Можно играть вместе', 'soc.v.sameStore': 'Только если у обоих игра в {p}', 'soc.v.noConsole': 'С консолью Xbox не получится', 'soc.v.limited': 'Вместе получится не всегда', 'soc.v.noOnline': 'В этой игре нет игры по сети', 'soc.v.unknown': 'Неизвестно, получится ли вместе',
  'soc.d.noConsole': 'Если друг играет в версию для ПК, ответ может быть другим.', 'soc.d.unknown': 'PCGamingWiki об этом не пишет. Лучше уточнить на странице игры.', 'soc.d.noData': 'Данных об этой игре нет или сейчас их не получить.',
  'soc.d.note': 'Условие, как в PCGamingWiki: {s}', 'soc.d.more': 'PCGamingWiki добавляет: {s}', 'soc.d.account': 'Понадобится аккаунт {a}.', 'soc.d.accountAny': 'Игра попросит отдельный аккаунт издателя.',
  'soc.d.better': 'Запустите версию из {p}: с ней получится вместе.', 'soc.d.has': 'Игра есть у вас обоих.', 'soc.d.hasNot': 'Среди игр друга в Steam её не видно.',
  'soc.d.src': 'Источник: PCGamingWiki, CC BY-NC-SA',
  'soc.copyOpen': 'Скопировать и открыть чат {p}', 'soc.copyApp': 'Скопировать и открыть {p}', 'soc.copyOnly': 'Скопировать текст', 'soc.sendHint': 'Вставьте текст в чат и отправьте',
  'soc.edit': 'Изменить текст', 'soc.editAsk': 'Текст приглашения', 'soc.session': 'Добавить ссылку на мою игру', 'soc.sessionHint': 'По ней можно сразу попасть к вам, пока игра идёт',
  'soc.noSession': 'Steam не видит сессии, открытой для друзей. Начните сетевую игру и попробуйте ещё раз', 'soc.sessionOk': 'Ссылка добавлена', 'soc.play': 'Запустить игру', 'soc.playHint': 'Версия из {p}',
  'soc.copied': 'Текст скопирован', 'soc.copiedOpen': 'Текст скопирован: вставьте его в чат', 'soc.copyFail': 'Не удалось скопировать текст', 'soc.checkFail': 'Не удалось проверить игру',
  'soc.m.same': 'Приглашаю поиграть в {g} в {a}.', 'soc.m.cross': 'Приглашаю поиграть в {g}. У меня игра в {a}, играть вместе можно и из {b}.', 'soc.m.store': 'Приглашаю поиграть в {g}. Чтобы играть вместе, игра нужна в {p}.', 'soc.m.plain': 'Приглашаю поиграть в {g}. У меня игра в {a}.', 'soc.m.account': 'Понадобится аккаунт {a}.', 'soc.m.join': 'Присоединиться ко мне: {l}',
  'soc.j.now': 'Играет в {g}. Можно присоединиться', 'soc.j.focus': 'К карточке',
  'soc.e.gone': 'Присоединиться уже нельзя: сессия закрыта или закончилась', 'soc.e.busy': 'Сначала закройте игру, которая сейчас запущена', 'soc.closeAsk': 'Закрыть «{t}» и присоединиться?', 'soc.closeDo': 'Закрыть и присоединиться', 'soc.e.install': 'Сначала установите игру из Steam', 'soc.e.steam': 'Steam сейчас не отвечает. Попробуйте позже', 'soc.e.expired': 'Войдите в Steam снова', 'soc.e.any': 'Не удалось присоединиться',
  'soc.set': 'Сообщать, когда можно присоединиться к другу',
  'soc.setCardHint': 'Только друзья в Steam и игры, которые у вас есть. Не во время игры',
};
const en = {
  'soc.invite': 'Invite to a game', 'soc.plays': 'Playing {g}',
  'soc.writeIn': 'Message on {p}', 'soc.appOf': 'Open {p}', 'soc.appChat': 'The chat is inside the app',
  'soc.noWrite': 'No way to write from here: there is no {p} app', 'soc.profileIn': 'Profile on {p}',
  'soc.join': 'Join', 'soc.can': 'You can join',
  'soc.mute': 'Do not tell me when I can join',
  'soc.ask': 'Invitations', 'soc.askText': 'Hex prepares the text and opens the chat, you send it yourself.',
  'soc.askData': 'Hex asks Steam which games your friend has and whether their session is open to friends, and PCGamingWiki whether there is crossplay: only the title or number of the game goes there.',
  'soc.askOn': 'Turn on',
  'soc.games': 'Which game', 'soc.for': 'For: {n}', 'soc.find': 'Find a game', 'soc.findNow': 'Search: {q}', 'soc.findAll': 'Show all games',
  'soc.here': 'This game', 'soc.now': 'Playing now', 'soc.both': 'You both have', 'soc.mine': 'Your games', 'soc.loading': 'Looking at the games you share...', 'soc.none': 'No game fits', 'soc.noneHint': 'It has to come from a store that has friends: your own games and itch.io are not listed here',
  'soc.private': 'Steam does not show the games of this friend, so shared ones could not be marked', 'soc.moreGames': 'The last {n} are shown. Search finds the rest',
  'soc.checking': 'Checking whether you can play together...',
  'soc.v.together': 'You can play together', 'soc.v.sameStore': 'Only if you both have it on {p}', 'soc.v.noConsole': 'Not with an Xbox console', 'soc.v.limited': 'Together only in some cases', 'soc.v.noOnline': 'This game has no online play', 'soc.v.unknown': 'Unknown whether you can play together',
  'soc.d.noConsole': 'If your friend plays the PC version, the answer can be different.', 'soc.d.unknown': 'PCGamingWiki does not say. The game\'s own page is the place to check.', 'soc.d.noData': 'There is no data about this game, or it cannot be read right now.',
  'soc.d.note': 'The condition, as PCGamingWiki puts it: {s}', 'soc.d.more': 'PCGamingWiki adds: {s}', 'soc.d.account': 'You will need a {a} account.', 'soc.d.accountAny': 'The game asks for an account of its publisher.',
  'soc.d.better': 'Start the {p} version: that one works together.', 'soc.d.has': 'You both have the game.', 'soc.d.hasNot': 'It is not among your friend\'s games on Steam.',
  'soc.d.src': 'Source: PCGamingWiki, CC BY-NC-SA',
  'soc.copyOpen': 'Copy and open the {p} chat', 'soc.copyApp': 'Copy and open {p}', 'soc.copyOnly': 'Copy the text', 'soc.sendHint': 'Paste the text into the chat and send it',
  'soc.edit': 'Change the text', 'soc.editAsk': 'Text of the invitation', 'soc.session': 'Add a link to my game', 'soc.sessionHint': 'It leads straight to you while the game runs',
  'soc.noSession': 'Steam sees no session open to friends. Start an online game and try again', 'soc.sessionOk': 'Link added', 'soc.play': 'Start the game', 'soc.playHint': 'The {p} version',
  'soc.copied': 'Text copied', 'soc.copiedOpen': 'Text copied: paste it into the chat', 'soc.copyFail': 'Could not copy the text', 'soc.checkFail': 'Could not check the game',
  'soc.m.same': 'I invite you to play {g} on {a}.', 'soc.m.cross': 'I invite you to play {g}. I have it on {a}, and we can play together from {b} too.', 'soc.m.store': 'I invite you to play {g}. To play together we need it on {p}.', 'soc.m.plain': 'I invite you to play {g}. I have it on {a}.', 'soc.m.account': 'You will need a {a} account.', 'soc.m.join': 'Join me: {l}',
  'soc.j.now': 'Playing {g}. You can join', 'soc.j.focus': 'To the card',
  'soc.e.gone': 'It is too late to join: the session is closed or over', 'soc.e.busy': 'Close the game that is running first', 'soc.closeAsk': 'Close "{t}" and join?', 'soc.closeDo': 'Close and join', 'soc.e.install': 'Install the game from Steam first', 'soc.e.steam': 'Steam does not answer right now. Try again later', 'soc.e.expired': 'Sign in to Steam again', 'soc.e.any': 'Could not join',
  'soc.set': 'Tell me when I can join a friend',
  'soc.setCardHint': 'Only Steam friends and games you have. Not while you play',
};
return { ru, en };
})();

// ==== edits
export const edits = (() => {
// Strings of the "Name and pictures" screen; i18n.js adds them to its two dictionaries.
const ru = {
  'ed.title': 'Название и картинки',
  'ed.name': 'Название', 'ed.cover': 'Обложка', 'ed.hero': 'Фон', 'ed.logo': 'Логотип', 'ed.icon': 'Иконка',
  'ed.nameHint': 'Поиск найдёт игру и по прежнему названию: {t}', 'ed.was': 'Исходное: {t}',
  'ed.d.cover': 'Плитка на главной и в библиотеке', 'ed.d.hero': 'За страницей игры', 'ed.d.logo': 'Вместо названия на странице игры', 'ed.d.icon': 'В статистике и на экране дисков',
  'ed.changed': 'Своя картинка', 'ed.rename': 'Изменить…', 'ed.file': 'Выбрать файл…', 'ed.steam': 'Взять у игры из Steam…', 'ed.shots': 'Из моих скриншотов…', 'ed.reset': 'Вернуть исходное',
  'ed.all': 'Вернуть всё исходное', 'ed.allHint': 'Название и все картинки', 'ed.allAsk': 'Вернуть название и все картинки?', 'ed.allYes': 'Вернуть',
  'ed.set': 'Набор картинок', 'ed.setHint': 'Все картинки сразу от одной игры из Steam',
  'ed.pick': 'Выберите картинку', 'ed.pickFilter': 'Картинки', 'ed.working': 'Готовлю картинку…',
  'ed.from': 'Выберите игру, у которой взять картинку', 'ed.fromTitle': '{f} из Steam',
  'ed.saved': 'Сохранено', 'ed.resetDone': 'Исходное возвращено',
  'ed.e.not-image': 'Нужна картинка PNG или JPG либо иконка ICO или ICNS', 'ed.e.too-big': 'Картинка слишком большая: до 40 МБ и 16 384 точек по стороне', 'ed.e.too-small': 'Картинка слишком маленькая',
  'ed.e.network': 'Скопируйте картинку на этот компьютер: сетевые папки Hex не открывает', 'ed.e.full': 'Своих картинок уже на 1 ГБ. Верните часть исходных', 'ed.e.none': 'У этой игры в Steam нет такой картинки',
  'ed.e.offline': 'Нет связи. Попробуйте позже',
};
const en = {
  'ed.title': 'Name and pictures',
  'ed.name': 'Name', 'ed.cover': 'Cover', 'ed.hero': 'Background', 'ed.logo': 'Logo', 'ed.icon': 'Icon',
  'ed.nameHint': 'Search still finds the game by its old name: {t}', 'ed.was': 'Original: {t}',
  'ed.d.cover': 'The tile on Home and in the library', 'ed.d.hero': 'Behind the game page', 'ed.d.logo': 'In place of the name on the game page', 'ed.d.icon': 'In statistics and on the disk space screen',
  'ed.changed': 'Your picture', 'ed.rename': 'Change…', 'ed.file': 'Choose a file…', 'ed.steam': 'From a Steam game…', 'ed.shots': 'From my screenshots…', 'ed.reset': 'Back to the original',
  'ed.all': 'Everything back to the original', 'ed.allHint': 'The name and all pictures', 'ed.allAsk': 'Bring back the name and all pictures?', 'ed.allYes': 'Bring back',
  'ed.set': 'Set of pictures', 'ed.setHint': 'All pictures at once from one Steam game',
  'ed.pick': 'Choose a picture', 'ed.pickFilter': 'Pictures', 'ed.working': 'Preparing the picture…',
  'ed.from': 'Choose the game to take the picture from', 'ed.fromTitle': '{f} from Steam',
  'ed.saved': 'Saved', 'ed.resetDone': 'The original is back',
  'ed.e.not-image': 'Choose a PNG or JPG picture, or an ICO or ICNS icon', 'ed.e.too-big': 'The picture is too big: at most 40 MB and 16,384 pixels a side', 'ed.e.too-small': 'The picture is too small',
  'ed.e.network': 'Copy the picture to this computer: Hex does not open network folders', 'ed.e.full': 'Your pictures already take 1 GB. Bring some originals back', 'ed.e.none': 'This game has no such picture on Steam',
  'ed.e.offline': 'No connection. Try again later',
};
return { ru, en };
})();

// ==== mac
export const mac = (() => {
// macOS: what the texts must say there. `ru` / `en` replace whole strings; `fix` then renames what is left in any string, also in
// ones written later for Windows: the computer and the keys.
const ru = {
  'launch.why.denied': 'macOS не разрешила запуск',
  'exit.toTray': 'Скрыть в строку меню', 'set.w.tray': 'Значок в строке меню', 'set.w.trayHint': 'Закрытое окно остаётся в строке меню; выйти можно из меню значка',
  'set.w.bigPadHint': 'Окно откроется на весь экран, даже если оно скрыто',
  'dl.restartNote': '{app} закроется на несколько секунд',
  'cg.dropRejected': 'Перетащите приложение (.app) или ссылку на игру', 'cg.pickFilter': 'Приложения и ссылки',
  'home.moving': 'Двигайте влево и вправо, ⏎ или A — готово',
  'wz.r.doneText': 'Стрелки и ⏎, Esc назад. Чтобы найти игру, просто начните печатать.',
  'fs.err.file': 'Этот файл не подходит: нужно приложение игры (.app)', 'addon.dev.linkHint': 'Папка, где лежит hexaddon.json. В Finder выделите её и нажмите ⌥⌘C.',
  'md.emptyHint': 'Скриншоты и записи из игр появятся здесь сами. Из общей папки снимков Hex берёт только сделанные во время игры',
  'sync.rowHint': 'Hex одинаковый на всех ваших ПК, через вашу папку: iCloud Drive, OneDrive, Syncthing, сетевой диск',
  'dl.pauseNote': 'На время паузы {app} закрыт',
  'pr.h.admin': 'Решаете только вы, в окне macOS. Оно открыто поверх остальных.',
  'md.reveal': 'Показать в Finder',
  'upd.refusedText': 'Без разрешения macOS версию {v} не поставить. У вас остался Hex {c}, он работает как раньше.',
};
const en = {
  'launch.why.denied': 'macOS did not allow the start',
  'exit.toTray': 'Hide to the menu bar', 'set.w.tray': 'Icon in the menu bar', 'set.w.trayHint': 'A closed window stays in the menu bar; quit from the icon menu',
  'set.w.bigPadHint': 'The window opens full screen, even when it is hidden',
  'dl.restartNote': '{app} will close for a few seconds',
  'cg.dropRejected': 'Drop an application (.app) or a game link', 'cg.pickFilter': 'Applications and links',
  'home.moving': 'Move left and right, ⏎ or A when done',
  'wz.r.doneText': 'Arrows and ⏎, Esc to go back. To find a game, just start typing.',
  'fs.err.file': 'This file does not fit: pick the application of the game (.app)', 'addon.dev.linkHint': 'The folder with hexaddon.json. In the Finder select it and press ⌥⌘C.',
  'md.emptyHint': 'Screenshots and clips from games show up here by themselves. From the system\'s screenshot folder Hex takes only those made during a game',
  'sync.rowHint': 'The same Hex on all your PCs, through your own folder: iCloud Drive, OneDrive, Syncthing, a network drive',
  'dl.pauseNote': '{app} stays closed while paused',
  'pr.h.admin': 'Only you decide, in the window of macOS. It is above all the others.',
  'md.reveal': 'Show in Finder',
  'upd.refusedText': 'Version {v} needs the permission of macOS. You still have Hex {c} and it works as before.',
};
// this computer is a Mac, another one may be anything
const FIX = [
  [/((?:^|[^А-Яа-яЁё])(?:[Ээ]тот|[Ээ]том|[Ээ]того|одном|на|моём) )ПК(?![А-Яа-яЁё])/g, '$1Mac'], [/\b([Tt]his|[Mm]y|one) PC\b/g, '$1 Mac'],
  [/ПК с этой/g, 'Компьютеры с этой'], [/между ПК/g, 'между компьютерами'], [/ругой ПК/g, 'ругой компьютер'], [/ругого ПК/g, 'ругого компьютера'], [/(ругом|втором) ПК/g, '$1 компьютере'],
  [/ругих ПК/g, 'ругих компьютеров'], [/ругие ПК/g, 'ругие компьютеры'], [/всех ваших ПК/g, 'всех ваших компьютерах'], [/на ваших ПК/g, 'на ваших компьютерах'], [/ваших ПК/g, 'ваших компьютеров'],
  [/^PCs\b/g, 'Computers'], [/\bPCs\b/g, 'computers'], [/\bPC\b(?! version)/g, 'computer'],
];
const KEYS = [
  [/(?:Ctrl|Strg) ?\+ ?[^\s+]+ ?\+ ?H(?![A-Za-z])/g, '⌃⇧H'],   // Hex over a game: ⇧⌘H belongs to macOS
  [/\bF11\b/g, '⌃⌘F'], [/\bF2\b/g, '⌥⌘F'], [/\bF10\b/g, '⇧⌘M'], [/\bCtrl ?\+ ?/g, '⌘'],
];
const run = (dict, list) => { for (const k of Object.keys(dict)) for (const [re, to] of list) dict[k] = dict[k].replace(re, to); };
const fix = (dict) => run(dict, [...FIX, ...KEYS]);
/** For the languages in lang/: the keys, and that language's own words for the computer. */
const fixKeys = (dict, words = []) => run(dict, [...words, ...KEYS]);
return { ru, en, fix, fixKeys };
})();

// ==== linux
export const linux = (() => {
// Linux: what the texts must say there. `ru` / `en` replace whole strings of i18n.js.
const ru = {
  'set.lang.auto': 'Как в системе', 'set.w.autostart': 'Запускать вместе с системой', 'wz.win.auto': 'Запускать вместе с системой',
  'acc.privacy': 'Вход — на сайте самого магазина. Hex Launcher не видит пароль; хранит только ключ доступа в хранилище секретов системы на этом ПК.',
  'set.n.toast': 'Системные уведомления',
  'launch.why.denied': 'Система не разрешила запуск: проверьте права файла на выполнение',
  'dl.restartNote': '{app} закроется на несколько секунд',
  'dl.pauseNote': 'На время паузы {app} закрыт',
  'set.w.bigPadHint': 'Окно откроется на весь экран, даже если оно скрыто',
  'cg.pickFilter': 'Программы и ярлыки', 'cg.dropRejected': 'Перетащите программу, AppImage или ярлык (.desktop)',
  'cg.err.kind': 'нужна программа, AppImage, скрипт или ярлык (.desktop) с правом на выполнение. Игры для Windows (.exe) добавьте в Steam, Heroic или Lutris: Hex возьмёт их оттуда',
  'fs.err.file': 'Этот файл не подходит: нужна программа игры с правом на выполнение',
  'addon.dev.linkHint': 'Папка, где лежит hexaddon.json',
  'md.reveal': 'Показать в папке',
  'sv.registry': 'Часть сохранений эта игра держит в реестре Wine. Их Hex не копирует.', 'sv.regOnlyHint': 'Они в реестре Wine. Если часть лежит в файлах, укажите их папку',
  'md.emptyHint': 'Скриншоты и записи из игр появятся здесь сами. Из общей папки снимков Hex берёт только сделанные во время игры',
  'pr.h.admin': 'Решаете только вы. Если окна разрешения не видно, оно под окном Hex: «Показать окно» свернёт Hex.',
  'sync.rowHint': 'Hex одинаковый на всех ваших ПК, через вашу папку: Nextcloud, Syncthing, Dropbox, сетевой диск',
  'upd.refusedText': 'Система не разрешила заменить файл Hex, поэтому версия {v} не установлена. У вас остался Hex {c}, он работает как раньше.',
};
const en = {
  'set.lang.auto': 'Same as the system', 'set.w.autostart': 'Start with the system', 'wz.win.auto': 'Start with the system',
  'acc.privacy': 'You sign in on the store\'s own website. Hex Launcher never sees your password; it keeps only an access key, in the system secret store on this PC.',
  'set.n.toast': 'System notifications',
  'launch.why.denied': 'The system did not allow the start: check that the file may be executed',
  'dl.restartNote': '{app} will close for a few seconds',
  'dl.pauseNote': '{app} stays closed while paused',
  'set.w.bigPadHint': 'The window opens full screen, even when it is hidden',
  'cg.pickFilter': 'Programs and shortcuts', 'cg.dropRejected': 'Drop a program, an AppImage or a shortcut (.desktop)',
  'cg.err.kind': 'pick a program, an AppImage, a script or a shortcut (.desktop) that may be executed. Add Windows games (.exe) to Steam, Heroic or Lutris: Hex takes them from there',
  'fs.err.file': 'This file does not fit: pick the program of the game, it must be executable',
  'addon.dev.linkHint': 'The folder with hexaddon.json',
  'md.reveal': 'Show in folder',
  'sv.registry': 'This game keeps some of its saves in the Wine registry. Hex does not back those up.', 'sv.regOnlyHint': 'They are in the Wine registry. If some are in files, choose their folder',
  'md.emptyHint': 'Screenshots and clips from games show up here by themselves. From the system\'s screenshot folder Hex takes only those made during a game',
  'pr.h.admin': 'Only you decide. If you cannot see the permission window, it is behind Hex: "Show the window" minimises Hex.',
  'sync.rowHint': 'The same Hex on all your PCs, through your own folder: Nextcloud, Syncthing, Dropbox, a network drive',
  'upd.refusedText': 'The system did not allow Hex to replace its own file, so version {v} is not installed. You still have Hex {c} and it works as before.',
};
return { ru, en };
})();

// ==== access
export const access = (() => {
// Strings for screen readers and the built-in speech (js/parts/a11y.js, js/parts/speak.js); i18n.js adds them to its two dictionaries.
const ru = {
  'a11y.app': 'Hex Launcher', 'a11y.of': '{i} из {n}', 'a11y.notInstalled': 'не установлена', 'a11y.on': 'включено', 'a11y.off': 'выключено', 'a11y.chosen': 'выбрано', 'a11y.disabled': 'недоступно',
  'a11y.open': 'раскрыто', 'a11y.closed': 'свёрнуто', 'a11y.join': '{t}. Ответить: {k}', 'a11y.undo': 'Отменить последнее изменение',
  'set.w.read': 'Озвучивать экран', 'set.w.readHint': 'Голос системы говорит, что выбрано',
  'sort.added': 'Недавно добавленные', 'lib.signs': 'Цифры и знаки', 'lib.ideographs': 'Иероглифы', 'home.libMore': 'И ещё {m} · открыть библиотеку',
  'set.w.readNone': 'В системе нет голоса для русского языка. Его можно добавить в настройках речи',
};
const en = {
  'a11y.app': 'Hex Launcher', 'a11y.of': '{i} of {n}', 'a11y.notInstalled': 'not installed', 'a11y.on': 'on', 'a11y.off': 'off', 'a11y.chosen': 'selected', 'a11y.disabled': 'unavailable',
  'a11y.open': 'expanded', 'a11y.closed': 'collapsed', 'a11y.join': '{t}. To answer: {k}', 'a11y.undo': 'Undo the last change',
  'set.w.read': 'Read the screen aloud', 'set.w.readHint': 'The voice of the system says what is selected',
  'sort.added': 'Recently added', 'lib.signs': 'Digits and signs', 'lib.ideographs': 'Chinese characters', 'home.libMore': 'And {m} more · open the library',
  'set.w.readNone': 'The system has no English voice. You can add one in its speech settings',
};
return { ru, en };
})();

// ==== family
export const family = (() => {
// Strings of PINs and child profiles (js/family.js, js/parts/pinpad.js, js/parts/familyrows.js, js/views/kidgames.js); i18n.js adds them to its two dictionaries.
const ru = {
  'pin.enter': 'PIN профиля «{name}»', 'pin.parent': 'PIN родителя', 'pin.parentHint': 'Подойдёт PIN любого взрослого профиля.',
  'pin.new': 'Придумайте PIN', 'pin.newHint': 'От 4 до 6 цифр.', 'pin.again': 'Ещё раз', 'pin.againHint': 'Повторите PIN, чтобы не ошибиться.', 'pin.old': 'Нынешний PIN',
  'pin.mismatch': 'PIN не совпали. Начнём сначала.', 'pin.wrong': 'Неверный PIN', 'pin.wait': 'Слишком много попыток. Подождите {t}', 'pin.switchHint': 'Hex Launcher перезапустится',
  'pin.erase': 'Стереть', 'pin.ok': 'Готово', 'pin.dots': 'Введено цифр: {n}', 'pin.none': 'Ни у одного взрослого профиля нет PIN',
  'pin.forgot': 'Забыли PIN?', 'pin.other': 'Другой профиль', 'pin.broken': 'Файл с PIN повреждён',
  'pin.forgotTitle': 'Как сбросить PIN',
  'pin.forgotText': 'Закройте Hex Launcher, удалите pins.json из этой папки и откройте Hex снова:\n\n{dir}\n\nПропадут только PIN всех профилей. Игры, время, настройки и правила детских профилей останутся.',
  'pin.honest': 'PIN не пускает к экрану Hex, но не защищает файлы: кто умеет удалять файлы на этом компьютере, тот сможет его сбросить.',
  'pin.hidden': 'PIN для скрытых игр',
  'fam.pin': 'PIN', 'fam.pinHint': 'Не пускает в профиль без вас', 'fam.on': 'Включён', 'fam.off': 'Нет',
  'fam.change': 'Сменить PIN', 'fam.remove': 'Убрать PIN', 'fam.saved': 'PIN сохранён', 'fam.removed': 'PIN убран',
  'fam.last': 'Пока есть детский профиль, хотя бы у одного взрослого должен быть PIN',
  'fam.enter': 'Спрашивать при входе', 'fam.enterHint': 'При запуске Hex и при переходе в этот профиль',
  'fam.hidden': 'Спрашивать для скрытых игр', 'fam.hiddenHint': 'Без PIN их не видно ни в поиске, ни в статистике',
  'fam.lock': 'Заблокировать сейчас', 'fam.reset': 'PIN были сброшены {d}: кто-то удалил файл pins.json. Если это не вы, задайте новый PIN.',
  'fam.broken': 'Файл с PIN или правилами повреждён. Детские профили остались закрыты. {dir}',
  'fam.d.child': 'Детский профиль', 'fam.d.pin': 'С PIN',
  'fam.nameTitle': 'Профиль ребёнка', 'fam.first': 'Придумайте PIN родителя',
  'fam.firstHint': 'Hex спросит его при запуске и перед изменением правил. От 4 до 6 цифр.',
  'fam.make': 'Сделать детским', 'fam.makeHint': 'Только выбранные игры и время, которое вы разрешите',
  'fam.makeAsk': 'Останутся только игры, которые вы выберете. Сделать профиль «{name}» детским?', 'fam.makeDo': 'Сделать детским',
  'fam.rules': 'Игры и время', 'fam.rulesHint': 'Нужен PIN родителя',
  'fam.intro': 'Здесь видны только разрешённые игры. Магазина, друзей, дополнений и помощников нет.',
  'fam.games': 'Разрешённые игры', 'fam.gamesNone': 'Не выбраны',
  'fam.day': 'Время в день', 'fam.dayEnd': 'Когда время выйдет, новая игра не запустится. Начатую Hex не закроет', 'fam.until': 'Не запускать игры после', 'fam.morning': 'Играть снова можно с {h}',
  'fam.noLimit': 'Без ограничения',
  'fam.dayFree': 'Время в выходные', 'fam.untilFree': 'В выходные не запускать после', 'fam.freeOther': 'В выходные иначе', 'fam.freeIs': 'В выходные: {v}', 'fam.freeSame': 'Как в будни', 'fam.freeDays': 'Какие дни выходные', 'fam.freeWhich': 'Выходные: {d}', 'fam.freeBoth': '{a}, в выходные {b}',
  'fam.today': 'Добавить время сегодня', 'fam.played': 'Сегодня сыграно {u}', 'fam.playedLeft': 'Сыграно {u}, осталось {l}', 'fam.over': 'Сыграно {u}, время вышло',
  'fam.calm': 'Когда время выходит, Hex не закрывает игру. Он только не запускает новую.',
  'fam.childPin': 'Свой PIN ребёнка', 'fam.childPinHint': 'Чтобы сюда не заходили братья и сёстры. PIN родителя тоже подходит',
  'fam.endHint': 'Правила пропадут, всё остальное останется', 'fam.endAsk': 'Снять все ограничения с профиля «{name}»?', 'fam.endDo': 'Снять', 'fam.ended': 'Ограничения сняты',
  'fam.back': 'Часы переводили назад {d}. Времени это не добавило.', 'fam.zone': 'Часовой пояс менялся {d}.',
  'fam.created': 'Профиль создан. Осталось выбрать игры',
  'fam.ahead': 'Часы переводили, и для Hex уже наступило {d}. Если сейчас они верны, добавьте время: счёт дней пойдёт по ним.', 'fam.cut': 'Hex закрылся посреди игры {d}. Сколько играли после этого, он не знает.',
  'fam.ask': 'Попросить родителя', 'fam.asked': 'Ждём ответа родителя. Пусть откроет Hex на своём телефоне', 'fam.pinHere': 'Ввести PIN здесь', 'fam.saidNo': 'Родитель ответил: не сейчас', 'fam.noAnswer': 'Никто не ответил',
  'fam.allowHint': 'Игра станет разрешённой и останется здесь.', 'fam.allowed': 'Игра разрешена',
  'fam.allowGame': 'Разрешить ребёнку…', 'fam.allowWho': 'Кому можно играть', 'fam.kidYes': '{name}: игра разрешена', 'fam.kidNo': '{name}: игра больше не разрешена',
  'phone.answers': 'Отвечает на просьбы ребёнка', 'phone.answersOn': 'отвечает ребёнку',
  'fam.more': 'Ещё время', 'fam.moreAsk': 'Попросить ещё время', 'fam.moreHint': 'Решает родитель', 'fam.more.15': 'Ещё 15 минут', 'fam.more.30': 'Ещё 30 минут', 'fam.given': 'Добавлено {m} мин',
  'fam.no.day': 'Время на сегодня вышло', 'fam.no.evening': 'Вечернее время вышло', 'fam.no.game': 'Игра, которую вы открыли, ещё не разрешена', 'fam.no.child': 'В детском профиле это недоступно',
  'fam.empty': 'Игры ещё не выбраны', 'fam.emptyHint': 'Их выбирает взрослый в своём профиле', 'fam.emptyGo': 'Перейти в профиль взрослого',
  'kg.title': 'Игры для «{name}»', 'kg.none': 'Пока ни одной', 'kg.n': 'Выбрано: {n}', 'kg.all': 'Все', 'kg.clear': 'Ни одной', 'kg.empty': 'На этом компьютере пока нет игр', 'kg.saved': 'Сохранено',
  'kg.upTo': '{n}+ и ниже', 'kg.anyAge': 'Для любого возраста', 'kg.noAge': 'нет оценки', 'kg.choose': 'Выбрать…', 'kg.which': 'Отметить игры', 'kg.byAgeNote': 'Выбор по возрасту не трогает игры без оценки.',
  'kg.ageBy': 'Возраст: {board}', 'kg.ageLoads': 'ещё узнаю для {n}', 'kg.ageMissed': 'не удалось узнать для {n}',
  'kg.ask': 'Разрешить выбранные игры ({n})?', 'kg.askNone': 'Не разрешать ни одной игры?', 'kg.save': 'Сохранить', 'kg.drop': 'Не сохранять',
  'note.time.day': 'Осталось {n} мин на сегодня', 'note.time.evening': 'Скоро пора заканчивать: осталось {n} мин',
  'bk.pinHint': 'Эта копия сделана в профиле с PIN.', 'bk.pinNeed': 'Эта копия сделана в профиле с PIN. Без него она не откроется.', 'bk.pinGive': 'Ввести PIN',
  'bk.lockPin': 'У этого профиля был PIN. В копии его нет: задайте новый в разделе «Кто играет».', 'bk.lockChild': 'Это копия детского профиля. Правил в ней нет: задайте их в разделе «Кто играет».',
};
const en = {
  'pin.enter': 'PIN of "{name}"', 'pin.parent': 'A parent\'s PIN', 'pin.parentHint': 'The PIN of any grown-up profile works.',
  'pin.new': 'Choose a PIN', 'pin.newHint': '4 to 6 digits.', 'pin.again': 'Once more', 'pin.againHint': 'Repeat the PIN, just to be sure.', 'pin.old': 'The PIN you have now',
  'pin.mismatch': 'The two PINs differ. Let us start again.', 'pin.wrong': 'Wrong PIN', 'pin.wait': 'Too many tries. Wait {t}', 'pin.switchHint': 'Hex Launcher restarts',
  'pin.erase': 'Erase', 'pin.ok': 'Done', 'pin.dots': 'Digits entered: {n}', 'pin.none': 'No grown-up profile has a PIN',
  'pin.forgot': 'Forgot the PIN?', 'pin.other': 'Another profile', 'pin.broken': 'The file with the PINs is damaged',
  'pin.forgotTitle': 'How to reset the PIN',
  'pin.forgotText': 'Close Hex Launcher, delete pins.json in this folder and open Hex again:\n\n{dir}\n\nOnly the PINs of all profiles go. Games, play time, settings and the rules of child profiles stay.',
  'pin.honest': 'A PIN keeps people out of the screen, not out of the files: whoever can delete files on this computer can reset it.',
  'pin.hidden': 'PIN for hidden games',
  'fam.pin': 'PIN', 'fam.pinHint': 'Nobody opens the profile without you', 'fam.on': 'On', 'fam.off': 'None',
  'fam.change': 'Change the PIN', 'fam.remove': 'Remove the PIN', 'fam.saved': 'PIN saved', 'fam.removed': 'PIN removed',
  'fam.last': 'While there is a child profile, at least one grown-up needs a PIN',
  'fam.enter': 'Ask when it opens', 'fam.enterHint': 'When Hex starts and when somebody switches to this profile',
  'fam.hidden': 'Ask for hidden games', 'fam.hiddenHint': 'Without the PIN they are not in search or statistics either',
  'fam.lock': 'Lock now', 'fam.reset': 'The PINs were reset on {d}: somebody deleted the file pins.json. If it was not you, set a new PIN.',
  'fam.broken': 'The file with the PINs or the rules is damaged. Child profiles stay closed. {dir}',
  'fam.d.child': 'Child profile', 'fam.d.pin': 'With a PIN',
  'fam.nameTitle': 'The child\'s profile', 'fam.first': 'Choose a parent\'s PIN',
  'fam.firstHint': 'Hex asks for it when it starts and before the rules change. 4 to 6 digits.',
  'fam.make': 'Make it a child profile', 'fam.makeHint': 'Only the games you choose and the time you allow',
  'fam.makeAsk': 'Only the games you choose stay. Make "{name}" a child profile?', 'fam.makeDo': 'Make it a child profile',
  'fam.rules': 'Games and time', 'fam.rulesHint': 'Needs a parent\'s PIN',
  'fam.intro': 'Only the allowed games are here. No store, friends, add-ons or assistants.',
  'fam.games': 'Allowed games', 'fam.gamesNone': 'None yet',
  'fam.day': 'Time per day', 'fam.dayEnd': 'When the time is over, no new game starts. Hex does not close a running one', 'fam.until': 'No new games after', 'fam.morning': 'Games start again at {h}',
  'fam.noLimit': 'No limit',
  'fam.dayFree': 'Time on free days', 'fam.untilFree': 'On free days, no new games after', 'fam.freeOther': 'Different on free days', 'fam.freeIs': 'Free days: {v}', 'fam.freeSame': 'As on school days', 'fam.freeDays': 'Which days are free', 'fam.freeWhich': 'Free days: {d}', 'fam.freeBoth': '{a}, free days {b}',
  'fam.today': 'Give more time today', 'fam.played': 'Played today: {u}', 'fam.playedLeft': 'Played {u}, {l} left', 'fam.over': 'Played {u}, the time is over',
  'fam.calm': 'When the time is over, Hex does not close the game. It only starts no new one.',
  'fam.childPin': 'The child\'s own PIN', 'fam.childPinHint': 'Keeps brothers and sisters out. A parent\'s PIN works too',
  'fam.endHint': 'The rules go, everything else stays', 'fam.endAsk': 'Remove all limits from "{name}"?', 'fam.endDo': 'Remove', 'fam.ended': 'The limits are gone',
  'fam.back': 'The clock was set back on {d}. That gave no extra time.', 'fam.zone': 'The time zone changed on {d}.',
  'fam.created': 'Profile created. Now choose the games',
  'fam.ahead': 'The clock was changed, and for Hex it is already {d}. If the clock is right now, give more time: the days are then counted by it.', 'fam.cut': 'Hex was closed in the middle of a game on {d}. It does not know how long the game went on.',
  'fam.ask': 'Ask a parent', 'fam.asked': 'Waiting for a parent. They answer in Hex on their phone', 'fam.pinHere': 'Enter the PIN here', 'fam.saidNo': 'The parent said: not now', 'fam.noAnswer': 'Nobody answered',
  'fam.allowHint': 'The game becomes an allowed one and stays here.', 'fam.allowed': 'The game is allowed',
  'fam.allowGame': 'Allow for a child…', 'fam.allowWho': 'Who may play it', 'fam.kidYes': '{name}: game allowed', 'fam.kidNo': '{name}: game no longer allowed',
  'phone.answers': 'Answers the child', 'phone.answersOn': 'answers the child',
  'fam.more': 'More time', 'fam.moreAsk': 'Ask for more time', 'fam.moreHint': 'A parent decides', 'fam.more.15': '15 more minutes', 'fam.more.30': '30 more minutes', 'fam.given': '{m} minutes added',
  'fam.no.day': 'Today\'s time is over', 'fam.no.evening': 'Evening time is over', 'fam.no.game': 'The game you opened is not allowed yet', 'fam.no.child': 'Not available in a child profile',
  'fam.empty': 'No games chosen yet', 'fam.emptyHint': 'A grown-up chooses them in their own profile', 'fam.emptyGo': 'Go to a grown-up\'s profile',
  'kg.title': 'Games for "{name}"', 'kg.none': 'None yet', 'kg.n': 'Chosen: {n}', 'kg.all': 'All', 'kg.clear': 'None', 'kg.empty': 'There are no games on this computer yet', 'kg.saved': 'Saved',
  'kg.upTo': 'Up to {n}', 'kg.anyAge': 'For all ages', 'kg.noAge': 'no rating', 'kg.choose': 'Choose…', 'kg.which': 'Choose games', 'kg.byAgeNote': 'Choosing by age leaves games without a rating alone.',
  'kg.ageBy': 'Age: {board}', 'kg.ageLoads': 'still looking up {n}', 'kg.ageMissed': 'could not look up {n}',
  'kg.ask': 'Allow the chosen games ({n})?', 'kg.askNone': 'Allow no games at all?', 'kg.save': 'Save', 'kg.drop': 'Do not save',
  'note.time.day': '{n} min left today', 'note.time.evening': 'Time to finish soon: {n} min left',
  'bk.pinHint': 'This backup was made in a profile with a PIN.', 'bk.pinNeed': 'This backup was made in a profile with a PIN. It does not open without it.', 'bk.pinGive': 'Enter the PIN',
  'bk.lockPin': 'This profile had a PIN. The backup does not contain it: set a new one under "Who is playing".', 'bk.lockChild': 'This is a backup of a child profile. It does not contain the rules: set them under "Who is playing".',
};
return { ru, en };
})();

// ==== ambient
export const ambient = (() => {
// Strings of the idle screen (js/parts/idle.js); i18n.js adds them to its two dictionaries.
const ru = {
  'set.w.idle': 'Заставка', 'set.w.idleHint': 'Картинки ваших игр, пока никто не играет',
  'set.w.idle.0': 'Выключена', 'set.w.idle.n': 'Через {n} мин', 'set.w.idleShots': 'И мои скриншоты', 'set.w.idleFavs': 'Только избранные скриншоты',
};
const en = {
  'set.w.idle': 'Screen saver', 'set.w.idleHint': 'Pictures of your games while nobody plays',
  'set.w.idle.0': 'Off', 'set.w.idle.n': 'After {n} min', 'set.w.idleShots': 'My screenshots too', 'set.w.idleFavs': 'Only favourite screenshots',
};
return { ru, en };
})();

// ==== stores
export const stores = (() => {
// Launchers of hex-sources::more. Their brand names are not translated (util.js).
const ru = {
  'play.waking': 'Запускаю {app} в фоне...',
  // a game key in the search (redeem.js)
  'rk.head': 'Ключ игры', 'rk.row': 'Активировать этот ключ', 'rk.hint': 'Hex скопирует ключ и откроет нужное место в магазине', 'rk.where': 'Для какого магазина ключ?',
  'rk.copied': 'Ключ скопирован. Вставьте его в {s} и подтвердите там', 'rk.noCopy': 'Не удалось скопировать ключ', 'rk.noOpen': 'Ключ скопирован, но {s} открыть не удалось',
  'src.prism': 'Сборки Minecraft',
  'mg.galaxy': 'Запускать игры GOG через Galaxy', 'mg.galaxyHint': 'Galaxy синхронизирует их сохранения, кроме игр с модами и своими параметрами',
  'gog.late': 'Galaxy пока не запустил игру', 'gog.direct': 'Запустить без Galaxy',
  'svt.no.cloudOwn': 'На другой ПК не переносятся: у магазина есть своё облако для этой игры',
  'mg.steamProps': 'Бета-версии, язык и DLC', 'mg.steamPropsHint': 'Откроет свойства игры в Steam', 'mg.steamPropsFail': 'Не удалось открыть свойства игры в Steam',
};
const en = {
  'play.waking': 'Waking up {app}...',
  // a game key in the search (redeem.js)
  'rk.head': 'Game key', 'rk.row': 'Redeem this key', 'rk.hint': 'Hex copies the key and opens the right place in the store', 'rk.where': 'Which store is the key for?',
  'rk.copied': 'Copied. Paste it in {s} and confirm there', 'rk.noCopy': 'Could not copy the key', 'rk.noOpen': 'The key is copied, but {s} did not open',
  'src.prism': 'Minecraft instances',
  'mg.galaxy': 'Start GOG games through Galaxy', 'mg.galaxyHint': 'Galaxy then syncs their saves, except for games with mods or launch options of their own',
  'gog.late': 'Galaxy has not started the game yet', 'gog.direct': 'Start without Galaxy',
  'svt.no.cloudOwn': 'Not carried to another PC: the store has a cloud of its own for this game',
  'mg.steamProps': 'Betas, language and DLC', 'mg.steamPropsHint': 'Opens the game\'s properties in Steam', 'mg.steamPropsFail': 'Could not open the game\'s properties in Steam',
};
return { ru, en };
})();

// ==== stream
export const stream = (() => {
// Strings of playing from another PC (js/stream.js, parts/streamrows.js, parts/streamplay.js); i18n.js adds them to its two dictionaries.
const ru = {
  'set.cat.stream': 'Игра с другого ПК', 'set.cat.streamHint': 'Игра идёт на одном компьютере, а играете за другим',
  'set.cat.streamgames': 'Отдельные игры',
  'sm.from.game': 'Играть с {pc}', 'sm.from.hex': 'Играть с {pc} через Hex', 'sm.from.desktop': 'Открыть рабочий стол {pc}', 'sm.from.steam': 'Играть с {pc} через Steam',
  'sm.fromAny': 'Играть с другого ПК',
  'sm.stage': 'Подключаюсь к {pc}...',
  'sm.look': 'Ищу {pc}', 'sm.wake': 'Бужу {pc}', 'sm.wakeHint': 'Обычно это занимает меньше минуты. Как только ПК ответит, подключение начнётся само.', 'sm.stop': 'Не ждать',
  'sm.silent': '{pc} не отвечает', 'sm.lateHint': 'Прошло две минуты, а ответа нет. Проверьте, что ПК включён в розетку, подключён к той же сети и что на нём разрешено пробуждение по сети.',
  'sm.silentHint': 'Включите его сами. Чтобы Hex мог его будить, укажите адрес его сетевой карты в разделе «Игра с другого ПК».', 'sm.try': 'Всё равно подключиться',
  'sm.steamHint': 'Открываю игру в Steam. Нажмите там «Транслировать» и выберите {pc}', 'sm.opening': 'Открываю {pc}', 'sm.openingApp': 'Открываю Moonlight',
  'sm.e.noMoonlight': 'Moonlight на этом компьютере не найден', 'sm.e.notPaired': 'Moonlight ещё не связан с {pc}. Откройте Moonlight и выберите его там',
  'sm.e.gone': '{pc} больше не предлагает это. Откройте Moonlight, чтобы обновить его список', 'sm.e.failed': 'Не удалось подключиться к {pc}',
  'sm.intro': 'Игра работает на мощном ПК, а картинка, звук и управление здесь. На том ПК нужны Sunshine, Apollo или Vibepollo.',
  'sm.here': 'Играть здесь', 'sm.site': 'Открыть сайт Moonlight', 'sm.siteHint': 'Для игры с другого ПК нужна эта бесплатная программа. Здесь её пока нет',
  'sm.pair': 'Moonlight пока не связан ни с одним ПК. Откройте его, выберите свой ПК и введите на нём код с экрана.',
  'sm.openApp': 'Открыть Moonlight', 'sm.openAppHint': 'Добавить ПК, обновить список игр, изменить качество',
  'sm.pc.hex': 'Есть Hex Launcher', 'sm.pc.desktop': 'Есть рабочий стол', 'sm.pc.apps': 'Только отдельные игры', 'sm.pc.wake': 'Hex разбудит его, если он спит', 'sm.pc.noWake': 'Включать придётся самому',
  'sm.openHex': 'Открыть там Hex', 'sm.openDesktop': 'Открыть рабочий стол', 'sm.mac': 'Адрес для пробуждения',
  'sm.macTitle': 'Сетевая карта {pc}', 'sm.macHint': 'MAC-адрес: шесть пар букв и цифр. На том ПК он есть в свойствах подключения к сети. По нему Hex будит ПК, и только в домашней сети.',
  'sm.macSaved': 'Адрес сохранён', 'sm.macGone': 'Адрес удалён', 'sm.macBad': 'Это не адрес сетевой карты. Нужны шесть пар: 1C:83:41:00:0E:FF',
  'sm.host': 'Играть с этого ПК', 'sm.hex': 'Hex на других экранах', 'sm.hexHint': 'Hex Launcher в списке {name}: на телефоне, ноутбуке или ТВ с Moonlight откроется вся консоль',
  'sm.doneAdd': 'Hex добавлен. Если его не видно в Moonlight, перезапустите {name}.', 'sm.doneDel': 'Hex убран из списка. Если он ещё виден в Moonlight, перезапустите {name}.',
  'sm.removeAsk': 'Убрать из списка Hex и отдельные игры?', 'sm.removeDo': 'Убрать',
  'sm.ownList': 'Добавьте Hex Launcher в список приложений {name} сами: он лежит в отдельном файле, и Hex его не меняет.',
  'sm.gamesHint': 'Показывать их в Moonlight рядом с Hex', 'sm.gamesIntro': 'Отмеченные игры появятся в Moonlight отдельными обложками и запустятся через Hex.',
  'sm.gamesNone': 'На этом ПК нет установленных игр', 'sm.gamesDone': 'Список игр обновлён. Если в Moonlight он прежний, перезапустите {name}.',
  'sm.save': 'Готово', 'sm.saveNone': 'Ничего не изменено', 'sm.leaveAsk': 'Сохранить выбор игр?', 'sm.tooMany': 'Можно выбрать до {n} игр',
  'sm.know': 'Какие игры где стоят', 'sm.tell': 'Сообщать другим ПК, что установлено здесь', 'sm.tellHint': 'В вашу папку синхронизации попадёт список номеров установленных игр. Без папок, файлов и паролей',
  'sm.noSync': 'Чтобы Hex знал, какие игры стоят на другом ПК, откройте на обоих «Синхронизация между ПК» и включите её.',
};
const en = {
  'set.cat.stream': 'Playing from another PC', 'set.cat.streamHint': 'The game runs on one computer, you play at another',
  'set.cat.streamgames': 'Single games',
  'sm.from.game': 'Play from {pc}', 'sm.from.hex': 'Play from {pc} through Hex', 'sm.from.desktop': 'Open the desktop of {pc}', 'sm.from.steam': 'Play from {pc} through Steam',
  'sm.fromAny': 'Play from another PC',
  'sm.stage': 'Connecting to {pc}...',
  'sm.look': 'Looking for {pc}', 'sm.wake': 'Waking {pc}', 'sm.wakeHint': 'This usually takes less than a minute. It connects by itself as soon as the PC answers.', 'sm.stop': 'Stop waiting',
  'sm.silent': '{pc} does not answer', 'sm.lateHint': 'Two minutes have passed without an answer. Check that the PC has power, is on the same network and may be woken over the network.',
  'sm.silentHint': 'Turn it on yourself. To let Hex wake it, enter the address of its network card under "Playing from another PC".', 'sm.try': 'Connect anyway',
  'sm.steamHint': 'Opening the game in Steam. Press Stream there and choose {pc}', 'sm.opening': 'Opening {pc}', 'sm.openingApp': 'Opening Moonlight',
  'sm.e.noMoonlight': 'Moonlight was not found on this computer', 'sm.e.notPaired': 'Moonlight is not paired with {pc} yet. Open Moonlight and choose it there',
  'sm.e.gone': '{pc} does not offer this any more. Open Moonlight to refresh its list', 'sm.e.failed': 'Could not connect to {pc}',
  'sm.intro': 'The game runs on a strong PC; picture, sound and controls are here. That PC needs Sunshine, Apollo or Vibepollo.',
  'sm.here': 'Play here', 'sm.site': 'Open the Moonlight site', 'sm.siteHint': 'Playing from another PC needs this free program. It is not installed here yet',
  'sm.pair': 'Moonlight is not paired with any PC yet. Open it, choose your PC and enter the code it shows on that PC.',
  'sm.openApp': 'Open Moonlight', 'sm.openAppHint': 'Add a PC, refresh its games, change the quality',
  'sm.pc.hex': 'Has Hex Launcher', 'sm.pc.desktop': 'Has its desktop', 'sm.pc.apps': 'Single games only', 'sm.pc.wake': 'Hex wakes it when it sleeps', 'sm.pc.noWake': 'You turn it on yourself',
  'sm.openHex': 'Open Hex there', 'sm.openDesktop': 'Open its desktop', 'sm.mac': 'Wake-up address',
  'sm.macTitle': 'Network card of {pc}', 'sm.macHint': 'The MAC address: six pairs of letters and digits. That PC shows it in the properties of its network connection. Hex wakes the PC with it, only in your home network.',
  'sm.macSaved': 'Address saved', 'sm.macGone': 'Address removed', 'sm.macBad': 'This is not a network card address. It has six pairs: 1C:83:41:00:0E:FF',
  'sm.host': 'Play from this PC', 'sm.hex': 'Hex on other screens', 'sm.hexHint': 'Hex Launcher on the list of {name}: a phone, laptop or TV with Moonlight then opens the whole console',
  'sm.doneAdd': 'Hex was added. If Moonlight does not show it, restart {name}.', 'sm.doneDel': 'Hex was taken off the list. If Moonlight still shows it, restart {name}.',
  'sm.removeAsk': 'Take Hex and the single games off the list?', 'sm.removeDo': 'Remove',
  'sm.ownList': 'Add Hex Launcher to the app list of {name} yourself: the list is in a file of its own, and Hex does not change it.',
  'sm.gamesHint': 'Show them in Moonlight beside Hex', 'sm.gamesIntro': 'The chosen games appear in Moonlight with covers of their own and start through Hex.',
  'sm.gamesNone': 'No games are installed on this PC', 'sm.gamesDone': 'The list of games was updated. If Moonlight shows the old one, restart {name}.',
  'sm.save': 'Done', 'sm.saveNone': 'Nothing changed', 'sm.leaveAsk': 'Save the chosen games?', 'sm.tooMany': 'You can choose up to {n} games',
  'sm.know': 'Which games are where', 'sm.tell': 'Tell my other PCs what is installed here', 'sm.tellHint': 'Your sync folder gets a list with the numbers of the installed games. No folders, files or passwords',
  'sm.noSync': 'To let Hex know which games another PC has, open "Sync between PCs" on both and turn it on.',
};
return { ru, en };
})();

// ==== emulators
export const emulators = (() => {
// Strings of games run by console emulators (Settings > Launchers and accounts, the game page, the library filter); i18n.js adds them to its two dictionaries.
const ru = {
  'src.emulators': 'Эмуляторы', 'emu.waiting': 'Ещё {n} {w}: сначала выберите для их списка ядро в RetroArch',
  'emu.system': 'Платформа', 'u.gameWait': 'игра ждёт|игры ждут|игр ждут',
  'emu.away': 'Диск отключён', 'emu.looking': 'Проверяю, подключён ли диск…', 'emu.awayHint': '«{t}» лежит на диске, который сейчас не подключён. Подключите его и запустите ещё раз', 'emu.joins': 'Его игры появятся в библиотеке',
  'emu.u.emus': 'эмулятор|эмулятора|эмуляторов', 'emu.and': '{a} и {b}', 'emu.doneGames': 'Добавлено: {n}. Игры появятся через несколько секунд',
  'emu.undoHint': 'Игры эмулятора тоже уйдут из библиотеки. Файлы, время и заметки останутся', 'emu.forgotten': 'Папка забыта. Игры её эмуляторов убраны, время и заметки сохранены',
  'emu.small': 'И ещё {n} {w} поменьше, для эмуляторов: {s}',
};
const en = {
  'src.emulators': 'Emulators', 'emu.waiting': '{n} more {w}: first choose a core for their list in RetroArch',
  'emu.system': 'Platform', 'u.gameWait': 'game waits|games wait|games wait',
  'emu.away': 'Drive offline', 'emu.looking': 'Checking whether the drive is connected…', 'emu.awayHint': '"{t}" is on a drive that is not connected now. Connect it and start the game again', 'emu.joins': 'Its games will join the library',
  'emu.u.emus': 'emulator|emulators', 'emu.and': '{a} and {b}', 'emu.doneGames': 'Added {n}. The games appear in a few seconds',
  'emu.undoHint': 'The emulator\'s games leave the library too. Files, times and notes stay', 'emu.forgotten': 'Folder forgotten. The games of its emulators are out of the library, their times and notes are kept',
  'emu.small': 'And {n} smaller {w} for emulators: {s}',
};
return { ru, en };
})();

// ==== controller
export const controller = (() => {
// Settings > Controller, the page to try a pad, and the pad as a mouse in a store's window.
const ru = {
  'set.cat.gamepadHint': 'Подключить, проверить, вибрация',
  'ctl.try': 'Проверить геймпад', 'ctl.tryHint': 'Кнопки, стики, вибрация',
  'ctl.confirm': 'Кнопка подтверждения',
  'ctl.c.auto': 'Авто', 'ctl.c.bottom': 'Нижняя', 'ctl.c.right': 'Правая', 'ctl.c.autoWhat': 'Авто: правая на Nintendo, нижняя на остальных',
  'ctl.dead': 'Не замечать лёгкие сдвиги стиков', 'ctl.d.small': 'Меньше', 'ctl.d.standard': 'Обычно', 'ctl.d.large': 'Больше',
  'ctl.mouse': 'Геймпад вместо мыши', 'ctl.mouseHint': 'В окнах магазинов',
  'ctl.mouseAsk': 'macOS спросит разрешение: Конфиденциальность → Универсальный доступ',
  'ctl.title': 'Проверка геймпада', 'ctl.buzz': 'Проверить вибрацию', 'ctl.buzzShort': 'Вибрация',
  'ctl.none': 'Подключите геймпад и нажмите любую кнопку',
  'ctl.driftL': 'Левый стик не возвращается в центр. Увеличьте «Не замечать лёгкие сдвиги стиков»', 'ctl.driftR': 'Правый стик не возвращается в центр. Увеличьте «Не замечать лёгкие сдвиги стиков»',
  'ctl.level.full': 'заряжен', 'ctl.level.medium': 'заряда достаточно', 'ctl.level.low': 'заряд низкий', 'ctl.level.empty': 'почти разряжен',
  'pad.low': 'Геймпад {name} почти разряжен', 'pad.gone': 'Геймпад отключился',
  'pr.padMouse': 'В том окне правый стик двигает указатель, триггер нажимает, {b} закрывает, {x} открывает клавиатуру.',
};
const en = {
  'set.cat.gamepadHint': 'Connect, test, vibration',
  'ctl.try': 'Try the controller', 'ctl.tryHint': 'Buttons, sticks, vibration',
  'ctl.confirm': 'Confirm button',
  'ctl.c.auto': 'Automatic', 'ctl.c.bottom': 'Bottom', 'ctl.c.right': 'Right', 'ctl.c.autoWhat': 'Automatic: right on Nintendo, bottom on others',
  'ctl.dead': 'Ignore small stick movements', 'ctl.d.small': 'Small', 'ctl.d.standard': 'Standard', 'ctl.d.large': 'Large',
  'ctl.mouse': 'Controller instead of a mouse', 'ctl.mouseHint': 'In store windows',
  'ctl.mouseAsk': 'macOS will ask for permission: Privacy → Accessibility',
  'ctl.title': 'Try the controller', 'ctl.buzz': 'Test vibration', 'ctl.buzzShort': 'Vibration',
  'ctl.none': 'Connect a controller and press any button',
  'ctl.driftL': 'The left stick does not return to the middle. Raise "Ignore small stick movements"', 'ctl.driftR': 'The right stick does not return to the middle. Raise "Ignore small stick movements"',
  'ctl.level.full': 'charged', 'ctl.level.medium': 'charge is fine', 'ctl.level.low': 'charge is low', 'ctl.level.empty': 'almost empty',
  'pad.low': 'Controller battery is low: {name}', 'pad.gone': 'Controller disconnected',
  'pr.padMouse': 'The right stick moves the pointer, the trigger clicks, {b} closes, {x} opens the keyboard.',
};
return { ru, en };
})();

// ==== cloudpad
export const cloudpad = (() => {
// Strings of GeForce NOW in a game's menu (js/stream.js), of connecting a game pad (js/parts/padpair.js) and of the interface sounds
// (js/sounds.js); i18n.js adds them to its two dictionaries.
const ru = {
  'gfn.any': 'Играть не на этом ПК', 'gfn.play': 'Играть через GeForce NOW', 'gfn.open': 'Открыть GeForce NOW', 'gfn.playHint': 'По вашему ярлыку. Время игры Hex не увидит', 'gfn.openHint': 'Игру выберете там. Время игры Hex не увидит',
  'gfn.starting': 'Запускаю в GeForce NOW', 'gfn.opened': 'Найдите игру в GeForce NOW', 'gfn.openedTip': 'Найдите игру в GeForce NOW. Если создать там её ярлык, Hex будет запускать её сразу',
  'gfn.gone': 'GeForce NOW на этом компьютере не найден', 'gfn.fail': 'Не удалось открыть GeForce NOW', 'gfn.fit': '{fit}. Возможно, она есть в GeForce NOW', 'gfn.fitHas': '{fit}. Можно играть через GeForce NOW',
  'pp.row': 'Подключить геймпад', 'pp.rowHint': 'Без провода, по Bluetooth', 'pp.which': 'Какой у вас геймпад?', 'pp.8bitdo': '8BitDo и похожие',
  'pp.how.dualsense': 'Держите PS и Create слева от сенсорной панели, пока подсветка не начнёт часто мигать.', 'pp.how.dualshock4': 'Держите PS и SHARE слева от сенсорной панели, пока подсветка не начнёт часто мигать.',
  'pp.how.xbox': 'Включите геймпад кнопкой Xbox. Затем держите кнопку сопряжения на верхнем торце, пока кнопка Xbox не замигает часто.',
  'pp.how.switch': 'Держите маленькую кнопку сверху, рядом с разъёмом, пока огоньки не побегут.',
  'pp.how.8bitdo': 'Включите геймпад и держите кнопку сопряжения три секунды, пока огоньки не замигают часто. Если есть переключатель режимов, поставьте X.', 'pp.how.8bitdoMac': 'Включите геймпад и держите кнопку сопряжения три секунды, пока огоньки не замигают часто. Если есть переключатель режимов, поставьте A.',
  'pp.then': 'Потом выберите геймпад в списке Bluetooth, вернитесь в Hex и нажмите на нём любую кнопку.', 'pp.open': 'Открыть Bluetooth', 'pp.fail': 'Не удалось открыть настройки Bluetooth', 'pp.came': 'Геймпад подключён: {name}', 'pp.cameAny': 'Геймпад подключён',
  'snd.row': 'Звуки меню',
};
const en = {
  'gfn.any': 'Play from elsewhere', 'gfn.play': 'Play through GeForce NOW', 'gfn.open': 'Open GeForce NOW', 'gfn.playHint': 'With your shortcut. Hex cannot count the play time', 'gfn.openHint': 'You choose the game there. Hex cannot count the play time',
  'gfn.starting': 'Starting in GeForce NOW', 'gfn.opened': 'Find the game in GeForce NOW', 'gfn.openedTip': 'Find the game in GeForce NOW. Create a shortcut to it there, and Hex will start it directly',
  'gfn.gone': 'GeForce NOW was not found on this computer', 'gfn.fail': 'Could not open GeForce NOW', 'gfn.fit': '{fit}. GeForce NOW may have it', 'gfn.fitHas': '{fit}. You can play it through GeForce NOW',
  'pp.row': 'Connect a controller', 'pp.rowHint': 'Without a cable, over Bluetooth', 'pp.which': 'Which controller do you have?', 'pp.8bitdo': '8BitDo and similar',
  'pp.how.dualsense': 'Hold PS and Create, left of the touchpad, until the light flashes quickly.', 'pp.how.dualshock4': 'Hold PS and SHARE, left of the touchpad, until the light flashes quickly.',
  'pp.how.xbox': 'Turn the controller on with the Xbox button. Then hold the pair button on its top edge until the Xbox button flashes quickly.',
  'pp.how.switch': 'Hold the small button on the top, next to the port, until the lights run back and forth.',
  'pp.how.8bitdo': 'Turn the controller on and hold the pair button for three seconds until the lights flash quickly. If it has a mode switch, set it to X.', 'pp.how.8bitdoMac': 'Turn the controller on and hold the pair button for three seconds until the lights flash quickly. If it has a mode switch, set it to A.',
  'pp.then': 'Then choose it in the Bluetooth list, come back to Hex and press any button on it.', 'pp.open': 'Open Bluetooth', 'pp.fail': 'Could not open the Bluetooth settings', 'pp.came': 'Controller connected: {name}', 'pp.cameAny': 'Controller connected',
  'snd.row': 'Menu sounds',
};
return { ru, en };
})();

// ==== phone
export const phone = (() => {
// Settings > Phone (js/parts/phonerows.js) and what the TV says about a phone. The phone's own page has its texts in crates/hex-phone/web/texts.js.
const ru = {
  'set.cat.phone': 'Телефон', 'set.cat.phoneHint': 'Пульт, клавиатура и библиотека на экране телефона',
  'phone.intro': 'Телефон станет пультом и клавиатурой для Hex. Приложение не нужно: страница открывается камерой, по домашней сети.',
  'phone.switch': 'Hex на телефоне', 'phone.offHint': 'Пока выключено, к Hex нельзя подключиться по сети',
  'phone.fireWin': 'Windows спросит про сеть: оставьте «Частные сети» и нажмите «Разрешить».',
  'phone.fireMac': 'macOS может спросить, принимать ли входящие подключения. Нажмите «Разрешить», иначе телефон не найдёт Mac.',
  'phone.fireLinux': 'Если в системе включён брандмауэр, разрешите в нём Hex. Сам Hex его не меняет.',
  'phone.safe': 'Пользуйтесь этим дома, а не в чужой сети: её хозяин может подменить страницу.',
  'phone.public': 'Телефон не найдёт этот компьютер, пока Windows считает вашу домашнюю сеть общедоступной.',
  'phone.netOpen': 'Сделать сеть частной в параметрах Windows', 'phone.netOpenHint': 'Свойства сети, затем «Частная сеть». Hex заметит это сам',
  'phone.netFail': 'Параметры не открылись. «Параметры», «Сеть и Интернет», «Свойства».',
  'phone.none': 'Этот ПК сейчас не в домашней сети. Подключите его к тому же Wi-Fi или роутеру, что и телефон.',
  'phone.busy': 'Не получилось открыть порт: он занят другой программой. Перезапустите Hex.',
  'phone.qr': 'QR-код для телефона', 'phone.scan': 'Наведите камеру телефона на код. Телефон должен быть в той же сети.',
  'phone.orType': 'Или откройте на телефоне адрес и введите код:', 'phone.life': 'Код на три минуты и для одного телефона.',
  'phone.showCode': 'Показать код', 'phone.add': 'Добавить телефон', 'phone.addHint': 'QR-код на три минуты',
  'phone.full': 'Подключено восемь телефонов, больше нельзя. Удалите тот, что не нужен.',
  'phone.devices': 'Телефоны', 'phone.here': 'На связи', 'phone.seen': 'Был на связи: {d}', 'phone.unnamed': 'Телефон',
  'phone.remove': 'Удалить', 'phone.removeAsk': 'Удалить «{name}»?',
  'phone.helpWin': 'Телефон не открывает страницу? «Безопасность Windows», «Брандмауэр», «Разрешить работу с приложением»: у Hex должна стоять отметка «Частная».',
  'phone.help': 'Телефон не открывает страницу? Проверьте, что он в той же сети и что брандмауэр пропускает Hex.',
  'phone.unknown': 'Эта система не сообщает, общедоступна ли сеть: выключайте телефон в чужих сетях.',
  'phone.paired': 'Телефон подключён: {name}',
};
const en = {
  'set.cat.phone': 'Phone', 'set.cat.phoneHint': 'A remote, a keyboard and the library on your phone',
  'phone.intro': 'Your phone becomes a remote and a keyboard for Hex. No app needed: the camera opens a page over your home network.',
  'phone.switch': 'Hex on the phone', 'phone.offHint': 'While this is off, nothing can connect to Hex over the network',
  'phone.fireWin': 'Windows will ask about the network: keep "Private networks" ticked and choose "Allow".',
  'phone.fireMac': 'macOS may ask whether to accept incoming connections. Choose "Allow", or the phone cannot find the Mac.',
  'phone.fireLinux': 'If a firewall is on, allow Hex in it. Hex never changes it itself.',
  'phone.safe': 'Use it at home, not in other people\'s networks: whoever runs one could replace the page.',
  'phone.public': 'A phone cannot find this computer while Windows calls your home network public.',
  'phone.netOpen': 'Make it private in Windows settings', 'phone.netOpenHint': 'Network properties, then "Private network". Hex notices by itself',
  'phone.netFail': 'The settings did not open. Look in Settings, Network & internet, Properties.',
  'phone.none': 'This PC is not in a home network right now. Connect it to the same Wi-Fi or router as the phone.',
  'phone.busy': 'The port could not be opened: another program uses it. Restart Hex.',
  'phone.qr': 'QR code for the phone', 'phone.scan': 'Point the phone\'s camera at the code. The phone must be in the same network.',
  'phone.orType': 'Or open this address on the phone and type the code:', 'phone.life': 'The code lasts three minutes and works for one phone.',
  'phone.showCode': 'Show the code', 'phone.add': 'Add a phone', 'phone.addHint': 'A QR code for three minutes',
  'phone.full': 'Eight phones are connected, that is the limit. Remove one you do not need.',
  'phone.devices': 'Phones', 'phone.here': 'Connected', 'phone.seen': 'Last connected: {d}', 'phone.unnamed': 'Phone',
  'phone.remove': 'Remove', 'phone.removeAsk': 'Remove "{name}"?',
  'phone.helpWin': 'The phone does not open the page? Windows Security, Firewall, "Allow an app through firewall": Hex needs the "Private" tick.',
  'phone.help': 'The phone does not open the page? Check that it is in the same network and that the firewall lets Hex through.',
  'phone.unknown': 'This system does not say whether a network is public: switch this off in networks that are not yours.',
  'phone.paired': 'Phone connected: {name}',
};
return { ru, en };
})();

// ==== year
export const year = (() => {
// Strings of "Your year in games" (js/views/yearreview.js) and of the calmer statistics pages; i18n.js adds them to its two dictionaries.
const ru = {
  'stats.dayPlayed': '{d}: {t}', 'stats.dayNone': '{d}: не играли', 'stats.h.day': 'День',
  'stats.idle': 'За последние 30 дней вы не играли', 'stats.idleLast': 'Последний раз: {g}, {d}', 'stats.toHistory': 'Открыть историю',
  'hist.earlier': 'Более ранние дни', 'hist.first': 'С этого дня Hex считает время. В магазине часов может быть больше',
  'stats.last30': 'За 30 дней', 'stats.lineToday': 'Сегодня {a}', 'stats.lineWeek': 'за 7 дней {b}', 'stats.often': 'Чаще всего',
  'stats.daysPlayed': '{n} {w} с играми', 'stats.gamesPlayed': '{n} {w}', 'hist.gone': 'Игра, которой больше нет в библиотеке',
  'yr.title': 'Ваш {y} год в играх', 'yr.titleM': '{m} в играх',
  'yr.hours': 'В {y} году вы играли', 'yr.hoursM': 'За {m} вы сыграли', 'yr.hoursSub': '{n} {w} с играми',
  'yr.top': 'Игра года', 'yr.topM': 'Игра месяца', 'yr.topSub': '{h} за {n} {w}', 'yr.month': 'Самый игровой месяц', 'yr.monthSub': '{h}, чаще всего {g}',
  'yr.evening': 'Самый долгий вечер', 'yr.day': 'Самый долгий день', 'yr.find': 'Новая находка', 'yr.findSub': 'Впервые запущена {d}. С тех пор {h}',
  'yr.back': 'Возвращение', 'yr.backSub': 'Вы не запускали её {gap} и вернулись {d}', 'yr.done': 'Пройдено', 'yr.doneSub': 'Последний раз вы играли {d}. Всего {h}',
  'yr.doneMore': 'Отмечено пройденными ещё: {n}', 'yr.trophies': 'Трофеи', 'yr.trophiesSub': 'Самый редкий: «{t}», {g}', 'yr.trophiesPct': 'Он есть у {p}% игроков',
  'yr.games': 'Разных игр', 'yr.gamesSub': 'Чаще всего: {g}', 'yr.and': '{a} и {b}',
  'yr.since': 'Считал Hex с {d}', 'yr.sinceOnly': 'По подсчёту Hex',
  'yr.dated': 'Трофеи Steam, дата которых известна',
  'yr.keep': 'На память', 'yr.save': 'Сохранить', 'yr.show': 'Показать в папке', 'yr.copy': 'Копировать', 'yr.saved': 'Сохранено: {f}', 'yr.copied': 'Картинка скопирована',
  'yr.saveFail': 'Не удалось сохранить картинку', 'yr.copyFail': 'Не удалось скопировать картинку', 'yr.showFail': 'Не удалось открыть папку',
  'yr.shape': 'Форма', 'yr.tall': 'Высокая', 'yr.wide': 'Широкая', 'yr.names': 'Названия игр', 'yr.time': 'Часы',
  'yr.private': 'Картинка остаётся у вас: Hex никуда её не отправляет', 'yr.preview': 'Картинка на память',
  'yr.prev': 'Предыдущая страница', 'yr.next': 'Следующая страница', 'yr.close': 'Закрыть', 'yr.page': 'Страница {n} из {m}', 'yr.h.page': 'Листать', 'yr.fail': 'Не удалось собрать итоги',
  'yr.c.year': 'Мой год в играх', 'yr.c.month': 'Мой месяц в играх', 'yr.c.trophies': '{n} {w}', 'yr.c.since': 'считает с {d}', 'u.trophy': 'трофей|трофея|трофеев',
};
const en = {
  'stats.dayPlayed': '{d}: {t}', 'stats.dayNone': '{d}: not played', 'stats.h.day': 'Day',
  'stats.idle': 'You have not played in the last 30 days', 'stats.idleLast': 'Last time: {g}, {d}', 'stats.toHistory': 'Open the history',
  'hist.earlier': 'Earlier days', 'hist.first': 'Hex has counted since this day. The store may show more hours',
  'stats.last30': 'Last 30 days', 'stats.lineToday': 'Today {a}', 'stats.lineWeek': 'last 7 days {b}', 'stats.often': 'Most played',
  'stats.daysPlayed': '{n} {w} with games', 'stats.gamesPlayed': '{n} {w}', 'hist.gone': 'A game that is no longer in the library',
  'yr.title': 'Your {y} in games', 'yr.titleM': '{m} in games',
  'yr.hours': 'In {y} you played for', 'yr.hoursM': 'In {m} you played for', 'yr.hoursSub': '{n} {w} with games',
  'yr.top': 'Game of the year', 'yr.topM': 'Game of the month', 'yr.topSub': '{h} on {n} {w}', 'yr.month': 'Your biggest month', 'yr.monthSub': '{h}, mostly {g}',
  'yr.evening': 'The longest evening', 'yr.day': 'The longest day', 'yr.find': 'A new find', 'yr.findSub': 'First started on {d}. {h} since then',
  'yr.back': 'Welcome back', 'yr.backSub': 'You had not started it for {gap} and came back on {d}', 'yr.done': 'Completed', 'yr.doneSub': 'You last played it on {d}. {h} in all',
  'yr.doneMore': 'Also marked as completed: {n}', 'yr.trophies': 'Trophies', 'yr.trophiesSub': 'The rarest: "{t}", {g}', 'yr.trophiesPct': '{p}% of players have it',
  'yr.games': 'Different games', 'yr.gamesSub': 'Most of all: {g}', 'yr.and': '{a} and {b}',
  'yr.since': 'Counted by Hex since {d}', 'yr.sinceOnly': 'Counted by Hex',
  'yr.dated': 'Steam trophies with a known date',
  'yr.keep': 'To keep', 'yr.save': 'Save', 'yr.show': 'Show in folder', 'yr.copy': 'Copy', 'yr.saved': 'Saved: {f}', 'yr.copied': 'The picture is copied',
  'yr.saveFail': 'Could not save the picture', 'yr.copyFail': 'Could not copy the picture', 'yr.showFail': 'Could not open the folder',
  'yr.shape': 'Shape', 'yr.tall': 'Tall', 'yr.wide': 'Wide', 'yr.names': 'Names of games', 'yr.time': 'Hours',
  'yr.private': 'The picture stays with you: Hex sends it nowhere', 'yr.preview': 'The picture to keep',
  'yr.prev': 'Previous page', 'yr.next': 'Next page', 'yr.close': 'Close', 'yr.page': 'Page {n} of {m}', 'yr.h.page': 'Turn pages', 'yr.fail': 'Could not put the year together',
  'yr.c.year': 'My year in games', 'yr.c.month': 'My month in games', 'yr.c.trophies': '{n} {w}', 'yr.c.since': 'counting since {d}', 'u.trophy': 'trophy|trophies|trophies',
};
return { ru, en };
})();

// ==== gamehelp
export const gamehelp = (() => {
// Strings of "Гайды и карты" of a game (js/views/gamehelp.js) and of the help with one trophy; i18n.js adds them to its two dictionaries.
const ru = {
  'help.title': 'Гайды и карты', 'help.wait': 'Смотрю, что есть для этой игры...', 'help.fail': 'Не удалось узнать, что есть для этой игры',
  'help.none': 'Точных ссылок для этой игры нет', 'help.noneHint': 'Гайды и карты найдёт обычный поиск', 'help.partial': 'Ответили не все сайты. Позже здесь может быть больше',
  'help.guides': 'Гайды игроков', 'help.wiki': 'Вики', 'help.wikiRu': 'Вики на русском', 'help.maps': 'Карты', 'help.achievements': 'Как получить трофеи',
  'help.walkthrough': 'Прохождение', 'help.fixes': 'Если игра не работает', 'help.discord': 'Discord игры', 'help.site': 'Сайт игры', 'help.search': 'Искать в интернете',
  'help.steamRu': 'Steam · {n} {w} на русском', 'help.steamEn': 'Steam · {n} {w} на английском', 'u.guide': 'гайд|гайда|гайдов',
  'help.toPhone': 'Открыть на телефоне', 'help.here': 'Открыть в браузере', 'help.opening': 'Открываю в браузере: {host}', 'help.sent': 'Ссылка на телефоне. Коснитесь её там',
  'help.phoneFail': 'Телефон не отвечает. Откройте на нём страницу Hex',
  'help.trophy': 'Найти, как получить', 'help.trophyPhone': 'Найти на телефоне, как получить',
};
const en = {
  'help.title': 'Guides and maps', 'help.wait': 'Looking for what there is for this game...', 'help.fail': 'Could not find out what there is for this game',
  'help.none': 'There are no certain links for this game', 'help.noneHint': 'A plain search finds guides and maps', 'help.partial': 'Not every site has answered. There may be more here later',
  'help.guides': 'Player guides', 'help.wiki': 'Wiki', 'help.wikiRu': 'Wiki in Russian', 'help.maps': 'Maps', 'help.achievements': 'How to get the trophies',
  'help.walkthrough': 'Walkthrough', 'help.fixes': 'If the game does not work', 'help.discord': 'Discord of the game', 'help.site': 'Website of the game', 'help.search': 'Search the web',
  'help.steamRu': 'Steam · {n} {w} in Russian', 'help.steamEn': 'Steam · {n} {w}', 'u.guide': 'guide|guides',
  'help.toPhone': 'Open on the phone', 'help.here': 'Open in the browser', 'help.opening': 'Opening in the browser: {host}', 'help.sent': 'The link is on the phone. Tap it there',
  'help.phoneFail': 'The phone does not answer. Open the page of Hex on it',
  'help.trophy': 'Find out how to get it', 'help.trophyPhone': 'Find out on the phone',
};
return { ru, en };
})();

// ==== trophywords
export const trophywords = (() => {
// Strings of the marked trophies, RetroAchievements and the trophies of RPCS3 (js/trophies.js, views/gametro.js, parts/retrorow.js); i18n.js adds them to its two dictionaries.
const ru = {
  'tro.pin': 'Закрепить', 'tro.unpin': 'Открепить', 'tro.pinned': 'Закреплён', 'tro.next': 'Дальше: {n}', 'tro.pinsFull': 'Закрепить можно пять трофеев игры. Сначала открепите один',
  'tro.show': 'Показать, что это', 'tro.showHint': 'Нажмите, чтобы узнать, что это',
  'tro.grade.ultraRare': 'Платина', 'tro.grade.veryRare': 'Золото', 'tro.grade.rare': 'Серебро', 'tro.grade.common': 'Бронза',
  'tro.gone': 'Чтобы видеть новые трофеи, войдите в Steam', 'u.platinum': 'платина|платины|платин',
  'ra.key': 'Мой ключ RetroAchievements', 'ra.keyHint': 'Трофеи игр эмуляторов. Ключ остаётся на этом ПК', 'ra.on': 'Трофеи игр эмуляторов: {u}', 'ra.bad': 'Сайт больше не принимает этот ключ. Введите новый',
  'ra.name': 'Имя на RetroAchievements', 'ra.nameHint': 'Как в вашем профиле на retroachievements.org', 'ra.ask': 'Ключ Web API', 'ra.askHint': 'Он есть в настройках retroachievements.org, раздел Keys',
  'ra.enter': 'Ввести ключ', 'ra.change': 'Ввести другой ключ', 'ra.clear': 'Удалить ключ', 'ra.how': 'Где взять ключ', 'ra.wait': 'Проверяю ключ...', 'ra.done': 'Готово. Трофеи появятся на страницах игр',
  'ra.err.user': 'На RetroAchievements нет такого имени', 'ra.err.key': 'Ключ не подошёл. Скопируйте его ещё раз', 'ra.err.network': 'RetroAchievements не отвечает. Попробуйте позже',
};
const en = {
  'tro.pin': 'Pin', 'tro.unpin': 'Unpin', 'tro.pinned': 'Pinned', 'tro.next': 'Next: {n}', 'tro.pinsFull': 'You can pin five trophies of a game. Unpin one first',
  'tro.show': 'Show what it is', 'tro.showHint': 'Press to see what it is',
  'tro.grade.ultraRare': 'Platinum', 'tro.grade.veryRare': 'Gold', 'tro.grade.rare': 'Silver', 'tro.grade.common': 'Bronze',
  'tro.gone': 'Sign in to Steam to see new trophies', 'u.platinum': 'platinum|platinums|platinums',
  'ra.key': 'My RetroAchievements key', 'ra.keyHint': 'Trophies of emulated games. The key stays on this PC', 'ra.on': 'Trophies of emulated games: {u}', 'ra.bad': 'The site no longer accepts this key. Enter a new one',
  'ra.name': 'Your name on RetroAchievements', 'ra.nameHint': 'As in your profile on retroachievements.org', 'ra.ask': 'Web API key', 'ra.askHint': 'It is in the settings of retroachievements.org, under Keys',
  'ra.enter': 'Enter the key', 'ra.change': 'Enter another key', 'ra.clear': 'Remove the key', 'ra.how': 'Where to get the key', 'ra.wait': 'Checking the key...', 'ra.done': 'Done. The trophies appear on the pages of the games',
  'ra.err.user': 'Nobody on RetroAchievements has this name', 'ra.err.key': 'The key was not accepted. Copy it again', 'ra.err.network': 'RetroAchievements does not answer. Try again later',
};
return { ru, en };
})();

// ==== willrun
export const willrun = (() => {
// Strings of "will it run here?" (js/parts/willrun.js); i18n.js adds them to its two dictionaries. {pc} is one of the fit.pc* words.
const ru = {
  'fit.title': 'Пойдёт ли на этом ПК', 'fit.pc': 'на этом ПК', 'fit.pcMac': 'на этом Mac',
  'fit.well': 'Хорошо пойдёт {pc}', 'fit.enough': 'Должна пойти: минимальные требования выполнены',
  'fit.below.graphics': 'Пойдёт, но видеокарта слабее рекомендуемой', 'fit.below.processor': 'Пойдёт, но процессор слабее рекомендуемого',
  'fit.below.memory': 'Пойдёт, но рекомендуют {need} ГБ памяти, а здесь {have}', 'fit.below.videoMemory': 'Пойдёт, но видеопамяти меньше, чем рекомендуют',
  'fit.below.many': 'Пойдёт, но до рекомендуемых требований не дотягивает',
  'fit.no.memory': 'Нужно {need} ГБ памяти, а здесь {have}', 'fit.no.graphics': 'Видеокарта слабее минимальных требований', 'fit.no.processor': 'Процессор слабее минимальных требований',
  'fit.no.videoMemory': 'Видеопамяти меньше, чем нужно как минимум', 'fit.no.disk': 'Не хватит места ни на одном диске: нужно {need} ГБ',
  'fit.no.system': 'Нужна Windows {need}', 'fit.no.systemMac': 'Нужна macOS {need}, а здесь {have}',
  'fit.partly.graphics': 'Остальное подходит, но видеокарту точно не сравнить', 'fit.partly.processor': 'Остальное подходит, но процессор точно не сравнить',
  'fit.partly.many': 'Точно не сказать: сравнить можно не всё', 'fit.strange.graphics': 'Остальное подходит, но эту видеокарту Hex не знает', 'fit.strange.processor': 'Остальное подходит, но этот процессор Hex не знает',
  'fit.newer.graphics': 'Скорее всего пойдёт: видеокарта новее, чем список Hex', 'fit.newer.processor': 'Скорее всего пойдёт: процессор новее, чем список Hex',
  'fit.unsure': 'Точно не сказать: требования слишком общие', 'fit.unsure.system': 'Сделана для других процессоров: как пойдёт здесь, неизвестно', 'fit.unsure.systemMac': 'Сделана для старых версий macOS: пойдёт ли здесь, неизвестно',
  'fit.crossover': 'Нужна Windows: {pc} только через CrossOver', 'fit.crossover.good': 'Нужна Windows, но через CrossOver должна пойти хорошо', 'fit.crossover.mixed': 'Нужна Windows, а через CrossOver пойдёт с оговорками', 'fit.crossover.bad': 'Нужна Windows, и через CrossOver, скорее всего, не пойдёт',
  'fit.proton': 'Игра для Windows: здесь только через Proton', 'fit.proton.good': 'Игра для Windows, но через Proton идёт хорошо', 'fit.proton.mixed': 'Игра для Windows, через Proton идёт с оговорками', 'fit.proton.bad': 'Игра для Windows, и через Proton не идёт',
  'fit.deck.3': 'Проверена для Steam Deck', 'fit.deck.2': 'На Steam Deck играть можно, но с оговорками', 'fit.deck.1': 'На Steam Deck не поддерживается',
  'fit.min': 'Минимальные', 'fit.rec': 'Рекомендуемые', 'fit.wish': 'Здесь вряд ли пойдёт',
};
const en = {
  'fit.title': 'Will it run on this PC', 'fit.pc': 'this PC', 'fit.pcMac': 'this Mac',
  'fit.well': 'Runs well on {pc}', 'fit.enough': 'Should run: the minimum requirements are met',
  'fit.below.graphics': 'Runs, but the graphics card is below the recommended one', 'fit.below.processor': 'Runs, but the processor is below the recommended one',
  'fit.below.memory': 'Runs, but {need} GB of memory is recommended, {pc} has {have}', 'fit.below.videoMemory': 'Runs, but with less video memory than recommended',
  'fit.below.many': 'Runs, but below the recommended requirements',
  'fit.no.memory': 'Needs {need} GB of memory, {pc} has {have}', 'fit.no.graphics': 'The graphics card is below the minimum requirements', 'fit.no.processor': 'The processor is below the minimum requirements',
  'fit.no.videoMemory': 'Less video memory than the minimum', 'fit.no.disk': 'Not enough space on any drive: {need} GB needed',
  'fit.no.system': 'Needs Windows {need}', 'fit.no.systemMac': 'Needs macOS {need}, {pc} has {have}',
  'fit.partly.graphics': 'The rest is enough, but the graphics card is hard to compare', 'fit.partly.processor': 'The rest is enough, but the processor is hard to compare',
  'fit.partly.many': 'Not sure: only some of it can be compared', 'fit.strange.graphics': 'The rest is enough, but Hex does not know this graphics card', 'fit.strange.processor': 'The rest is enough, but Hex does not know this processor',
  'fit.newer.graphics': 'Probably runs: the graphics card is newer than the list in Hex', 'fit.newer.processor': 'Probably runs: the processor is newer than the list in Hex',
  'fit.unsure': 'Not sure: the requirements are too vague', 'fit.unsure.system': 'Made for other processors: how it runs here is not known', 'fit.unsure.systemMac': 'Made for old versions of macOS: not known if it runs here',
  'fit.crossover': 'Needs Windows; on {pc} only through CrossOver', 'fit.crossover.good': 'Needs Windows, but should run well through CrossOver', 'fit.crossover.mixed': 'Needs Windows; through CrossOver it runs with issues', 'fit.crossover.bad': 'Needs Windows, and is unlikely to run through CrossOver',
  'fit.proton': 'Made for Windows; here only through Proton', 'fit.proton.good': 'Made for Windows, but runs well through Proton', 'fit.proton.mixed': 'Made for Windows; through Proton it runs with issues', 'fit.proton.bad': 'Made for Windows, and does not run through Proton',
  'fit.deck.3': 'Verified for Steam Deck', 'fit.deck.2': 'Playable on Steam Deck, with some limits', 'fit.deck.1': 'Not supported on Steam Deck',
  'fit.min': 'Minimum', 'fit.rec': 'Recommended', 'fit.wish': 'Unlikely to run here',
};
return { ru, en };
})();

// ==== next
export const next = (() => {
// Strings of "Play next" (js/playnext.js, js/views/playnext.js), of the note on the game page and of what the picker learns; i18n.js adds them to its two dictionaries.
const ru = {
  'nx.title': 'На очереди', 'nx.mark': 'Играть следующей', 'nx.at': '{n} из {m}', 'nx.move': 'Переместить', 'nx.remove': 'Убрать', 'nx.moving': 'Выберите место стрелками',
  'nx.added': '«{t}» на очереди. Список там же, где «Во что поиграть?»', 'nx.removed': '«{t}» больше не на очереди', 'nx.over': '{s}: «{t}». Игра ушла из очереди',
  'nx.full': 'На очереди уже {n} игр. Уберите одну, чтобы добавить эту', 'nx.then': '{s}. Дальше «{n}»', 'nx.go': 'Открыть', 'nx.goHint': 'Следующая игра', 'nx.openHint': 'Открыть игру',
  'nx.fail': 'Не удалось изменить очередь', 'nx.back': '«{t}» снова на очереди', 'nx.never': 'Ещё не запускали',
  'wp.why.added': 'Недавно в библиотеке', 'wp.forget': 'Забыть мои отказы', 'wp.forgot': 'Hex забыл, что вы откладывали',
  'wp.time.60': 'час', 'wp.mode.together': 'поиграть с друзьями', 'wp.none.together': 'Нет игр на нескольких игроков',
  'wp.why.with.local': 'Можно играть за одним экраном', 'wp.why.with.coop': 'Есть совместное прохождение', 'wp.why.with.online': 'Игра по сети',
};
const en = {
  'nx.title': 'Play next', 'nx.mark': 'Play next', 'nx.at': '{n} of {m}', 'nx.move': 'Move', 'nx.remove': 'Remove', 'nx.moving': 'Choose a place with the arrows',
  'nx.added': '"{t}" is up next. The list is where "What to play?" is', 'nx.removed': '"{t}" is no longer up next', 'nx.over': '{s}: "{t}". It left Play next',
  'nx.full': 'Play next has {n} games already. Remove one to add this', 'nx.then': '{s}. Next is "{n}"', 'nx.go': 'Open', 'nx.goHint': 'Next game', 'nx.openHint': 'Open the game',
  'nx.fail': 'Could not change Play next', 'nx.back': '"{t}" is up next again', 'nx.never': 'Not started yet',
  'wp.why.added': 'New in your library', 'wp.forget': 'Forget what I skipped', 'wp.forgot': 'Hex forgot what you had put off',
  'wp.time.60': 'an hour', 'wp.mode.together': 'play with friends', 'wp.none.together': 'No games for several players',
  'wp.why.with.local': 'Plays on one screen together', 'wp.why.with.coop': 'Has co-op', 'wp.why.with.online': 'Online multiplayer',
};
return { ru, en };
})();

// ==== pcsync
export const pcsync = (() => {
// Strings of Settings > Sync between PCs; i18n.js adds them to its two dictionaries.
const ru = {
  'sync.rowHint': 'Hex одинаковый на всех ваших ПК, через вашу папку: OneDrive, Syncthing, сетевой диск',
  'sync.intro': 'Библиотека, главный экран, желаемое и ваши настройки будут одинаковыми на всех ваших ПК. Выберите на каждом одну и ту же общую папку.',
  'sync.switch': 'Синхронизация', 'sync.switchHint': 'Без сервера: данные лежат только в вашей папке. Кто может её открыть, увидит ваши игры (и скрытые), заметки, картинки и имена ваших ПК',
  'sync.st.ok': 'Всё синхронизировано', 'sync.st.run': 'Синхронизирую...', 'sync.st.wait': 'Жду файлы другого ПК из облака', 'sync.st.new': 'На другом ПК более новый Hex', 'sync.st.soon': 'Скоро начну', 'sync.st.last': 'Последний раз: {d}',
  'sync.act.now': 'Нажмите, чтобы синхронизировать сейчас. Обычно Hex делает это сам', 'sync.act.wait': 'Продолжу сам, когда они появятся. Нажмите, чтобы проверить сейчас', 'sync.act.new': 'Закройте Hex и запустите снова: он предложит обновление',
  'sync.act.folder': 'Данные здесь целы. Нажмите, чтобы выбрать папку', 'sync.act.again': 'Данные здесь целы. Нажмите, чтобы попробовать ещё раз',
  'sync.note': 'Свои у каждого ПК: папки, окно, размер текста, язык, обои, моды, дополнения и параметры запуска. Пароли, входы в магазины и список установленных игр здесь не передаются.',
  'sync.e.noFolder': 'Папка сейчас недоступна', 'sync.e.noWrite': 'Не получается записать в папку: проверьте права и место', 'sync.e.safety': 'Не удалось сделать резервную копию перед синхронизацией',
  'sync.lock': 'Защитить паролем', 'sync.lockHint': 'Без пароля всё в папке, и скрытые игры тоже, прочитает любой, кто может её открыть',
  'sync.lockSet': 'Включён', 'sync.lockNone': 'Нет', 'sync.lockOn': 'Файлы в папке зашифрованы', 'sync.lockAgain': 'Файлы зашифрованы. В этой системе нет хранилища паролей, поэтому Hex спросит пароль после каждого запуска',
  'sync.lockDone': 'Папка защищена. Другие ваши ПК спросят пароль. Старые версии файлов могут ещё какое-то время лежать в корзине облака',
  'sync.switchLocked': 'Без сервера: данные лежат только в вашей папке и зашифрованы паролем',
  'sync.forgot': 'Не помню пароль', 'sync.lostHint': 'Начать папку заново с тем, что есть на этом ПК', 'sync.lostTitle': 'Начать папку заново',
  'sync.lostText': 'Файлы Hex в папке удалятся, и резервные копии и сохранения игр в ней тоже. Библиотеки на ваших ПК останутся целы: этот ПК запишет свою, остальные добавят свои с новым паролем. Придумайте новый пароль.',
  'sync.p.enter': 'Пароль папки', 'sync.p.enterHint': 'Тот, что вы задали на другом ПК. Он нужен один раз.', 'sync.p.go': 'Открыть', 'sync.p.wrong': 'Этот пароль не подходит. Попробуйте ещё раз.',
  'sync.p.newHint': 'Восстановить забытый пароль нельзя. Тогда папку можно начать заново с любого ПК, где всё есть: на самих ПК ничего не пропадёт.',
  'sync.p.next': 'Дальше', 'sync.p.again': 'Пароль ещё раз', 'sync.p.againHint': 'Чтобы не было опечатки.', 'sync.p.set': 'Защитить',
  'sync.p.short': 'Слишком коротко: нужно хотя бы {n} знаков. Хорошо подходят несколько слов.', 'sync.p.differ': 'Пароли не совпали. Введите новый пароль ещё раз.',
  'sync.p.change': 'Сменить пароль', 'sync.p.changeHint': 'Старый пароль больше не откроет папку. Каждый ваш ПК один раз спросит новый.',
  'sync.p.off': 'Убрать пароль', 'sync.p.offTitle': 'Убрать пароль папки?', 'sync.p.offNote': 'Файлы снова сможет прочитать каждый, кто может открыть папку.',
  'sync.p.goneNote': 'Если пароль убрали не вы, папку изменил кто-то другой. Тогда не продолжайте и выберите другую папку.', 'sync.p.goneGo': 'Продолжить без пароля',
  'sync.act.enter': 'Данные здесь целы. Нажмите, чтобы ввести пароль', 'sync.act.enterNew': 'Не вводите здесь старый пароль. Нажмите, чтобы ввести новый', 'sync.act.gone': 'Данные здесь целы. Нажмите, чтобы решить, что дальше', 'sync.act.open': 'В папке есть файл без защиты, Hex его не читает. Возможно, на другом ПК старый Hex',
  'sync.askToast': 'Синхронизация ждёт пароль папки: раздел «Синхронизация между ПК» в настройках',
  'sync.e.askPassword': 'Папка защищена паролем', 'sync.e.passwordChanged': 'Пароль папки сменили', 'sync.e.passwordGone': 'У папки больше нет пароля', 'sync.e.notYet': 'Ещё не все файлы других ПК пришли. Попробуйте, когда всё синхронизируется',
  'sync.e.full': 'На диске этого ПК нет места', 'sync.e.failed': 'Не получилось синхронизировать',
};
const en = {
  'sync.rowHint': 'The same Hex on all your PCs, through your own folder: OneDrive, Syncthing, a network drive',
  'sync.intro': 'Your library, Home, wishlist and settings stay the same on all your PCs. Choose the same shared folder on each of them.',
  'sync.switch': 'Sync', 'sync.switchHint': 'No server: the data is only in your folder. Whoever can open it sees your games (hidden ones too), your notes, pictures and the names of your PCs',
  'sync.st.ok': 'Up to date', 'sync.st.run': 'Syncing...', 'sync.st.wait': 'Waiting for files of another PC from the cloud', 'sync.st.new': 'Another PC has a newer Hex', 'sync.st.soon': 'Starts soon', 'sync.st.last': 'Last time: {d}',
  'sync.act.now': 'Select to sync now. Hex usually does it by itself', 'sync.act.wait': 'Goes on by itself when they arrive. Select to check now', 'sync.act.new': 'Close Hex and start it again: it will offer the update',
  'sync.act.folder': 'Your data here is fine. Select to choose the folder', 'sync.act.again': 'Your data here is fine. Select to try again',
  'sync.note': 'Each PC keeps its own folders, window, text size, language, wallpaper, mods, add-ons and launch options. Passwords, store sign-ins and the list of installed games are not shared here.',
  'sync.e.noFolder': 'The folder is not available now', 'sync.e.noWrite': 'Cannot write to the folder: check the permissions and the space', 'sync.e.safety': 'Could not make a backup before the sync',
  'sync.lock': 'Protect with a password', 'sync.lockHint': 'Without one, whoever can open the folder reads everything in it, hidden games too',
  'sync.lockSet': 'On', 'sync.lockNone': 'None', 'sync.lockOn': 'The files in the folder are encrypted', 'sync.lockAgain': 'The files are encrypted. This system has no store for passwords, so Hex asks after each start',
  'sync.lockDone': 'The folder is protected. Your other PCs will ask for the password. Older versions of the files may stay in the bin of the cloud for a while',
  'sync.switchLocked': 'No server: the data is only in your folder, encrypted with a password',
  'sync.forgot': 'I do not know the password', 'sync.lostHint': 'Start the folder anew with what is on this PC', 'sync.lostTitle': 'Start the folder anew',
  'sync.lostText': 'The files of Hex in the folder are deleted, the backups and game saves in it too. The libraries on your PCs stay as they are: this PC writes its own, the others add theirs with the new password. Choose a new password.',
  'sync.p.enter': 'Password of the folder', 'sync.p.enterHint': 'The one you set on another PC. It is needed once.', 'sync.p.go': 'Open', 'sync.p.wrong': 'This is not the password. Try again.',
  'sync.p.newHint': 'A lost password cannot be brought back. The folder can then be started anew from any PC that still has everything: nothing on your PCs is lost.',
  'sync.p.next': 'Next', 'sync.p.again': 'The password again', 'sync.p.againHint': 'So that no typing mistake gets in.', 'sync.p.set': 'Protect',
  'sync.p.short': 'Too short: it needs at least {n} characters. A few words work well.', 'sync.p.differ': 'The two were not the same. Type the new password again.',
  'sync.p.change': 'Change the password', 'sync.p.changeHint': 'The old password will no longer open the folder. Each of your PCs asks for the new one once.',
  'sync.p.off': 'Remove the password', 'sync.p.offTitle': 'Remove the password of the folder?', 'sync.p.offNote': 'Everybody who can open the folder can read the files again.',
  'sync.p.goneNote': 'If you did not remove it, somebody else changed the folder. Do not go on then, and choose another folder.', 'sync.p.goneGo': 'Go on without a password',
  'sync.act.enter': 'Your data here is fine. Select to enter the password', 'sync.act.enterNew': 'Do not type an old password here. Select to enter the new one', 'sync.act.gone': 'Your data here is fine. Select to decide what to do', 'sync.act.open': 'A file in the folder is not protected, and Hex does not read it. Another PC may have an older Hex',
  'sync.askToast': 'Sync waits for the password of the folder: "Sync between PCs" in the settings',
  'sync.e.askPassword': 'The folder has a password', 'sync.e.passwordChanged': 'The password of the folder was changed', 'sync.e.passwordGone': 'The folder has no password any more', 'sync.e.notYet': 'Not all files of your other PCs have arrived. Try again when everything is synced',
  'sync.e.full': 'The disk of this PC is full', 'sync.e.failed': 'The sync did not work',
};
return { ru, en };
})();

// ==== pcsaves
export const pcsaves = (() => {
// Strings of game saves that go on on another PC (savesgate.js, views/saves.js, parts/syncrows.js); i18n.js adds them to its two dictionaries.
const ru = {
  'svt.row': 'Продолжать на другом ПК', 'svt.rowHint': 'Когда вы нажмёте «Играть» на другом ПК, прогресс уже будет там',
  'svt.all': 'Передавать сохранения на другие ПК', 'svt.allHint': 'Продолжайте с того же места на любом ПК. Кроме игр, которые переносит сам магазин', 'svo.all': 'Как для всех игр: {v}',
  'svt.look': 'Проверяю сохранения...', 'svt.putting': 'Переношу сохранения...', 'svt.took': 'Игра продолжится с того места, где вы были на «{pc}»',
  'svt.away': 'Общая папка не отвечает. Игра начнётся с сохранений этого ПК',
  'svt.askTitle': 'Откуда продолжить?', 'svt.askText': 'На двух ПК разные сохранения. Второй вариант останется в копиях сохранений этой игры.',
  'svt.here': 'Этот ПК', 'svt.newer': 'Новее', 'svt.other': 'Другой ПК', 'svt.played': 'Сыграно {d}', 'svt.none': 'Сохранений нет', 'svt.noTime': 'Время неизвестно',
  'svt.coming': 'Сохранения с «{pc}» ещё в пути', 'svt.comingText': 'Игра запустится сама, как только они придут.', 'svt.busyText': 'Игра запустится сама, как только он закончит.', 'svt.anyway': 'Начать без них',
  'svt.cannot': 'Начать без сохранений с «{pc}»?', 'svt.newerText': 'Там более новый Hex. Обновите его и здесь.', 'svt.foreignText': 'Там другая версия игры, и её сохранения сюда не подходят. Ваши остаются на месте.',
  'svt.no.cloud': 'Между вашими ПК сохранения этой игры переносит сам магазин', 'svt.no.store': 'Hex переносит на другой ПК только сохранения игр Steam, Epic и GOG',
  'svt.no.synced': 'Папку с этими сохранениями уже переносит ваше облако', 'svt.no.large': 'Сохранения больше {size}: на другой ПК Hex их не переносит',
  'svt.no.own': 'На другой ПК не переносятся: папки для этой игры выбраны вручную', 'svt.no.registry': 'На другой ПК не переносятся: часть сохранений лежит в реестре',
  'svt.no.any': 'На другой ПК не переносятся: Hex не уверен, где эта игра хранит всё нужное',
  'svt.e.away': 'Общая папка сейчас недоступна. Отправлю позже', 'svt.e.password': 'Чтобы сохранения переносились, введите пароль общей папки в разделе «Синхронизация между ПК»', 'svt.e.program': 'Среди сохранений есть программа. Такие Hex не переносит', 'svt.e.names': 'Имена некоторых файлов подходят не для всех систем',
  'sv.k.before': 'До сохранений с другого ПК', 'sv.k.choice': 'Вариант, который вы не выбрали',
};
const en = {
  'svt.row': 'Continue on another PC', 'svt.rowHint': 'When you press Play on another PC, your progress is already there',
  'svt.all': 'Carry game saves to other PCs', 'svt.allHint': 'Go on from the same place on any PC. Except games whose store does it itself', 'svo.all': 'As for all games: {v}',
  'svt.look': 'Checking the saves...', 'svt.putting': 'Bringing the saves over...', 'svt.took': 'Continuing from where you were on "{pc}"',
  'svt.away': 'The shared folder does not answer. The game starts with the saves of this PC',
  'svt.askTitle': 'Where to continue from?', 'svt.askText': 'The saves on the two PCs differ. The other one stays in the backups of this game\'s saves.',
  'svt.here': 'This PC', 'svt.newer': 'Newer', 'svt.other': 'Another PC', 'svt.played': 'Played {d}', 'svt.none': 'No saves', 'svt.noTime': 'Time unknown',
  'svt.coming': 'The saves from "{pc}" are still on their way', 'svt.comingText': 'The game starts by itself as soon as they arrive.', 'svt.busyText': 'The game starts by itself when that is done.', 'svt.anyway': 'Start without them',
  'svt.cannot': 'Start without the saves from "{pc}"?', 'svt.newerText': 'That PC has a newer Hex. Update it here too.', 'svt.foreignText': 'That PC has another version of the game, and its saves do not fit here. Yours stay as they are.',
  'svt.no.cloud': 'The store itself carries the saves of this game between your PCs', 'svt.no.store': 'Hex carries only the saves of Steam, Epic and GOG games to another PC',
  'svt.no.synced': 'Your cloud already carries the folder with these saves', 'svt.no.large': 'The saves are larger than {size}: Hex does not carry them to another PC',
  'svt.no.own': 'Not carried to another PC: the folders of this game were chosen by hand', 'svt.no.registry': 'Not carried to another PC: some of the saves are in the registry',
  'svt.no.any': 'Not carried to another PC: Hex is not sure where this game keeps everything',
  'svt.e.away': 'The shared folder is not available now. Hex will send them later', 'svt.e.password': 'To bring saves over, enter the password of the shared folder under "Sync between PCs"', 'svt.e.program': 'There is a program among the saves. Hex does not carry those', 'svt.e.names': 'Some file names do not work on every system',
  'sv.k.before': 'Before the saves of another PC', 'sv.k.choice': 'The one you did not choose',
};
return { ru, en };
})();

// ==== steamshelves
export const steamshelves = (() => {
// "Shelves from Steam" on the page of Steam (parts/shelvesrow.js); i18n.js adds them to its two dictionaries.
const ru = {
  'sh.row': 'Коллекции и избранное из Steam', 'sh.ask': 'Добавить коллекции и избранное из Steam?', 'sh.fav': 'избранное {n}', 'sh.hid': 'скрытые {n}', 'sh.coll': 'коллекции {n}',
  'sh.only': 'Hex только добавит. В Steam ничего не меняется', 'sh.partly': 'только добавленные вручную', 'sh.left': 'Нет в библиотеке Hex: {n}',
  'sh.done': 'Добавлено из Steam: {n}', 'sh.fail': 'Не удалось добавить коллекции и избранное из Steam',
};
const en = {
  'sh.row': 'Collections and favourites from Steam', 'sh.ask': 'Add the collections and favourites from Steam?', 'sh.fav': 'favourites {n}', 'sh.hid': 'hidden {n}', 'sh.coll': 'collections {n}',
  'sh.only': 'Hex only adds. Nothing changes in Steam', 'sh.partly': 'only games added by hand', 'sh.left': 'Not in your Hex library: {n}',
  'sh.done': 'Added from Steam: {n}', 'sh.fail': 'Could not add the collections and favourites from Steam',
};
return { ru, en };
})();

// ==== storesaves
export const storesaves = {
  ru: {
    'sv.by.gog': 'по данным GOG', 'sv.by.epic': 'по данным Epic',
    'sv.xbox': 'Xbox хранит сохранения этой игры сам', 'sv.xboxHint': 'Они в вашем аккаунте Xbox. Если часть лежит в файлах, укажите их папку',
  },
  en: {
    'sv.by.gog': 'according to GOG', 'sv.by.epic': 'according to Epic',
    'sv.xbox': 'Xbox keeps the saves of this game itself', 'sv.xboxHint': 'They are in your Xbox account. If some are in files, choose their folder',
  },
};

// ==== steamentry
export const steamentry = (() => {
// Strings of the row "Hex in your Steam library"; i18n.js adds them to its two dictionaries.
const ru = {
  'se.row': 'Hex в библиотеке Steam', 'se.hint': 'Со своей обложкой: для Big Picture и Steam Deck',
  'se.ask': 'Перезапустить Steam?', 'se.add': 'Добавить', 'se.remove': 'Убрать',
  'se.added': 'Hex теперь в библиотеке Steam', 'se.removed': 'Hex убран из библиотеки Steam',
  'se.err.busy': 'Steam уже перезапускается', 'se.err.file': 'Список программ Steam не читается. Hex его не менял', 'se.err.other': 'Не удалось изменить библиотеку Steam',
};
const en = {
  'se.row': 'Hex in your Steam library', 'se.hint': 'With its own cover, for Big Picture and Steam Deck',
  'se.ask': 'Restart Steam?', 'se.add': 'Add', 'se.remove': 'Remove',
  'se.added': 'Hex is now in your Steam library', 'se.removed': 'Hex is no longer in your Steam library',
  'se.err.busy': 'Steam is already restarting', 'se.err.file': 'Steam\'s list of programs cannot be read. Hex did not change it', 'se.err.other': 'Could not change the Steam library',
};
return { ru, en };
})();

// ==== calm
export const calm = (() => {
// Strings of the rows that were joined when the screens were made calmer; i18n.js adds them to its two dictionaries.
const ru = {
  'set.cat.devices': 'Телефон и другие ПК', 'set.cat.devicesHint': 'Пульт, игра с другого ПК, синхронизация', 'addon.h.more': 'Ещё',
  'lib.hiddenMoved': 'Скрытые игры теперь только в библиотеке, во вкладке «Скрытые»',
  'set.w.size': 'Размер', 'set.w.sizeHint': 'Надписи крупнее или весь интерфейс мельче', 'set.w.size.smaller': 'Мельче', 'set.w.size.large': 'Крупный текст', 'set.w.size.largest': 'Самый крупный текст', 'set.w.where.none': 'Нет',
  'set.p.aiGet': 'Скачает {mb} МБ, работает на вашей видеокарте', 'ctl.deadShort': 'Сдвиги стиков',
  'set.cat.stores': 'Лаунчеры и аккаунты', 'set.cat.storesHint': 'Чьи игры показывать, вход в магазины', 'set.cat.system': 'Система', 'set.cat.systemHint': 'Язык, цены, запуск, копии, приватность, обновление',
  'set.cat.screen': 'Экран и текст', 'set.cat.screenHint': 'Во весь экран, крупный текст, озвучивание',
  'set.lib.now': 'Найти игры заново',
  'set.w.start': 'Открывать Hex', 'set.w.start.same': 'Как в прошлый раз', 'set.w.start.big': 'На весь экран', 'set.w.start.mini': 'Свёрнутым',
  'mg.opts': 'Параметры запуска', 'mg.optsOwn': 'Свои',
  'mg.more': 'Ещё…', 'mg.opening': 'Открываю {app}',
  'lf.more': 'Ещё фильтры',
  'sv.all': 'Все копии',
  'set.d.clear': 'Удалить временные файлы', 'set.d.clearHint': 'Загрузится заново. Желаемое и ваши картинки останутся', 'set.d.cStore': 'Магазин', 'set.d.cArt': 'Обложки и фоны',
  'sync.switchOn': 'Без сервера: данные лежат только в вашей папке',
  'bug.write': 'Описать и отправить', 'bug.file': 'Сохранить отчёт в файл, не отправляя',
  'fit.titleMac': 'Пойдёт ли на этом Mac',
  'set.w.same': 'Всё на экране Hex', 'set.w.sameHint': 'Игры, Steam и другие лаунчеры открываются там, где Hex. Второй экран не трогаем',
  'set.w.whereHint': 'Если он выключен, Hex откроется там, где окно', 'set.w.where.here': 'На этом экране',
  'set.w.where.n': 'Экран {n}', 'set.w.where.other': 'Другой экран', 'set.w.where.away': '{name} (не подключён)',
  'set.w.edges': 'Края экрана', 'set.w.edgesHint': 'Если телевизор обрезает края картинки', 'set.w.edges.off': 'Без отступа',
  'ed.text': 'Сдвиньте углы внутрь, если телевизор их обрезает. Все четыре должны быть видны целиком.', 'ed.in': 'Углы внутрь', 'ed.out': 'Углы наружу',
  'acc.removeIt': 'Убрать «{name}» из Hex', 'acc.removeDo': 'Убрать', 'prof.deleteIt': 'Удалить профиль «{name}»', 'fam.endIt': 'Снять ограничения с профиля «{name}»',
  'addon.removeIt': 'Удалить дополнение «{n}»', 'addon.menu.on': 'Включить', 'addon.menu.off': 'Выключить', 'set.n.clearIt': 'Очистить список уведомлений', 'set.mcp.revokeAll': 'Отозвать доступ у всех ассистентов', 'set.mcp.off2': 'Закрыть доступ',
  'fam.add.kid': 'Добавить детский профиль…', 'fam.add.kidHint': 'Родительский контроль: какие игры видны, сколько времени и до какого часа',
  'upd.check': 'Проверить обновления', 'upd.checking': 'Проверяю…', 'upd.to': 'Обновить до {v}', 'upd.is.newest': 'самая новая версия', 'upd.is.offline': 'нет связи',
  'upd.is.failed': 'проверить не получилось', 'upd.afterGame': 'Hex спросит, когда закончится игра', 'upd.none': 'эта сборка не обновляется сама',
  'ed.move': 'Сдвинуть углы', 'search.inSettings': 'Настройки и действия',
};
const en = {
  'set.cat.devices': 'Phone and other PCs', 'set.cat.devicesHint': 'Remote control, playing from another PC, sync', 'addon.h.more': 'More',
  'lib.hiddenMoved': 'Hidden games are now only in the library, in the "Hidden" tab',
  'set.w.size': 'Size', 'set.w.sizeHint': 'Larger text, or the whole interface smaller', 'set.w.size.smaller': 'Smaller', 'set.w.size.large': 'Large text', 'set.w.size.largest': 'Largest text', 'set.w.where.none': 'Off',
  'set.p.aiGet': 'Downloads {mb} MB, runs on your graphics card', 'ctl.deadShort': 'Stick movements',
  'set.cat.stores': 'Launchers and accounts', 'set.cat.storesHint': 'Whose games to show, signing in to stores', 'set.cat.system': 'System', 'set.cat.systemHint': 'Language, prices, startup, backups, privacy, updates',
  'set.cat.screen': 'Screen and text', 'set.cat.screenHint': 'Full screen, larger text, reading aloud',
  'set.lib.now': 'Look for games again',
  'set.w.start': 'Open Hex', 'set.w.start.same': 'As last time', 'set.w.start.big': 'Full screen', 'set.w.start.mini': 'Minimised',
  'mg.opts': 'Launch options', 'mg.optsOwn': 'Your own',
  'mg.more': 'More…', 'mg.opening': 'Opening {app}',
  'lf.more': 'More filters',
  'sv.all': 'All backups',
  'set.d.clear': 'Delete temporary files', 'set.d.clearHint': 'It is fetched again. Your wishlist and your own pictures stay', 'set.d.cStore': 'Store', 'set.d.cArt': 'Covers and backgrounds',
  'sync.switchOn': 'No server: the data is only in your folder',
  'bug.write': 'Describe and send', 'bug.file': 'Save the report to a file, send nothing',
  'fit.titleMac': 'Will it run on this Mac',
  'set.w.same': 'Everything on the screen of Hex', 'set.w.sameHint': 'Games, Steam and other launchers open where Hex is. The other screen stays as it is',
  'set.w.whereHint': 'When it is off, Hex opens where the window is', 'set.w.where.here': 'On this screen',
  'set.w.where.n': 'Screen {n}', 'set.w.where.other': 'Another screen', 'set.w.where.away': '{name} (not connected)',
  'set.w.edges': 'Screen edges', 'set.w.edgesHint': 'If the TV cuts off the border of the picture', 'set.w.edges.off': 'No margin',
  'ed.text': 'Move the corners in if the TV cuts them off. All four should be fully visible.', 'ed.in': 'Corners in', 'ed.out': 'Corners out',
  'acc.removeIt': 'Remove "{name}" from Hex', 'acc.removeDo': 'Remove', 'prof.deleteIt': 'Delete the profile "{name}"', 'fam.endIt': 'Remove the limits of "{name}"',
  'addon.removeIt': 'Remove the add-on "{n}"', 'addon.menu.on': 'Turn on', 'addon.menu.off': 'Turn off', 'set.n.clearIt': 'Clear the list of notifications', 'set.mcp.revokeAll': 'Revoke access for all assistants', 'set.mcp.off2': 'Close the access',
  'fam.add.kid': 'Add a child profile…', 'fam.add.kidHint': 'Parental controls: which games are shown, how long and until what hour',
  'upd.check': 'Check for updates', 'upd.checking': 'Checking…', 'upd.to': 'Update to {v}', 'upd.is.newest': 'the newest version', 'upd.is.offline': 'no connection',
  'upd.is.failed': 'the check did not work', 'upd.afterGame': 'Hex asks when the game has ended', 'upd.none': 'this build does not update itself',
  'ed.move': 'Move the corners', 'search.inSettings': 'Settings and actions',
};
return { ru, en };
})();

// ==== fresh
export const fresh = (() => {
// Strings of the places a stranger could not find or read; i18n.js adds them to its two dictionaries.
const ru = {
  'sw.as': 'Играть как {name}',
  'set.p.wallShots': 'Выбрать из моих скриншотов…', 'set.p.wallShot': 'Мой скриншот',
  'fam.report': 'Сколько сыграно', 'fam.week': 'За 7 дней: {w}', 'fam.weekNone': 'За 7 дней не играли',
  'trb.row': 'Игра не работает',
};
const en = {
  'sw.as': 'Play as {name}',
  'set.p.wallShots': 'Choose from my screenshots…', 'set.p.wallShot': 'My screenshot',
  'fam.report': 'Time played', 'fam.week': 'Last 7 days: {w}', 'fam.weekNone': 'Nothing played in the last 7 days',
  'trb.row': 'The game does not work',
};
return { ru, en };
})();

// ==== system
export const system = (() => {
// Strings of Settings > System and its pages (parts/systempages.js) and of the temporary files on "Disk space"; i18n.js adds them to its two dictionaries.
const ru = {
  'set.cat.system': 'Система', 'set.cat.region': 'Язык, регион и цены', 'set.cat.start': 'Запуск Hex', 'set.cat.backups': 'Резервные копии', 'set.cat.net': 'Приватность',
  'sys.startHint': 'Автозапуск, закрытие окна, уведомления', 'sys.backupsHint': 'Библиотека, картинки, желаемое', 'sys.netHint': 'Что Hex берёт из интернета и что считает',
  'sys.toast.off': 'Выключены', 'sys.toast.some': 'Только важные', 'sys.toast.all': 'И обновления игр', 'sys.toast.someHint': 'Цена из желаемого, бесплатная игра, конец загрузки, новый Hex',
  'sys.gog': 'Игры и цены GOG', 'sys.epic': 'Игры и цены Epic Games', 'sys.epicHint': 'Неофициальный источник', 'sys.half.prices': 'Сейчас только цены, без ряда игр', 'sys.half.games': 'Сейчас только ряд игр, без цен',
  'sys.plati': 'Ключи с plati.ru', 'sys.plati.off': 'Выключены', 'sys.plati.safe': 'Надёжные продавцы', 'sys.plati.all': 'Все продавцы',
  'sys.copies': 'Восстановить из копии',
  'sys.friendsHint': 'Список остаётся на этом ПК. Когда вы зовёте друга, Hex спрашивает у Steam, какие у него игры',
  'sys.art': 'Обложки из интернета', 'sys.artHint': 'Без аккаунта. О скрытых играх не спрашивает никогда',
  'sys.art.title': 'По номеру и названию', 'sys.art.number': 'Только по номеру', 'sys.art.off': 'Не брать',
  'sys.art.titleHint': 'Названия уходят в поиск Steam, Microsoft Store и PlayStation Store', 'sys.art.numberHint': 'Steam узнаёт номер игры, itch.io адрес картинки',
  'sys.hltbHint': 'Названия игр уходят на неофициальный сайт HowLongToBeat',
  'sys.netNote': 'Hex не следит за вами и не показывает рекламу.',
  'sys.reportHint': 'Названия игр и папки, без имён аккаунтов', 'dsk.temp': 'Временные файлы', 'soc.mutedMenu': 'Снова сообщать обо всех, к кому можно присоединиться ({n})',
};
const en = {
  'set.cat.system': 'System', 'set.cat.region': 'Language, region and prices', 'set.cat.start': 'Starting Hex', 'set.cat.backups': 'Backups', 'set.cat.net': 'Privacy',
  'sys.startHint': 'Autostart, closing the window, notifications', 'sys.backupsHint': 'Library, pictures, wishlist', 'sys.netHint': 'What Hex takes from the internet and what it counts',
  'sys.toast.off': 'Off', 'sys.toast.some': 'Only what matters', 'sys.toast.all': 'Game updates too', 'sys.toast.someHint': 'A wishlist price, a free game, a finished download, a new Hex',
  'sys.gog': 'Games and prices of GOG', 'sys.epic': 'Games and prices of Epic Games', 'sys.epicHint': 'An unofficial source', 'sys.half.prices': 'Only prices now, no row of games', 'sys.half.games': 'Only the row of games now, no prices',
  'sys.plati': 'Keys from plati.ru', 'sys.plati.off': 'Off', 'sys.plati.safe': 'Reliable sellers', 'sys.plati.all': 'All sellers',
  'sys.copies': 'Restore from a backup',
  'sys.friendsHint': 'The list stays on this PC. When you invite a friend, Hex asks Steam which games they have',
  'sys.art': 'Covers from the internet', 'sys.artHint': 'Without an account. Hidden games are never asked about',
  'sys.art.title': 'By number and title', 'sys.art.number': 'Only by number', 'sys.art.off': 'None',
  'sys.art.titleHint': 'Titles go to the search of Steam, the Microsoft Store and the PlayStation Store', 'sys.art.numberHint': 'Steam gets the number of the game, itch.io the address of the picture',
  'sys.hltbHint': 'The titles of your games go to HowLongToBeat, an unofficial site',
  'sys.netNote': 'Hex does not track you and shows no ads.',
  'sys.reportHint': 'Game titles and folders, no account names', 'dsk.temp': 'Temporary files', 'soc.mutedMenu': 'Tell me about everybody I can join again ({n})',
};
return { ru, en };
})();

// ==== systems
export const systems = (() => {
// Valve's ratings beside the Steam Deck's and what a game asks of the firmware ("will it run here"), and a Mac that keeps Hex from starting by itself.
const ru = {
  'fit.machine.3': 'Проверена для Steam Machine', 'fit.machine.2': 'На Steam Machine играть можно, но с оговорками', 'fit.machine.1': 'На Steam Machine не поддерживается',
  'fit.steamos.2': 'Работает на SteamOS', 'fit.steamos.1': 'На SteamOS не поддерживается',
  'fit.anti.machine': 'На Steam Machine не поддерживается: античит не пускает с Linux', 'fit.anti.steamos': 'На SteamOS не поддерживается: античит не пускает с Linux',
  'auto.blocked': 'macOS не даёт Hex запускаться самому. Разрешите это в Системных настройках, «Объекты входа».', 'auto.open': 'Открыть',
  'fit.fw.secureBoot': 'Игре нужна безопасная загрузка (Secure Boot), а здесь она, похоже, выключена', 'fit.fw.tpm': 'Игре нужен модуль защиты TPM 2.0, а здесь он, похоже, выключен',
};
const en = {
  'fit.machine.3': 'Verified for Steam Machine', 'fit.machine.2': 'Playable on Steam Machine, with some limits', 'fit.machine.1': 'Not supported on Steam Machine',
  'fit.steamos.2': 'Works on SteamOS', 'fit.steamos.1': 'Not supported on SteamOS',
  'fit.anti.machine': 'Not supported on Steam Machine: its anti-cheat blocks Linux', 'fit.anti.steamos': 'Not supported on SteamOS: its anti-cheat blocks Linux',
  'auto.blocked': 'macOS does not let Hex start by itself. Allow it under Login Items in System Settings.', 'auto.open': 'Open',
  'fit.fw.secureBoot': 'The game needs Secure Boot, and it seems to be off here', 'fit.fw.tpm': 'The game needs the security chip TPM 2.0, and it seems to be off here',
};
return { ru, en };
})();

// ==== goodfor
export const goodfor = (() => {
// "Good for" in the library filter, anti-cheat in "will it run here" and the Proton version of a game; i18n.js adds them to its two dictionaries.
const ru = {
  'lf.good': 'Подходит для', 'lf.good.pad': 'Геймпад', 'lf.good.sofa': 'Один экран на всех', 'lf.good.online': 'Вместе по сети', 'lf.good.lang': 'Мой язык',
  'lf.goodUnknown': 'Игр, о которых это пока неизвестно: {n}. В списке их нет',
  'fit.anti.all': 'Игра для Windows, и её античит не работает на Linux', 'fit.anti.online': 'Игра для Windows. По сети с Linux не поиграть: не пускает античит',
  'fit.anti.deck': 'На Steam Deck не поддерживается: античит не пускает с Linux', 'fit.antiSrc': 'Об античите: список AreWeAntiCheatYet, {d}',
  'pt.row': 'Версия Proton', 'pt.hint': 'Если игра не запускается, попробуйте другую', 'pt.steam': 'Авто', 'pt.inSteam': 'Меняется в Steam: Свойства > Совместимость',
  'pt.note': 'С защитой Denuvo меняйте редко: каждая версия считается новым ПК, а их в день всего несколько', 'pt.ask': 'Перезапустить Steam?', 'pt.do': 'Сменить версию',
  'pt.working': 'Копирую сохранения и меняю версию...', 'pt.saved': 'Версия изменена. Копия сохранений сделана', 'pt.done': 'Версия изменена. Сохранений Hex не нашёл, копии нет',
  'pt.noCopy': 'Сохранения не скопировались. Сменить без копии?', 'pt.anyway': 'Сменить без копии', 'pt.err.gone': 'Этой версии уже нет в Steam', 'pt.err.file': 'Настройки Steam не читаются. Hex их не менял', 'pt.err.other': 'Не удалось сменить версию Proton',
};
const en = {
  'lf.good': 'Good for', 'lf.good.pad': 'Controller', 'lf.good.sofa': 'One screen together', 'lf.good.online': 'Together online', 'lf.good.lang': 'My language',
  'lf.goodUnknown': 'Games this is not known about yet: {n}. They are not listed',
  'fit.anti.all': 'Made for Windows, and its anti-cheat does not work on Linux', 'fit.anti.online': 'Made for Windows. No online play from Linux: its anti-cheat blocks it',
  'fit.anti.deck': 'Not supported on Steam Deck: its anti-cheat blocks Linux', 'fit.antiSrc': 'About anti-cheat: the AreWeAntiCheatYet list, {d}',
  'pt.row': 'Proton version', 'pt.hint': 'Try another one when the game does not start', 'pt.steam': 'Automatic', 'pt.inSteam': 'Changed in Steam: Properties > Compatibility',
  'pt.note': 'With Denuvo, change rarely: each version counts as a new PC, and only a few are allowed a day', 'pt.ask': 'Restart Steam?', 'pt.do': 'Change the version',
  'pt.working': 'Backing up the saves and changing the version...', 'pt.saved': 'Version changed. The saves were backed up first', 'pt.done': 'Version changed. Hex found no saves, so there is no backup',
  'pt.noCopy': 'The saves could not be backed up. Change anyway?', 'pt.anyway': 'Change without a backup', 'pt.err.gone': 'Steam no longer has this version', 'pt.err.file': 'Steam\'s settings cannot be read. Hex did not change them', 'pt.err.other': 'Could not change the Proton version',
};
return { ru, en };
})();

// ==== offline
export const offline = (() => {
// Without a network (offline.js); i18n.js adds them to its two dictionaries.
const ru = {
  'off.works': 'должна работать без сети', 'off.needs': 'Нужен интернет', 'lf.good.offline': 'Без сети', 'wp.none.offline': 'Нет сети, и подходящих установленных игр не нашлось',
  'fr.line.offlineAt': 'Нет сети. Обновлено: {when}',
};
const en = {
  'off.works': 'should work without network', 'off.needs': 'Needs the internet', 'lf.good.offline': 'Without network', 'wp.none.offline': 'No network, and no installed game fits',
  'fr.line.offlineAt': 'No network. Updated: {when}',
};
return { ru, en };
})();

// ==== outside
export const outside = (() => {
// Strings of games started elsewhere (src/outside.rs), of how games run (src/frames.rs, js/parts/framesline.js) and of correcting a session (js/parts/sessionfix.js); i18n.js adds them to its two dictionaries.
const ru = {
  'ran.row': 'Смотреть, плавно ли идут игры', 'ran.rowHint': 'После игры скажет об этом одной строкой на её странице. Саму игру не трогает',
  'ran.rowSoon': 'Заработает после следующего входа в Windows',
  'ran.noRight': 'Windows пока не разрешает это вашей учётной записи',
  'ran.allowAsk': 'Разрешить Hex измерять, плавно ли идут игры?',
  'ran.allowNote': 'Для этого Hex и другие ваши программы получат разрешение Windows; чтобы оно заработало, может понадобиться выйти из Windows и войти снова.',
  'ran.allow': 'Разрешить', 'ran.declined': 'Администратор не дал согласия. Всё осталось как было',
  'ran.cannot': 'На этом ПК Windows не даёт менять это разрешение. Всё осталось как было',
  'ran.off': 'Выключить', 'ran.takeBack': 'Выключить и забрать разрешение',
  'ran.takeBackNote': 'Чтобы измерять плавность игр, Hex получил разрешение Windows. Если его забрать, Windows спросит ещё раз.',
  'ran.w.smooth': 'В прошлый раз шла плавно', 'ran.w.slow': 'В прошлый раз шла ровно, но медленно', 'ran.w.sometimes': 'В прошлый раз иногда дёргалась', 'ran.w.often': 'В прошлый раз заметно дёргалась',
  'ran.w.unknown': 'Плавно ли шла, неизвестно',
  'ran.none': 'Без рывков', 'ran.lost': 'Рывки заняли {p}% времени', 'ran.lostLess': 'Рывки заняли меньше {p}% времени', 'ran.less': 'Меньше {p}%', 'ran.p': '{p}%',
  'ran.y.short': 'Слишком мало игры', 'ran.y.away': 'Игра почти всё время была не на экране', 'ran.y.noFrames': 'Windows не показала кадры этой игры', 'ran.y.onDemand': 'Рисует, только когда что-то меняется', 'ran.y.generated': 'Часть кадров дорисована',
  'ran.y.lost': 'Часть данных потерялась', 'ran.y.noRight': 'Windows не разрешает это измерять', 'ran.y.guarded': 'В игре есть защита от читов', 'ran.y.failed': 'Не получилось посмотреть',
  'ran.why.short': 'Нужно хотя бы пять минут самой игры. Загрузки, паузы и первые полминуты не считаются.',
  'ran.why.away': 'Hex считает только время, когда игра на экране, а не другое окно.',
  'ran.why.noFrames': 'Так бывает с некоторыми играми. С ними всё в порядке, просто Hex не может сказать, как они шли.',
  'ran.why.generated': 'Видеокарта вставляла свои кадры между кадрами игры. Плавность самой игры по ним не видна.',
  'ran.why.onDemand': 'Такая игра рисует новый кадр, только когда на экране что-то меняется. Неподвижная картинка в ней не рывок.',
  'ran.why.lost': 'Компьютер был слишком занят, и часть кадров до Hex не дошла. Гадать он не станет.',
  'ran.why.noRight': 'Windows разрешает измерять плавность игр не каждой учётной записи, и вашей пока не разрешила. Это можно изменить в настройках, на странице «{page}».',
  'ran.why.guarded': 'Рядом с защитой от читов Hex ничего не измеряет, чтобы не рисковать вашей учётной записью.',
  'ran.why.failed': 'Измерение прервалось. В следующий раз Hex попробует снова.',
  'ran.title': 'Как шла в прошлый раз', 'ran.avg': 'В среднем', 'ran.low': 'В самые медленные моменты', 'ran.fps': '{n} кадр/с', 'ran.stutters': 'Рывки за {d}', 'ran.stutter': 'рывок|рывка|рывков', 'ran.time': 'Время на рывки',
  'ran.howText': 'Рывок: кадр, который заметно дольше соседних. Самые медленные моменты: худший кадр из ста. Загрузки и паузы не считаются. Кадры, которые игра дорисовывает сама (DLSS, FSR), могут входить в число.',
  'set.d.outside': 'Считать время и для игр, запущенных без Hex',
  'set.d.outsideHint': 'Считает и их время, пока Hex запущен. Другие программы не запоминает',
  'sf.short': 'Сократить', 'sf.shortTo': 'Сколько вы играли на самом деле?', 'sf.out': 'Убрать сеанс', 'sf.whole': 'Вернуть настоящую длину: {d}', 'sf.was': 'На самом деле {d}',
  'sf.open': 'Страница игры', 'sf.shortened': '«{t}»: теперь {d}', 'sf.gone': '«{t}»: сеанс убран', 'sf.back': '«{t}»: сеанс снова {d}', 'sf.fail': 'Не удалось исправить сеанс',
  'sf.removed': 'Убранные сеансы', 'sf.removedAsk': 'Какой сеанс вернуть?', 'sf.pin': 'Исправить время может только взрослый', 'sf.more': 'Исправить сеанс',
  'sf.none': 'Сеансов нет, все убраны',
  'note.time.over': 'Время на сегодня вышло. Сохранитесь и закройте игру',
  'fam.late': '{d} игру запустили не из Hex, когда время уже вышло. Всего так сыграно {n} мин. Hex это считает, но не может помешать: игры он не закрывает.',
};
const en = {
  'ran.row': 'Watch how smoothly games run', 'ran.rowHint': 'After playing, one line on the game\'s page says so. The game itself is not touched',
  'ran.rowSoon': 'Works after the next sign-in to Windows',
  'ran.noRight': 'Windows does not allow this for your account yet',
  'ran.allowAsk': 'Let Hex measure how smoothly games run?',
  'ran.allowNote': 'For that, Hex and your other programs get a permission from Windows; you may have to sign out of Windows and in again before it works.',
  'ran.allow': 'Allow', 'ran.declined': 'An administrator did not agree. Everything is as it was',
  'ran.cannot': 'Windows does not let this permission be changed on this PC. Everything is as it was',
  'ran.off': 'Switch off', 'ran.takeBack': 'Switch off and give the permission back',
  'ran.takeBackNote': 'Hex has a permission from Windows to measure how smoothly games run. If you give it back, Windows asks once more.',
  'ran.w.smooth': 'Ran smoothly last time', 'ran.w.slow': 'Ran evenly but slowly last time', 'ran.w.sometimes': 'Stuttered now and then last time', 'ran.w.often': 'Stuttered noticeably last time',
  'ran.w.unknown': 'Not known how smoothly it ran',
  'ran.none': 'No stutters', 'ran.lost': 'Stutters took {p}% of the time', 'ran.lostLess': 'Stutters took less than {p}% of the time', 'ran.less': 'Less than {p}%', 'ran.p': '{p}%',
  'ran.y.short': 'Too little play', 'ran.y.away': 'The game was hardly on the screen', 'ran.y.noFrames': 'Windows did not show the frames of this game', 'ran.y.onDemand': 'It draws only when something changes', 'ran.y.generated': 'Some frames were drawn in between',
  'ran.y.lost': 'Some of the data was lost', 'ran.y.noRight': 'Windows does not allow measuring this', 'ran.y.guarded': 'The game has a protection against cheating', 'ran.y.failed': 'Could not look',
  'ran.why.short': 'It takes at least five minutes of play. Loading, pauses and the first half minute do not count.',
  'ran.why.away': 'Hex counts only the time when the game is on the screen and not another window.',
  'ran.why.noFrames': 'That happens with some games. Nothing is wrong with them, Hex just cannot tell how they ran.',
  'ran.why.generated': 'The graphics card put its own frames between those of the game. They do not tell how smoothly the game itself ran.',
  'ran.why.onDemand': 'Such a game draws a new frame only when something on the screen changes. A still picture is no stutter there.',
  'ran.why.lost': 'The computer was too busy and some frames never reached Hex. It does not guess.',
  'ran.why.noRight': 'Windows does not let every account measure how smoothly games run, and yours may not do it yet. You can allow it in Settings, on the page "{page}".',
  'ran.why.guarded': 'Beside a protection against cheating Hex measures nothing, so that your account is not at risk.',
  'ran.why.failed': 'The measuring broke off. Hex tries again next time.',
  'ran.title': 'How it ran last time', 'ran.avg': 'On average', 'ran.low': 'In the slowest moments', 'ran.fps': '{n} FPS', 'ran.stutters': 'Stutters in {d}', 'ran.stutter': 'stutter|stutters', 'ran.time': 'Time spent in stutters',
  'ran.howText': 'Stutter: a frame that takes much longer than the ones around it. Slowest moments: the worst frame in a hundred. Loading and pauses do not count. Frames the game draws in between by itself (DLSS, FSR) may be part of the number.',
  'set.d.outside': 'Count time for games started without Hex',
  'set.d.outsideHint': 'Counts their time too while Hex is running. Remembers no other programs',
  'sf.short': 'Shorten', 'sf.shortTo': 'How long did you really play?', 'sf.out': 'Remove session', 'sf.whole': 'Back to its real length: {d}', 'sf.was': 'It was {d}',
  'sf.open': 'Game page', 'sf.shortened': '"{t}": {d} now', 'sf.gone': '"{t}": session removed', 'sf.back': '"{t}": the session is {d} again', 'sf.fail': 'Could not correct the session',
  'sf.removed': 'Removed sessions', 'sf.removedAsk': 'Which session to bring back?', 'sf.pin': 'Only a grown-up can correct the time', 'sf.more': 'Correct session',
  'sf.none': 'No sessions, all of them were removed',
  'note.time.over': 'Time is up for today. Save and close the game',
  'fam.late': 'On {d} a game was started outside Hex after the time was up. {n} min were played like that. Hex counts it but cannot prevent it: it never closes a game.',
};
return { ru, en };
})();

// ==== overlay
export const overlay = (() => {
// Strings of "Turn off the overlays of other programs" (src/overlay/others.rs, js/parts/ingamerow.js); i18n.js adds them to its two dictionaries.
const ru = {
  'ing.tip': 'Hex поверх игры: удерживайте {call} или нажмите Ctrl+Shift+H',
  'ing.bar': 'Выключить Xbox Game Bar',
  'ing.steam': 'Выключить оверлей Steam',
  'ov.steamHint': 'Он не мешает: Hex открывает его кнопкой, когда нужны покупки или приглашения',
  'ov.steamPlain': 'Друзья, чат и руководства есть в оверлее Hex',
  'ing.byhand': 'Эти оверлеи выключите сами',
  'ov.lose': 'Друзья, чат, трофеи и руководства есть в оверлее Hex. Без оверлея Steam не откроются покупки и приглашения из самой игры, не сработает скриншот Steam. Геймпад, который работает через Steam Input, может перестать работать.',
  'ing.rest': 'Закрывать Steam на время игр из других лаунчеров',
  'ing.restHint': 'Освобождает память. После игры Steam откроется снова. Если он что-то скачивает, останется открытым',
  'ov.loseBar': 'Xbox Game Bar перестанет записывать игры и открываться кнопкой геймпада.',
  'ov.restart': 'Steam закроется и откроется снова.',
  'ov.ask': 'Выключить оверлей Steam?',
  'ov.askBack': 'Вернуть оверлей Steam?',
  'ov.go': 'Выключить',
  'ov.goBack': 'Вернуть',
  'ov.done': 'Готово. Подействует при следующем запуске игры',
  'ov.steps': '{list}\n\nHex не может сделать это за вас. Откройте настройки каждой программы и выключите внутриигровой оверлей.',
  'ov.err.other': 'Не получилось. Оверлеи остались как были',
};
const en = {
  'ing.tip': 'Hex over the game: hold {call}, or press Ctrl+Shift+H',
  'ing.bar': 'Turn off Xbox Game Bar',
  'ing.steam': 'Turn off Steam’s overlay',
  'ov.steamHint': 'It stays out of the way: Hex opens it with a button when you need purchases or invitations',
  'ov.steamPlain': 'Friends, chat and guides are in the overlay of Hex',
  'ing.byhand': 'Turn these overlays off yourself',
  'ov.lose': 'Friends, chat, trophies and guides are in the overlay of Hex. Without Steam’s overlay, purchases and invitations from inside the game and Steam’s screenshots will not work. A controller that works through Steam Input may stop working.',
  'ing.rest': 'Close Steam during games from other launchers',
  'ing.restHint': 'Frees memory. Steam opens again after the game. It stays open while it downloads something',
  'ov.loseBar': 'Xbox Game Bar will no longer record games or open with the controller button.',
  'ov.restart': 'Steam closes and opens again.',
  'ov.ask': 'Turn Steam’s overlay off?',
  'ov.askBack': 'Bring Steam’s overlay back?',
  'ov.go': 'Turn off',
  'ov.goBack': 'Bring back',
  'ov.done': 'Done. It counts from the next start of a game',
  'ov.steps': '{list}\n\nHex cannot do this for you. Open the settings of each program and turn the in-game overlay off.',
  'ov.err.other': 'That did not work. The overlays are as they were',
};
return { ru, en };
})();

// ==== ingame
export const ingame = (() => {
// Strings of Hex's own overlay over a running game (src/overlay/ingame.rs, js/parts/ingamerow.js); i18n.js adds them to its two dictionaries.
// What stands over the game itself is in src/texts.rs.
const ru = {
  'set.cat.ingame': 'Hex поверх игры',
  'ing.on': 'Открывать Hex поверх игр', 'ing.onHint': 'Открывается только по кнопке. Не работает там, где есть или может быть защита от читов, и в эксклюзивном полноэкранном режиме: выберите в игре окно без рамки',
  'ing.pageHint': 'Друзья, руководства, браузер, разговор в Discord, трофеи и громкость',
  'ing.call': 'Чем открывать', 'ing.callHint': 'Держать полсекунды. Или Ctrl+Shift+H на клавиатуре', 'ing.callMiddle': 'Ту же кнопку могут ждать Steam и Game Bar. Или Ctrl+Shift+H на клавиатуре',
  'ing.call.both': '{a} и {b} вместе', 'ing.call.middle': 'Кнопка в середине геймпада',
  'ing.counter': 'Показывать кадры в секунду', 'ing.counterHint': 'Одна строка в углу экрана, обновляется раз в секунду. Может стоить игре нескольких кадров',
  'ing.corner': 'Угол для счётчика кадров', 'ing.corner.topLeft': 'Сверху слева', 'ing.corner.topRight': 'Сверху справа', 'ing.corner.bottomLeft': 'Снизу слева', 'ing.corner.bottomRight': 'Снизу справа',
  'ing.dc': 'Разговор в Discord', 'ing.dc.hint': 'Кто в разговоре, кто говорит, микрофон и выход прямо поверх игры', 'ing.dc.waitHint': 'Нажмите ещё раз, чтобы отменить',
  'ing.dc.yes': 'Подключён', 'ing.dc.no': 'Не подключён', 'ing.dc.stale': 'Подключите ещё раз', 'ing.dc.wait': 'Ответьте в Discord',
  'ing.dc.how': 'Подключить Discord', 'ing.dc.steps': 'Discord показывает разговор только вашему собственному приложению. Это бесплатно и делается один раз.\n\n1. Откройте страницу Discord и создайте приложение с любым именем.\n2. В разделе OAuth2 включите Public Client и добавьте адрес http://127.0.0.1 в Redirects. Сохраните.\n3. На первой странице приложения скопируйте Application ID и введите его здесь.\n\nПотом Discord спросит разрешение в своём окне. Hex видит разговор и микрофон, но не сообщения и не серверы. Ключ хранится только на этом компьютере.',
  'ing.dc.notYet': 'Discord пока показывает разговор не всем. Он всё равно рядом: в игре откройте оверлей и нажмите «Discord», окно встанет рядом с игрой', 'ing.dc.own': 'Своё приложение',
  'ing.dc.number': 'Ввести номер', 'ing.dc.page': 'Открыть страницу Discord', 'ing.dc.numberAsk': 'Application ID', 'ing.dc.numberHint': 'Номер из 17–20 цифр. Он не секретный',
  'ing.dc.done': 'Discord подключён', 'ing.dc.off': 'Отключить', 'ing.dc.offAsk': 'Отключить Discord?', 'ing.dc.offHint': 'Карточка разговора пропадёт. Окно Discord рядом с игрой останется',
  'ing.dc.e.number': 'Это не номер приложения: в нём 17–20 цифр', 'ing.dc.e.closed': 'Discord не запущен. Откройте его и попробуйте ещё раз', 'ing.dc.e.declined': 'Discord не получил разрешения', 'ing.dc.e.application': 'Discord не принял приложение. Проверьте номер, Public Client и адрес http://127.0.0.1', 'ing.dc.e.network': 'Discord не отвечает. Проверьте интернет', 'ing.dc.e.other': 'Не получилось подключить Discord',
  'ing.game': 'Hex поверх этой игры', 'ing.yes': 'Да', 'ing.no': 'Нет',
  'ing.guarded': 'Недоступно: есть или может быть защита от читов', 'ing.guardedWhy': 'Как такая защита отнесётся к окну поверх игры, неизвестно, поэтому Hex здесь не открывается',
};
const en = {
  'set.cat.ingame': 'Hex over games',
  'ing.on': 'Open Hex over games', 'ing.onHint': 'It opens only at your press. It stays closed where there is or may be anti-cheat, and over exclusive full screen: choose a borderless window in the game',
  'ing.pageHint': 'Friends, guides, browser, Discord call, trophies and volume',
  'ing.call': 'How to open it', 'ing.callHint': 'Hold for half a second. Or Ctrl+Shift+H on the keyboard', 'ing.callMiddle': 'Steam and Game Bar may want the same button. Or Ctrl+Shift+H on the keyboard',
  'ing.call.both': '{a} and {b} together', 'ing.call.middle': 'The button in the middle of the controller',
  'ing.counter': 'Show frames per second', 'ing.counterHint': 'One line in a corner, renewed once a second. It may cost the game a few frames',
  'ing.corner': 'Corner for the frame counter', 'ing.corner.topLeft': 'Top left', 'ing.corner.topRight': 'Top right', 'ing.corner.bottomLeft': 'Bottom left', 'ing.corner.bottomRight': 'Bottom right',
  'ing.dc': 'Discord call', 'ing.dc.hint': 'Who is in the call, who speaks, the microphone and the way out, right over the game', 'ing.dc.waitHint': 'Press again to cancel',
  'ing.dc.yes': 'Connected', 'ing.dc.no': 'Not connected', 'ing.dc.stale': 'Connect again', 'ing.dc.wait': 'Answer in Discord',
  'ing.dc.how': 'Connect Discord', 'ing.dc.steps': 'Discord shows the call only to an application of your own. It is free and done once.\n\n1. Open the page of Discord and make an application with any name.\n2. Under OAuth2 switch on Public Client and add the address http://127.0.0.1 to Redirects. Save.\n3. Copy the Application ID from the first page of the application and enter it here.\n\nThen Discord asks for your permission in its own window. Hex sees the call and the microphone, but neither messages nor servers. The key stays on this computer.',
  'ing.dc.notYet': 'Discord does not show the call to everybody yet. It is still close: open the overlay in a game and press “Discord”, its window comes beside the game', 'ing.dc.own': 'Own application',
  'ing.dc.number': 'Enter the number', 'ing.dc.page': 'Open the page of Discord', 'ing.dc.numberAsk': 'Application ID', 'ing.dc.numberHint': 'A number of 17 to 20 digits. It is no secret',
  'ing.dc.done': 'Discord is connected', 'ing.dc.off': 'Disconnect', 'ing.dc.offAsk': 'Disconnect Discord?', 'ing.dc.offHint': 'The card of the call goes. The window of Discord beside the game stays',
  'ing.dc.e.number': 'This is no application number: it has 17 to 20 digits', 'ing.dc.e.closed': 'Discord is not running. Open it and try again', 'ing.dc.e.declined': 'Discord got no permission', 'ing.dc.e.application': 'Discord did not accept the application. Check the number, Public Client and the address http://127.0.0.1', 'ing.dc.e.network': 'Discord does not answer. Check the internet', 'ing.dc.e.other': 'Discord could not be connected',
  'ing.game': 'Hex over this game', 'ing.yes': 'Yes', 'ing.no': 'No',
  'ing.guarded': 'Not available: there is or may be anti-cheat', 'ing.guardedWhy': 'Nobody can say how anti-cheat takes a window over the game, so Hex does not open here',
};
return { ru, en };
})();

// ==== dltruth: what a download waits for and why it failed
export const dltruth = (() => {
const ru = {
  'dl.wait.noConnection': 'Нет связи. {app} продолжит сам', 'dl.wait.named': 'Начнётся, когда вы закроете «{t}»',
  'dl.all': 'Обновить все ({n})', 'dl.askAll': 'Обновить все ({n})?', 'dl.t.all': 'Обновлений в очереди: {n}', 'dl.t.allFailed': 'Не удалось начать: {n}',
  'dl.u.at.today': '{app} обновит сегодня в {t}', 'dl.u.at.tomorrow': '{app} обновит завтра в {t}', 'dl.u.at.day': '{app} обновит {d} в {t}',
  'dl.issue.diskError': '{app} не может записать или прочитать файлы на диске', 'dl.issue.noAccess': 'Нет доступа к папке игры',
  'dl.issue.fileLocked': 'Файл игры занят другой программой', 'dl.issue.notAvailable': '{app} сейчас не даёт скачать эту игру',
};
const en = {
  'dl.wait.noConnection': 'No connection. {app} will continue by itself', 'dl.wait.named': 'Starts when you close {t}',
  'dl.all': 'Update all ({n})', 'dl.askAll': 'Update all ({n})?', 'dl.t.all': 'Updates queued: {n}', 'dl.t.allFailed': 'Could not be started: {n}',
  'dl.u.at.today': '{app} updates it today at {t}', 'dl.u.at.tomorrow': '{app} updates it tomorrow at {t}', 'dl.u.at.day': '{app} updates it on {d} at {t}',
  'dl.issue.diskError': '{app} cannot read or write files on the drive', 'dl.issue.noAccess': 'No access to the game folder',
  'dl.issue.fileLocked': 'Another program is using a file of the game', 'dl.issue.notAvailable': '{app} does not offer this game right now',
};
return { ru, en };
})();

// ==== dlwake
export const dlwake = (() => {
// Strings of "install the launcher", "sleep when the downloads are done", the sleep timer, "download finished", the way back to a running game, an update before the game
// and the shortcut on the desktop; i18n.js adds them to its two dictionaries.
const ru = {
  // Settings > Launchers and accounts (parts/storepages.js)
  'st.show': 'Показывать игры из {app}', 'st.off': 'Скрыты в Hex. Игры и лаунчер остаются на месте', 'st.hide': 'Скрыть игры в Hex', 'st.unhide': 'Показывать игры', 'st.emus': 'Показывать игры эмуляторов', 'st.prism': 'Показывать сборки Prism Launcher',
  'st.launchers': 'Лаунчеры', 'st.friends': 'Друзья из {app}', 'st.friendsHint': 'В списке друзей Hex',
  'st.closed': 'Ключ или ссылка на профиль', 'st.closedHint': 'Если профиль закрыт и друзья или трофеи не видны', 'st.closedNone': 'Не задано', 'st.closedOn': 'Задано',
  'st.add': 'Добавить лаунчер…', 'st.addHint': 'Установить или войти в магазин', 'st.which': 'Какой лаунчер добавить?', 'st.wait': 'Жду вход…',
  'st.forGames': 'Чтобы видеть купленные игры', 'st.forFriends': 'Чтобы видеть купленные игры и друзей',
  'dl.after': 'Когда всё скачается', 'dl.after.nothing': 'Ничего не делать', 'dl.after.sleep': 'Уснуть', 'dl.after.shutdown': 'Выключить компьютер', 'dl.after.none': 'Сейчас ничего не скачивается', 'dl.after.set.sleep': 'Компьютер уснёт, когда всё скачается', 'dl.after.set.shutdown': 'Компьютер выключится, когда всё скачается',
  'couch.later.sleep': 'Уснуть после загрузок', 'couch.later.shutdown': 'Выключить после загрузок', 'couch.later.off.sleep': 'Не засыпать после загрузок', 'couch.later.off.shutdown': 'Не выключать после загрузок', 'couch.later.on': 'после загрузок',
  'couch.timer': 'Уснуть через', 'couch.timer.at': 'в {t}', 'couch.timer.off': 'Выключить таймер сна', 'night.timer': 'Таймер сна', 'night.no': 'Не сейчас', 'night.game': 'Идёт игра. Всё равно уснуть?', 'night.gameOff': 'Идёт игра. Всё равно выключить компьютер?',
  'note.stayed.sleep': 'Компьютер не уснул: {why}', 'note.stayed.shutdown': 'Компьютер не выключился: {why}', 'note.why.game': 'была запущена игра', 'note.why.step': 'загрузка так и не закончила установку', 'note.why.writing': 'Hex Launcher ещё записывал файлы', 'note.why.refused': 'система не разрешила',
  'play.back': 'Вернуться в игру', 'play.backFail': 'Не удалось перейти в игру. Выберите её окно сами', 'play.stillCloses': '«{t}» ещё закрывается. Попробуйте через несколько секунд',
  'upn.first': 'Сначала обновление', 'upn.now': 'Обновляется', 'upn.part': 'Обновление {p}%', 'upn.left': 'Ещё {t}', 'upn.label': 'Обновление', 'upn.before': 'Перед игрой',
  'left.today': 'Сегодня осталось {t}',
  'night.title': 'Больше ничего не загружается', 'night.sleep': 'Компьютер уснёт через {n} с', 'night.shutdown': 'Компьютер выключится через {n} с', 'night.any': 'Любая кнопка отменит это',
  'night.off.sleep': 'Компьютер не уснёт', 'night.off.shutdown': 'Компьютер не выключится',
  'note.done': 'Загружено, можно играть: {title}', 'note.doneMore': 'Загружено, можно играть: {title} и ещё {n}', 'note.doneOne': 'Загружено, можно играть', 'note.doneMany': 'Загружено несколько игр, можно играть',
  'set.n.updates': 'Сообщать об обновлениях игр',
  'cut.row': 'Ярлык на рабочем столе', 'cut.hint': 'Запускает игру через Hex Launcher', 'cut.made': 'На рабочем столе появился ярлык «{name}»', 'cut.fail': 'Не удалось создать ярлык', 'cut.gone': 'Этой игры больше нет в библиотеке',
  // "install the launcher of this store" (getlauncher.js)
  'gl.need': 'Для этой игры нужен {app}. Установить?', 'gl.ask': 'Установить {app}?', 'gl.needPage': 'Нужен {app}. Открыть его сайт?',
  'gl.playWait': 'Ждём лаунчер…', 'gl.playPart': 'Лаунчер: {p}%', 'gl.playGo': 'Продолжить', 'gl.comes': 'Игры появляются вместе с лаунчером, вход не нужен',
  'gl.about': 'Hex скачает установщик с сайта разработчика, примерно {s}, и откроет его', 'gl.small': 'Hex скачает установщик с сайта разработчика и откроет его. Остальное он загрузит сам',
  'gl.pageOnly': 'Hex не может проверить установщик этого лаунчера, поэтому откроет официальную страницу. Скачайте его там',
  'gl.pageSystem': 'Hex откроет официальную страницу, установить можно оттуда',
  'gl.via': 'На этой системе игры {store} запускаются через него. Hex откроет официальную страницу',
  'gl.install': 'Установить {app}', 'gl.go': 'Установить', 'gl.page': 'Официальная страница', 'gl.openPage': 'Открыть сайт', 'gl.site': 'Открыть сайт {app}', 'gl.missing': 'Лаунчер не установлен',
  'gl.none': 'Для этой системы лаунчера {app} нет', 'gl.start': 'Скачиваю {app}. Ход виден в загрузках', 'gl.busy': 'Сначала закончите с {app}',
  'gl.s.downloading': 'Скачиваю установщик', 'gl.s.checking': 'Проверяю подпись', 'gl.s.ready': 'Установщик скачан и ждёт вас', 'gl.s.open': 'Установщик открыт, продолжите в его окне', 'gl.s.openMac': 'Перетащите программу в «Программы»', 'gl.s.done': 'Установлено',
  'gl.open': 'Открыть установщик', 'gl.again': 'Открыть ещё раз', 'gl.stop': 'Отменить установку', 'gl.wait': 'Больше не ждать',
  'gl.i.network': 'Не удалось скачать установщик. Проверьте интернет', 'gl.i.address': 'По прежнему адресу установщика больше нет. Скачайте его на официальной странице',
  'gl.i.signature': 'Файл не от разработчика. Hex удалил его, ничего не запускалось', 'gl.i.space': 'На диске не хватает места для установщика',
  'gl.i.denied': 'Система не получила разрешения на установку', 'gl.i.notFinished': 'Установщик закрыт, а лаунчер не появился', 'gl.i.other': 'Не удалось открыть установщик',
  'gl.done': '{app} готов', 'gl.signIn': 'Если он попросит войти, сначала войдите в нём', 'gl.playNow': 'Играть в {t}', 'gl.installNow': 'Установить {t}', 'gl.later': 'Позже',
};
const en = {
  'st.show': 'Show games from {app}', 'st.off': 'Hidden in Hex. The games and the launcher stay where they are', 'st.hide': 'Hide its games in Hex', 'st.unhide': 'Show its games', 'st.emus': 'Show games of emulators', 'st.prism': 'Show instances of Prism Launcher',
  'st.launchers': 'Launchers', 'st.friends': 'Friends from {app}', 'st.friendsHint': 'In the friends list of Hex',
  'st.closed': 'Key or profile link', 'st.closedHint': 'When your profile is private and friends or trophies do not show', 'st.closedNone': 'Not set', 'st.closedOn': 'Set',
  'st.add': 'Add a launcher…', 'st.addHint': 'Install one or sign in to a store', 'st.which': 'Which launcher to add?', 'st.wait': 'Signing in…',
  'st.forGames': 'To see the games you own', 'st.forFriends': 'To see the games you own and your friends',
  'dl.after': 'When everything is downloaded', 'dl.after.nothing': 'Do nothing', 'dl.after.sleep': 'Sleep', 'dl.after.shutdown': 'Shut down the computer', 'dl.after.none': 'Nothing is downloading now', 'dl.after.set.sleep': 'The computer sleeps when everything is downloaded', 'dl.after.set.shutdown': 'The computer shuts down when everything is downloaded',
  'couch.later.sleep': 'Sleep when downloads are done', 'couch.later.shutdown': 'Shut down when downloads are done', 'couch.later.off.sleep': 'Do not sleep afterwards', 'couch.later.off.shutdown': 'Do not shut down afterwards', 'couch.later.on': 'after downloads',
  'couch.timer': 'Sleep in', 'couch.timer.at': 'at {t}', 'couch.timer.off': 'Turn off the sleep timer', 'night.timer': 'Sleep timer', 'night.no': 'Not now', 'night.game': 'A game is running. Sleep anyway?', 'night.gameOff': 'A game is running. Shut down anyway?',
  'note.stayed.sleep': 'The PC stayed awake because {why}', 'note.stayed.shutdown': 'The PC stayed on because {why}', 'note.why.game': 'a game was running', 'note.why.step': 'a download never finished installing', 'note.why.writing': 'Hex Launcher was still writing files', 'note.why.refused': 'the system did not allow it',
  'play.back': 'Back to game', 'play.backFail': 'Could not switch to the game. Choose its window yourself', 'play.stillCloses': '"{t}" is still closing. Try again in a few seconds',
  'upn.first': 'Update first', 'upn.now': 'Updating', 'upn.part': 'Updating {p}%', 'upn.left': '{t} left', 'upn.label': 'Update', 'upn.before': 'Before you play',
  'left.today': '{t} left today',
  'night.title': 'Nothing is downloading any more', 'night.sleep': 'The computer sleeps in {n} s', 'night.shutdown': 'The computer shuts down in {n} s', 'night.any': 'Any button stops it',
  'night.off.sleep': 'The computer stays awake', 'night.off.shutdown': 'The computer stays on',
  'note.done': 'Ready to play: {title}', 'note.doneMore': 'Ready to play: {title} and {n} more', 'note.doneOne': 'A download is finished, ready to play', 'note.doneMany': 'Several games are ready to play',
  'set.n.updates': 'Tell me about game updates',
  'cut.row': 'Shortcut on the desktop', 'cut.hint': 'Starts the game through Hex Launcher', 'cut.made': 'The shortcut "{name}" is on the desktop', 'cut.fail': 'Could not make the shortcut', 'cut.gone': 'This game is no longer in the library',
  // "install the launcher of this store" (getlauncher.js)
  'gl.need': '{app} is needed for this game. Install it?', 'gl.ask': 'Install {app}?', 'gl.needPage': '{app} is needed. Open its site?',
  'gl.playWait': 'Launcher on its way', 'gl.playPart': 'Launcher: {p}%', 'gl.playGo': 'Continue', 'gl.comes': 'Games come with the launcher, no sign-in needed',
  'gl.about': 'Hex downloads the setup from its maker, about {s}, and opens it', 'gl.small': 'Hex downloads the setup from its maker and opens it. The setup loads the rest itself',
  'gl.pageOnly': 'Hex cannot check the setup of this launcher, so it opens the official page. Download it there',
  'gl.pageSystem': 'Hex opens the official page, you can install it from there',
  'gl.via': 'On this system {store} games start through it. Hex opens the official page',
  'gl.install': 'Install {app}', 'gl.go': 'Install', 'gl.page': 'Official page', 'gl.openPage': 'Open the site', 'gl.site': 'Open the {app} site', 'gl.missing': 'Launcher not installed',
  'gl.none': 'There is no {app} launcher for this system', 'gl.start': 'Downloading {app}. You can follow it in Downloads', 'gl.busy': 'Finish with {app} first',
  'gl.s.downloading': 'Downloading the setup', 'gl.s.checking': 'Checking the signature', 'gl.s.ready': 'The setup is ready for you', 'gl.s.open': 'The setup is open, continue in its window', 'gl.s.openMac': 'Drag the app to Applications', 'gl.s.done': 'Installed',
  'gl.open': 'Open the setup', 'gl.again': 'Open it again', 'gl.stop': 'Cancel the installation', 'gl.wait': 'Stop waiting',
  'gl.i.network': 'Could not download the setup. Check the internet connection', 'gl.i.address': 'The setup is no longer at its address. Download it from the official page',
  'gl.i.signature': 'The file is not from the maker. Hex deleted it, nothing was started', 'gl.i.space': 'There is not enough space on the drive for the setup',
  'gl.i.denied': 'The system was not allowed to install it', 'gl.i.notFinished': 'The setup was closed, but the launcher is not there', 'gl.i.other': 'Could not open the setup',
  'gl.done': '{app} is ready', 'gl.signIn': 'If it asks you to sign in, do that first', 'gl.playNow': 'Play {t}', 'gl.installNow': 'Install {t}', 'gl.later': 'Later',
};
return { ru, en };
})();

// ==== why an Xbox game did not start
export const xboxhelp = (() => {
const ru = {
  'launch.why.services': 'Возможно, не хватает компонента Windows «Службы игр»', 'launch.getServices': 'Получить «Службы игр»',
};
const en = {
  'launch.why.services': 'A part of Windows may be missing: Gaming Services', 'launch.getServices': 'Get Gaming Services',
};
return { ru, en };
})();

// ==== leftovers
export const leftovers = (() => {
// Strings of small additions to pages that were there: "Your year in games" against the year before, a word about a new password, the speed of the pad as a mouse; i18n.js adds them to its two dictionaries.
const ru = {
  'yr.vsMore': 'На {n} больше, чем в {y} году', 'yr.vsLess': 'На {n} меньше, чем в {y} году', 'yr.vsFewer': 'На {n} меньше, чем в {y} году', 'yr.vsSame': 'Столько же, сколько в {y} году',
  'pw.short': 'Слишком короткий', 'pw.known': 'Легко угадать', 'pw.weak': 'Слабый', 'pw.good': 'Хороший', 'pw.strong': 'Надёжный',
  'ctl.m.off': 'Выключен', 'ctl.m.slow': 'Медленный курсор', 'ctl.m.standard': 'Обычный курсор', 'ctl.m.fast': 'Быстрый курсор',
};
const en = {
  'yr.vsMore': '{n} more than in {y}', 'yr.vsLess': '{n} less than in {y}', 'yr.vsFewer': '{n} fewer than in {y}', 'yr.vsSame': 'As much as in {y}',
  'pw.short': 'Too short', 'pw.known': 'Easy to guess', 'pw.weak': 'Weak', 'pw.good': 'Good', 'pw.strong': 'Strong',
  'ctl.m.off': 'Off', 'ctl.m.slow': 'Slow pointer', 'ctl.m.standard': 'Normal pointer', 'ctl.m.fast': 'Fast pointer',
};
return { ru, en };
})();

// ==== everything else
import { langInfo, langOfTag } from './langs.js';
const ru = {
  // top bar / tabs
  'top.search': 'Поиск', 'top.fullscreen': 'Во весь экран', 'top.window': 'Оконный режим',
  'win.min': 'Свернуть', 'win.max': 'Развернуть', 'win.restore': 'Восстановить', 'win.close': 'Закрыть',
  // home
  'home.games': 'Игры', 'tile.library': 'Библиотека', 'home.libraryTitle': 'Библиотека игр', 'home.libLine': '{n} {w} · открыть библиотеку',
  'home.openApp': 'Открыть {app}', 'home.more': 'Подробнее',
  'home.empty': 'Игры пока не найдены', 'home.emptyHint': 'Игры лаунчеров этого компьютера появляются здесь сами. Если лаунчера ещё нет, Hex поможет его установить',
  'play.quit': 'Выйти из игры', 'quit.ask': 'Игра не закрывается. Закрыть принудительно?', 'quit.force': 'Закрыть принудительно',
  'toast.quitNothing': 'Похоже, игра уже закрыта', 'toast.quitFail': 'Не удалось закрыть игру', 'toast.quitStill': 'Игра всё ещё работает',
  'fmt.unknown': 'Неизвестно', 'size.approx': '≈ {s}',
  'det.loading': 'Загружаю данные об игре...', 'det.noData': 'Нет данных об этой игре', 'det.fail': 'Не удалось загрузить данные об игре',
  'det.noDataHint': 'Играть это не мешает: игра запускается как обычно',
  'det.about': 'Описание', 'det.family': 'из вашей семьи', 'det.srcWiki': 'Источник: Википедия и Викиданные (CC BY-SA)', 'det.srcRiot': 'Источник: официальный сайт Riot Games', 'det.srcEpic': 'Источник: магазин Epic Games', 'det.srcGog': 'Источник: каталог GOG', 'det.enOnlyStore': 'В магазине это описание есть только на английском', 'det.enOnlyWiki': 'Статьи на русском нет: описание из английской Википедии', 'det.enOnly': 'В Steam это описание есть только на английском', 'det.full': 'Показать полностью', 'det.short': 'Свернуть', 'det.developer': 'Разработчик', 'det.publisher': 'Издатель',
  'det.release': 'Дата выхода', 'det.genres': 'Жанры', 'det.trailers': 'Трейлеры', 'det.screens': 'Скриншоты', 'det.shotN': 'Скриншот {i} из {n}', 'det.reviews': 'Обзоры',
  'det.score.1': 'Крайне отрицательные', 'det.score.2': 'Очень отрицательные', 'det.score.3': 'Отрицательные', 'det.score.4': 'В основном отрицательные', 'det.score.5': 'Смешанные', 'det.score.6': 'В основном положительные', 'det.score.7': 'Положительные', 'det.score.8': 'Очень положительные', 'det.score.9': 'Крайне положительные',
  'det.positive': '{p}% положительных', 'det.total': 'всего {n}', 'det.hours': '{h} ч в игре', 'det.up': 'Рекомендует', 'det.down': 'Не рекомендует',
  'det.mute': 'Включить звук', 'det.unmute': 'Выключить звук', 'det.volume': 'Громкость', 'det.close': 'Закрыть', 'det.play': 'Воспроизвести', 'det.pause': 'Пауза', 'det.openInBrowser': 'Открыть в браузере', 'det.noPlay': 'Встроенный плеер не смог воспроизвести этот трейлер.',
  'det.hint': 'Вниз: подробности',
  // play
  'play.play': 'Играть', 'play.install': 'Установить', 'play.launching': 'Запускаю...', 'play.running': 'В игре', 'play.closing': 'Закрываю...', 'play.closeAsk': 'Закрыть «{t}» и начать эту игру?', 'play.closeDo': 'Закрыть и играть', 'play.closeNot': 'Играть, не закрывая', 'play.waitFor': 'Ждём {app}...', 'play.stuck': 'Не запускается?', 'launch.openApp': 'Открыть {app}', 'launch.stopWaiting': 'Перестать ждать', 'launch.close': 'Закрыть', 'err.retry': 'Повторить', 'err.getApp': 'Скачать {app}', 'launch.failTitle': 'Не удалось запустить «{t}»', 'launch.stuckTitle': 'Игра так и не появилась', 'launch.never': 'Игра «{t}» так и не запустилась',
  'launch.why.launcher': 'Лаунчер этой игры не установлен', 'launch.why.saves': 'Сейчас восстанавливаются сохранения: подождите минуту', 'launch.why.unknown': 'Hex не знает, чем её запустить: откройте игру в её лаунчере', 'launch.why.file': 'Файл игры не найден: диск отключён или игру удалили', 'launch.why.denied': 'Windows не разрешила запуск',
  'stage.label': 'Запуск «{t}»', 'stage.needsYou': '{app} ждёт вас: его окно открыто', 'stage.welcome': 'С возвращением · {time} в игре',
  'stage.preGame': 'Нажмите «Играть» в лаунчере игры', 'stage.preSteam': 'Подтвердите запуск в окне Steam', 'stage.prePlay': 'Нажмите «Играть» в {app}',
  // info
  'info.time': 'Время в игре', 'info.timeHex': 'Сыграно через Hex', 'info.timeIn': 'Время в {s}', 'info.timePlaynite': 'Playnite и Hex', 'info.last': 'Последний запуск', 'info.size': 'Размер', 'info.mac': 'На Mac', 'mac.native': 'Нативно', 'mac.crossover': 'Через CrossOver', 'mac.maybe': 'С оговорками', 'mac.no': 'Не пойдёт', 'info.launcher': 'Лаунчер', 'info.hltb': 'Прохождение', 'page.friendsIn': 'Сейчас играют: {names}',
  'info.notInstalled': 'Не установлена', 'info.details': 'Сведения',
  'fmt.never': 'Не играли', 'fmt.neverLaunched': 'Ещё не запускали', 'fmt.justNow': 'Только что', 'fmt.minAgo': '{n} мин назад',
  'fmt.min': '{n} мин', 'fmt.hm': '{h} ч {m} мин', 'fmt.h': '{h} ч', 'fmt.yesterday': 'Вчера',
  'fmt.hoursAgo': '{n} {w} назад', 'fmt.daysAgo': '{n} {w} назад', 'fmt.monthsAgo': '{n} {w} назад', 'fmt.yearsAgo': '{n} {w} назад',
  'u.hour': 'час|часа|часов', 'u.day': 'день|дня|дней', 'u.month': 'месяц|месяца|месяцев', 'u.year': 'год|года|лет', 'u.game': 'игра|игры|игр', 'u.country': 'страна|страны|стран',
  'size.gb': 'ГБ', 'size.mb': 'МБ',
  // menu
  'menu.page': 'Страница игры', 'menu.fav': 'В избранное', 'menu.unfav': 'Убрать из избранного', 'menu.folder': 'Открыть папку игры',
  'menu.hide': 'Скрыть из библиотеки', 'menu.show': 'Показать в библиотеке', 'menu.openApp': 'Открыть {app}',
  // library
  'lib.title': 'Библиотека игр', 'lib.installed': 'Установленные', 'lib.all': 'Все купленные', 'lib.favorites': 'Избранное',
  'lib.allLaunchers': 'Все',
  'sort.recent': 'Недавние', 'sort.name': 'По названию', 'sort.time': 'По времени в игре', 'sort.size': 'По размеру',
  'lib.emptyHidden': 'Скрытых игр нет', 'lib.emptyHiddenHint': 'Скрыть игру можно в её меню',
  'lib.emptyInstalled': 'Установленных игр пока нет', 'lib.emptyAll': 'Игр не найдено', 'lib.emptyFav': 'В избранном пока ничего нет',
  'lib.notInstalled': 'Не установлена',
  'lib.hidden': 'Скрытые', 'lib.reset': 'Сбросить фильтры',
  'lib.emptyFiltered': 'Под фильтры ничего не подошло', 'lib.emptyFilteredHint': 'Сбросьте фильтры или поменяйте вкладку',
  'lib.emptyFavHint': 'Добавить игру в избранное можно в её меню', 'lib.emptyInstalledHint': 'Купленные, но не установленные игры лежат во вкладке «Все купленные»',
  'lib.emptyScanHint': 'Если игры должны быть здесь, найдите их заново', 'lib.showAll': 'Показать все игры',
  'lf.title': 'Фильтры и сортировка', 'lf.sort': 'Сортировка', 'lf.hint': 'Жанры известны пока не для всех игр. Остальные Hex узнает сам.',
  'u.gameSee': 'игру|игры|игр', 'sheet.showN': 'Показать {n}', 'sheet.showNone': 'Нет подходящих игр',
  'sel.start': 'Выбрать несколько', 'sel.n': 'Выбрано: {n}', 'sel.pick': 'Отметьте игры', 'sel.all': 'Выбрать все', 'sel.clear': 'Снять выбор', 'sel.none': 'Сначала отметьте хотя бы одну игру', 'sel.addon': 'Эта плитка от дополнения, её нельзя отметить',
  'sel.coll': 'Коллекции…', 'sel.collTitle': 'Добавить в коллекцию', 'sel.status': 'Статус…', 'sel.undo': 'Отменить', 'sel.undone': 'Изменения отменены: {n}', 'sel.undoFail': 'Отменить уже нельзя',
  'sel.didAdd': '«{c}»: добавлено {n}', 'sel.didDel': '«{c}»: убрано {n}', 'sel.didStatus': '{s}: {n}', 'sel.didNoStatus': 'Статус снят: {n}', 'sel.didFav': 'Добавлено в избранное: {n}', 'sel.didUnfav': 'Убрано из избранного: {n}', 'sel.didHide': 'Скрыто: {n}', 'sel.didShow': 'Снова в библиотеке: {n}',
  'hint.mark': 'Отметить', 'hint.actions': 'Действия', 'hint.undo': 'Отменить',
  'lf.ttb': 'Время прохождения', 'lf.anyN': 'Любое', 'lf.anyI': 'Не важно', 'lf.played': 'Последний запуск', 'lf.size': 'Размер на диске', 'lf.installed': 'Установлена', 'lf.instYes': 'Установленные', 'lf.instNo': 'Не установленные', 'lf.favOnly': 'Только избранное',
  'lf.never': 'Ни разу', 'lf.month': 'За последний месяц', 'lf.halfYear': 'Больше полугода назад', 'lf.within': 'За последние {n} дн.', 'lf.notFor': 'Больше {n} дн. назад',
  'r.to': 'до {n} {u}', 'r.from': 'от {n} {u}', 'r.span': '{a}–{b} {u}', 'r.hours': 'ч', 'st.open': 'Не пройдено', 'set.h.smart': 'Умная коллекция',
  'sc.save': 'Сохранить как коллекцию…', 'sc.nothing': 'Сначала выберите фильтры', 'sc.saved': 'Коллекция «{c}» сохранена и будет обновляться сама', 'sc.changed': 'Условия «{c}» сохранены',
  'sc.taken': 'Коллекция с таким названием уже есть', 'sc.tooMany': 'Коллекций слишком много: удалите ненужные', 'sc.newer': 'Коллекции сохранены более новой версией Hex Launcher',
  'sc.rename': 'Переименовать', 'sc.change': 'Изменить условия…', 'sc.delete': 'Удалить…', 'sc.edit': 'Изменить «{c}»…', 'sc.all': 'Коллекции…',
  'sc.hint': 'Игры попадают сюда и уходят отсюда сами.', 'sc.partly': 'Часть условий задана в более новой версии: здесь они не действуют, но сохранятся.',
  'lf.genre': 'Жанр', 'lf.status': 'Статус', 'lf.collection': 'Коллекция', 'lf.text': 'Название', 'lf.textAsk': 'Часть названия', 'lf.any': 'Любой', 'lf.anyF': 'Любая', 'lf.unset': 'Не задано',
  'st.playing': 'Играю', 'st.done': 'Пройдено', 'st.planned': 'В планах', 'st.dropped': 'Брошено', 'st.none': 'Без статуса',
  'menu.status': 'Статус', 'menu.collections': 'Коллекции',
  'coll.new': 'Новая коллекция...', 'coll.newTitle': 'Новая коллекция', 'coll.newHint': 'Короткое название, например «Кооператив»', 'coll.placeholder': 'Название', 'coll.create': 'Создать',
  'coll.delete': 'Удалить коллекцию...', 'coll.deleteTitle': 'Какую удалить?', 'coll.deleteAsk': 'Игры останутся. Удалить коллекцию «{c}»?', 'coll.deleteDo': 'Удалить',
  'toast.status': '«{t}»: {s}', 'toast.statusOff': '«{t}»: статус снят', 'toast.collAdd': '«{t}» добавлена в «{c}»', 'toast.collDel': '«{t}» убрана из «{c}»',
  'toast.collNew': 'Коллекция «{c}» создана', 'toast.collRemoved': 'Коллекция «{c}» удалена', 'toast.collFail': 'Не удалось изменить коллекцию',
  'hr.title': 'Ряды главной', 'hr.up': 'Наверх',
  'set.cat.home': 'Главная', 'set.cat.homeHint': 'Какие ряды показывать и в каком порядке',
  'set.h.pins': 'Закреплённые игры', 'set.h.noPins': 'Чтобы закрепить игру в начале главной, откройте её меню «…».', 'set.h.rows': 'Ряды под играми',
  'set.h.intro': 'Эти ряды открываются стрелкой вниз с плитки «{l}». Порядок меняют кнопкой «{b}» или мышью.',
  'set.h.resetRows': 'Сбросить ряды', 'set.h.resetAll': 'Сбросить ряды и открепить игры', 'set.h.preview': 'Так будет на главной', 'set.h.fromAddon': 'Дополнение',
  'menu.pin': 'Закрепить на главной', 'menu.unpin': 'Открепить с главной', 'menu.pinMove': 'Переместить на главной', 'home.pinned': 'Закреплено в начале главной', 'home.pinsFull': 'Можно закрепить не больше {n} игр',
  'home.moving': 'Двигайте влево и вправо, Enter или A — готово', 'hint.rows': 'Ряды', 'hint.games': 'К играм', 'hint.done': 'Готово',
  'set.h.col': 'Коллекция', 'set.h.empty': 'Пока пусто',
  'set.h.noRows': 'Здесь появятся ваши коллекции и ряды дополнений. Коллекцию можно создать в меню игры «Статус и коллекции».', 'set.h.reset': 'Вернуть порядок и набор по умолчанию', 'set.h.move': 'Переместить',
  // search
  'search.placeholder': 'Игры, настройки, действия', 'search.recent': 'Недавние игры', 'search.none': 'Ничего не найдено', 'search.noneChild': 'Проверьте написание', 'search.noneOffline': 'Нет сети, поэтому в магазине не искали',
  // settings
  'set.title': 'Настройки', 'set.loadFail': 'Не удалось загрузить данные этой страницы.', 'set.partFail': 'Не удалось загрузить',
  'set.p.addonThemes': 'Темы дополнений', 'set.p.wallList': 'Список обоев', 'set.l.scanFail': 'Не удалось найти лаунчеры. Попробуйте ещё раз',
  'sync.lost': 'Не удалось узнать состояние синхронизации. На саму синхронизацию это не влияет.', 'sg.lost': 'Не удалось узнать состояние переноса. На сам перенос это не влияет.',
  'dl.lost': 'Не удалось прочитать список загрузок', 'dl.lostHint': 'На сами загрузки это не влияет', 'dl.old': 'Не удалось обновить список: показано то, что известно.', 'set.n.fail': 'Не удалось загрузить уведомления.', 'set.back': 'Назад',
  'set.cat.pictures': 'Оформление', 'set.cat.language': 'Язык',
  'set.cat.quit': 'Выйти из Hex Launcher',
  'set.cat.picturesHint': 'Тема, обои, главная, звуки меню',
  'set.l.games': '{n} {w}', 'set.l.noGames': 'Игр нет',
  'set.l.tp': 'Сторонние лаунчеры', 'tp.count': '{n} {w}', 'u.launcher': 'лаунчер|лаунчера|лаунчеров', 'tp.last': 'Использовался последним', 'tp.def': 'Запускается по умолчанию', 'tp.open': 'Открыть', 'tp.pick': 'Чем запустить {g}?', 'tp.change': 'Выбрать лаунчер', 'tp.gone': '{g}: лаунчер не найден на этом компьютере', 'tp.needsJava': 'Нужна Java', 'tp.needJava': '{g}: нужна Java. Установите её, и лаунчер запустится', 'src.thirdparty': 'Сторонние лаунчеры', 'src.thirdpartyShort': 'Сторонние',
  'set.l.report': 'Скопировать отчёт о поиске игр', 'set.l.reportDone': 'Отчёт скопирован, отправьте его разработчику', 'set.l.reportFail': 'Не удалось скопировать отчёт', 'set.l.none': 'Лаунчеры не найдены. Добавьте первый или поищите ещё раз.',
  'set.p.ai': 'Улучшать картинки', 'set.p.aiHint': 'Делает фоны чётче. Нужна не слишком старая видеокарта',
  'set.p.busy': 'Скачивается: {p}%',
  'set.lang.auto': 'Как в Windows', 'set.lang.note': 'Интерфейс перезагрузится после выбора.',
  'set.w.fullscreen': 'Во весь экран',
  'set.w.autostart': 'Запускать вместе с Windows',
  'set.w.motion': 'Меньше движения',
  'set.lib.scanning': 'Сканирую...',
  // toast / actions
  'toast.installOpen': 'Открываю установку «{t}»', 'toast.installLauncher': 'Лаунчер открыт: установите «{t}» там', 'toast.installFail': 'Не удалось открыть установку «{t}»',
  'toast.launcherFail': 'Не удалось открыть {app}', 'toast.folderFail': 'Папка игры недоступна', 'toast.favFail': 'Не удалось изменить избранное',
  'toast.hidden': '«{t}» скрыта. Вернуть: библиотека, вкладка «Скрытые»', 'toast.unhidden': '«{t}» снова видна',
  'toast.fav': '«{t}» в избранном', 'toast.unfav': '«{t}» убрана из избранного',
  'notice.undone': 'Восстановление из копии прервалось, прежние данные на месте', 'notice.undoLost': 'Восстановление из копии прервалось, и часть данных могла пропасть. Восстановите копию ещё раз',
  'notice.settings.restored': 'Настройки были повреждены. Возвращены прежние, без последних изменений', 'notice.settings.reset': 'Настройки были повреждены и сброшены. Если есть резервная копия, верните их из неё',
  'notice.library.restored': 'Данные библиотеки были повреждены. Возвращены прежние, без последних изменений', 'notice.library.reset': 'Данные библиотеки были повреждены и сброшены. Если есть резервная копия, верните их из неё',
  'notice.library.mended': 'Часть данных библиотеки была повреждена и пропущена, остальное на месте',
  'toast.refreshed': 'Библиотека обновлена', 'toast.upToDate': 'Обновлено', 'toast.refreshFail': 'Не удалось обновить библиотеку', 'toast.saveFail': 'Не получилось. Попробуйте ещё раз',
  'toast.libSaveFail': 'Изменения не записываются на диск: проверьте свободное место. Пока Hex Launcher открыт, они не потеряются', 'toast.libSaved': 'Изменения библиотеки сохранены',
  'toast.compFail': 'Не скачалось. Проверьте интернет и попробуйте ещё раз', 'fatal': 'Не удалось запустить интерфейс:',
  // launchers
  'src.custom': 'Свои игры', 'src.customShort': 'Свои', 'app.custom': 'лаунчер',
  // wizard
  'wz.r.offline': 'Нет соединения с интернетом: картинки догрузятся позже, когда он появится.', 'wz.r.error': 'Не всё получилось: {e}',
  'set.about': 'Hex Launcher {v}', 'set.sandboxOff': 'Окно запущено без защитной песочницы браузера (аварийный режим на этот запуск). Перезапустите лаунчер; если так каждый раз, обновите WebView2 или запустите без прав администратора.', 'toast.autostartFail': 'Не удалось включить автозапуск', 'set.p.noVulkan': 'Эта видеокарта не подходит',
  'wz.skipAll': 'Пропустить настройку', 'wz.next': 'Далее', 'wz.back': 'Назад', 'wz.skip': 'Пропустить', 'wz.step': 'Шаг {i} из {n}',
  'wz.w.title': 'Добро пожаловать', 'wz.w.text': 'Hex Launcher собирает игры из всех ваших лаунчеров на одном экране. Настройка займёт минуту, любой шаг можно пропустить.',
  'wz.w.lang': 'Язык интерфейса', 'wz.w.other': 'Другой язык',
  'wz.l.title': 'Ваши лаунчеры', 'wz.l.text': 'Hex Launcher читает списки игр и ничего не запускает без вашей команды. Войти в аккаунты можно на следующем шаге, по желанию.', 'wz.l.short': 'Hex Launcher читает списки игр и ничего не запускает без вашей команды. Ненужные можно выключить.',
  'wz.l.scanning': 'Ищу лаунчеры...',
  'wz.l.missing': 'Не найдены на этом компьютере: {list}.', 'wz.l.none': 'Ни одного лаунчера не нашлось. Hex установит нужный и сразу найдёт в нём игры. Игру без лаунчера можно добавить отдельно.',
  'wz.l.rescan': 'Найти заново', 'wz.l.report': 'Игр не видно? Скопировать отчёт', 'wz.l.off': 'Скрыто',
  'wz.p.title': 'Перенос из Playnite', 'wz.p.text': 'На этом компьютере есть Playnite. Если вы им пользовались, Hex Launcher может подхватить оттуда:',
  'wz.p.games': 'список игр', 'wz.p.time': 'время в игре и дату последнего запуска', 'wz.p.covers': 'обложки и фоны',
  'wz.p.safe': 'Playnite не меняется: данные только читаются.', 'wz.p.do': 'Перенести', 'wz.p.busy': 'Переношу...',
  'wz.p.done': 'Готово: перенесено игр {n}.', 'wz.p.fail': 'Не удалось перенести.', 'wz.p.retry': 'Повторить', 'wz.p.skip': 'Не переносить',
  'wz.q.title': 'Качество картинки', 'wz.q.text': 'Игры показываются на весь экран, поэтому картинки важны. Hex Launcher берёт то, что уже есть на компьютере, и может докачать лучшее.',
  'wz.q.steam': 'Скачивать обложки и фоны', 'wz.q.steamHint': 'Номера и названия ваших игр уходят в Steam, Microsoft Store и PlayStation Store, без аккаунта. Поиск по названию можно отключить в настройках.',
  'wz.q.ai': 'Улучшать картинки нейросетью', 'wz.q.aiHint': 'Скачает {mb} МБ. Нужна не слишком старая видеокарта',
  'wz.q.busy': 'Скачиваю: {p}%', 'wz.q.ready': 'Установлено. Фоны понемногу станут чётче сами.', 'wz.q.cancel': 'Отменить', 'wz.q.retry': 'Повторить',
  'wz.q.cancelled': 'Скачивание отменено.', 'wz.q.failed': 'Не удалось скачать.',
  'wz.win.title': 'Как открывать Hex Launcher?', 'wz.win.text': 'Это можно изменить в любой момент: F11 переключает полный экран.',
  'wz.win.full': 'Во весь экран', 'wz.win.fullHint': 'Как на консоли', 'wz.win.window': 'В окне', 'wz.win.windowHint': 'Размер и место запоминаются',
  'wz.win.auto': 'Запускать вместе с Windows', 'wz.win.autoHint': 'Откроется после входа в систему',
  'wz.r.title': 'Готовлю библиотеку', 'wz.r.text': 'Это можно не ждать: всё продолжится в фоне.',
  'wz.r.scan': 'Ищу игры', 'wz.r.scanned': 'Игры', 'wz.r.arts': 'Картинки', 'wz.r.found': 'Найдено игр: {n}',
  'wz.r.art': 'Загружаю картинки', 'wz.r.artN': 'Загружено {done} из {total}', 'wz.r.artOff': 'Скачивание картинок выключено.',
  'wz.r.doneTitle': 'Всё готово',
  'wz.s.games': 'Найдено', 'wz.s.accounts': 'Аккаунты', 'wz.s.noAccounts': 'пока нет, войти можно в настройках',
  'wz.r.doneText': 'Стрелки и Enter, Esc назад. Чтобы найти игру, просто начните печатать.', 'wz.r.donePad': 'Геймпад подключён, кнопки подписаны внизу экрана.',
  'wz.r.open': 'Начать',
  'err.offline': 'Нет соединения с интернетом. Проверьте подключение и попробуйте ещё раз.',
  'err.blocked': 'Сервер не отвечает. Возможно, его блокирует антивирус, брандмауэр или сеть.',
  'err.checksum': 'Файл скачался повреждённым и был отброшен. Попробуйте ещё раз.',
  'err.disk': 'Не хватает места на диске или нет доступа к папке.',
  'err.other': 'Что-то пошло не так. Попробуйте ещё раз.',
  // accounts
  'wz.a.title': 'Аккаунты', 'wz.a.text': 'Войдите в магазины, чтобы видеть и купленные, но не установленные игры. Всё по желанию.',
  'acc.privacy': 'Вход — на сайте самого магазина. Hex Launcher не видит пароль; хранит только ключ доступа, зашифрованный Windows, на этом ПК.',
  'acc.none': 'Список аккаунтов сейчас недоступен.', 'acc.beta': 'бета',
  'acc.out': 'Не вошли', 'acc.noNeed': 'Вход не нужен', 'acc.signingIn': 'Жду вход в окне магазина...', 'acc.in': 'Вошли как {name}', 'acc.inN': 'Вошли как {name}, {n} {w}',
  'acc.syncing': 'Вошли как {name}, обновляю список...', 'acc.expired': 'Нужно войти снова', 'acc.expiredKeep': 'Игры остаются в библиотеке',
  'acc.local': 'В клиенте Steam: {name}',
  'sw.title': 'Аккаунт Steam', 'sw.row': 'Аккаунт Steam', 'sw.rowHint': 'Переключение без пароля: Steam перезапустится с другим аккаунтом',
  'sw.only': 'Другие аккаунты появятся здесь, когда вы войдёте в них в клиенте Steam', 'sw.needsPw': 'Steam спросит пароль', 'sw.already': 'Уже выбран аккаунт {name}',
  'sw.switching': 'Переключаю Steam на {name}...', 'sw.done': 'Steam: аккаунт {name}', 'sw.donePlay': 'Steam: аккаунт {name}, запускаю игру', 'sw.login': 'Steam ждёт вход для {name}: введите пароль в его окне',
  'sw.ask': 'Игра на аккаунте {name}. Переключиться и запустить?', 'sw.askHere': 'Запустить на этом аккаунте',
  'sw.err.timeout': 'Steam не закрылся вовремя. Закройте его вручную и повторите', 'sw.err.game': 'Сначала закройте игру: Steam нельзя перезапустить под ней', 'sw.err.busy': 'Переключение уже идёт',
  'sw.err.nosteam': 'Steam не найден', 'sw.err.start': 'Steam закрыт, но не запустился: запустите его сами', 'sw.err.other': 'Не удалось переключить аккаунт Steam',
  'acc.signIn': 'Войти', 'acc.signInAgain': 'Войти снова', 'acc.signOut': 'Выйти', 'acc.cancel': 'Отмена', 'acc.refresh': 'Обновить список',
  'acc.openLauncher': 'Открыть лаунчер', 'acc.download': 'Установить лаунчер', 'acc.signOutOf': 'Выйти из {name}',
  'acc.err.timeout': 'Время ожидания входа вышло', 'acc.err.window': 'Не удалось открыть окно входа', 'acc.err.ea': 'EA пока не отдал список игр (бета). Попробуйте позже',
  'acc.err.sync': 'Не удалось обновить список игр', 'acc.err.other': 'Не удалось войти. Попробуйте ещё раз',
  'acc.err.network': 'Нет связи с магазином. Список обновится позже', 'acc.err.rate': 'Магазин просит подождать. Попробуйте позже',
  'acc.err.partial': 'Список получен не полностью, уже известные игры остались', 'acc.err.expired': 'Сеанс закончился, нужно войти снова',
  'acc.err.signin': 'Магазин не принял вход. Попробуйте ещё раз',
  'acc.err.locked': 'Выход не завершён: папка сеанса занята. Закройте окна магазина и попробуйте снова',
  'toast.signedIn': 'Вошли в {name}', 'toast.signedOut': 'Вышли из {name}', 'toast.accFail': 'Не удалось выйти из аккаунта. Попробуйте ещё раз', 'toast.downloadFail': 'Не удалось открыть страницу загрузки',
  // store (Магазин)
  'tab.games': 'Игры', 'tab.store': 'Магазин', 'tab.storeNew': '(есть новое)', 'top.sections': 'Разделы', 'lib.source': 'Лаунчер',
  'store.wishlist': 'Желаемое', 'store.free': 'Бесплатно', 'store.deals': 'Скидки',
  'store.emptyWish': 'В списке желаемого пока ничего нет', 'store.emptyWishHint': 'Добавьте игру с её страницы в магазине: здесь появятся скидки на неё',
  'store.importSteam': 'Импорт из Steam', 'store.addSearch': 'Добавить через поиск', 'store.addGames': 'Добавить игры',
  'store.importOk': 'Добавлено из Steam: {n}', 'store.importNone': 'Новых игр в списке Steam нет', 'store.importPrivate': 'Профиль Steam закрыт или список пуст',
  'store.importNoSteam': 'Войдите в Steam в настройках, чтобы импортировать список', 'store.importFail': 'Не удалось получить список Steam',
  'store.claimEpic': 'Забрать в Epic ↗', 'store.freeUntil': 'до {date}', 'store.freeFrom': 'с {date}', 'store.freeSoon': 'Скоро бесплатно',
  'store.mystery': 'Загадочная игра', 'store.mysteryWait': 'Epic назовёт эту игру, когда начнётся раздача', 'store.noFree': 'Сейчас бесплатных игр нет', 'store.noDeals': 'Скидок для вашего региона нет',
  'store.owned': 'В библиотеке',
  'store.prices': 'Цены', 'store.comparing': 'Сравниваю цены...', 'store.moreOffers': 'Ещё предложения: {n}',
  'store.typeKey': 'ключ', 'store.typeGift': 'гифт',
  'store.goodPrice': 'Сейчас хорошая цена', 'store.atLow': 'Минимум в Steam за всё время наблюдения',
  'store.seenLow': 'Самая низкая цена в Steam, которую видел Hex: {price} ({date})',
  'store.priceLater': 'Нет цены в вашем регионе', 'store.notReleased': 'Скоро выйдет',
  'store.hiddenOffers': 'Скрыто сомнительных предложений: {n}',
  'store.age': 'обновлено {n} {u} назад', 'store.ageNow': 'обновлено только что', 'au.min': 'мин', 'au.h': 'ч', 'au.d': 'дн',
  'store.rates': '≈, курс ЦБ от {date}', 'store.sellerGood': '{p}% положит.', 'store.regionsOf': 'регион: {r}', 'store.regionUnknown': 'регион не указан',
  'store.addWish': 'В желаемое', 'store.removeWish': 'Убрать из желаемого',
  'store.offline': 'Нет связи: показаны сохранённые данные', 'store.loading': 'Загружаю...', 'bk.listFail': 'Не удалось прочитать папку копий', 'store.pageFail': 'Не удалось загрузить страницу игры',
  'store.free0': 'Бесплатно', 'store.discount': '-{n}%', 'store.lowNote': 'Минимум',
  'store.menu.open': 'Страница игры', 'store.menu.web': 'Открыть в магазине ↗', 'store.menu.epic': 'Забрать в Epic ↗',
  'store.openFail': 'Не удалось открыть ссылку', 'store.wishAdded': 'Добавлено в желаемое', 'store.wishRemoved': 'Убрано из желаемого',
  'search.guess': 'Возможно, вы искали',
  'search.inLibrary': 'В библиотеке', 'search.inStore': 'В магазине', 'search.storeNone': 'В магазине ничего нет', 'search.storeLoading': 'Ищу в магазине...',
  'set.shop.region': 'Регион магазина', 'set.shop.currency': 'Показывать цены в', 'set.shop.currencyHint': 'Пересчёт по курсу ЦБ, со знаком ≈', 'set.shop.curAuto': 'Как в Steam ({cur})', 'set.shop.curOffline': 'Курсы валют пока не загрузились: нет связи', 'set.shop.find': 'Найти', 'set.shop.findHint': 'Название или код', 'set.shop.findNone': 'Ничего не нашлось. Искать ещё',
  'set.shop.riskyHint': 'Продавцы с низкой долей положительных отзывов и аккаунты вместо ключей не показываются',
  // store catalog
  'store.catalog': 'Каталог', 'cat.topSellers': 'Топ продаж', 'cat.new': 'Новинки', 'cat.soon': 'Скоро выйдут', 'cat.genres': 'Жанры', 'cat.all': 'Все',
  'cat.more': 'Показать ещё', 'cat.loadingMore': 'Загружаю ещё...', 'cat.filters': 'Фильтры', 'cat.sortBy': 'Сортировка: {s}', 'cat.reset': 'Сбросить',
  'cat.sort.popular': 'Популярные', 'cat.sort.new': 'Новые', 'cat.sort.discount': 'Со скидкой', 'cat.sort.rating': 'По рейтингу',
  'cat.back': 'К подборкам',
  'cat.empty': 'Ничего не нашлось', 'cat.emptyHint': 'Уберите часть фильтров или выберите другой жанр',
  'cat.offline': 'Нет связи с магазином', 'cat.offlineHint': 'Каталог появится, когда связь вернётся. Сохранённые страницы показываются сразу.', 'cat.retry': 'Повторить',
  'cat.score': '{p}%', 'cat.ignoredNote': 'скрыто из каталога',
  'cat.sum.price': 'до {price}', 'cat.sum.disc': 'скидка от {n}%', 'cat.sum.rating': 'рейтинг от {n}%', 'cat.sum.free': 'бесплатные', 'cat.sum.pad': 'геймпад',
  'cat.sum.soon': 'скоро выйдут', 'cat.sum.unreleased': 'с невышедшими', 'cat.sum.hideOwned': 'без купленных', 'cat.sum.showIgnored': 'с «не интересует»',
  'cat.sum.more': '+{n}',
  'sheet.title': 'Фильтры', 'sheet.tags': 'Жанры и теги', 'sheet.tagsAny': 'Любые', 'sheet.tagsN': 'Выбрано: {n}', 'sheet.price': 'Цена', 'sheet.priceAny': 'Любая',
  'sheet.priceTo': 'До {price}', 'sheet.discount': 'Скидка', 'sheet.discAny': 'Любая', 'sheet.discFrom': 'От {n}%', 'sheet.rating': 'Рейтинг обзоров',
  'sheet.ratingAny': 'Любой', 'sheet.ratingFrom': 'От {n}%', 'sheet.ru': 'Русский язык', 'sheet.ruAny': 'Любой', 'sheet.ruInterface': 'Интерфейс',
  'sheet.ruVoice': 'Озвучка', 'sheet.ruSubs': 'Субтитры', 'sheet.deck': 'Steam Deck', 'sheet.deckAny': 'Любой', 'sheet.deckPlayable': 'Играбельно и лучше',
  'sheet.deckVerified': 'Проверено', 'sheet.free': 'Только бесплатные', 'sheet.pad': 'Полная поддержка геймпада',
  'sheet.hideOwned': 'Скрыть игры из библиотеки', 'sheet.hideIgnored': 'Скрыть «не интересует»', 'sheet.show': 'Показать', 'sheet.reset': 'Сбросить всё',
  'sheet.release': 'Выход игры', 'sheet.relReleased': 'Вышли', 'sheet.relSoon': 'Скоро выйдут', 'sheet.relAny': 'Любые',
  'sheet.on': 'Да', 'sheet.off': 'Нет', 'sheet.back': 'Готово', 'sheet.tagsMax': 'Не больше 5 тегов', 'sheet.tagsHint': 'Выбранные теги складываются: игра должна подходить под все (не больше 5).',
  'sheet.metaFail': 'Список жанров не загрузился: остальные фильтры работают',
  'sheet.allTags': 'Все теги…', 'sheet.allTagsTitle': 'Все теги', 'sheet.tagFind': 'Найти тег', 'sheet.tagNone': 'Таких тегов нет',
  'store.menu.ignore': 'Не интересует', 'store.menu.unignore': 'Снова показывать', 'store.ignored': 'Скрыто. Вернуть можно в фильтрах каталога', 'store.unignored': 'Снова показывается',
  'sp.released': 'Вышла {date}', 'sp.soon': 'Скоро выйдет', 'sp.noDate': 'Дата выхода не объявлена', 'sp.soonOn': 'Выйдет {date}', 'sp.noScore': 'Обзоров пока нет', 'sp.liked': '{label}: {p}%',
  'sp.ru': 'Русский', 'sp.ruNone': 'Русского языка нет', 'sp.ruI': 'интерфейс', 'sp.ruV': 'озвучка', 'sp.ruS': 'субтитры',
  'rel.dlc': 'DLC', 'rel.demo': 'Демо-версия', 'rel.similar': 'Похожие игры', 'rel.dev': 'Ещё от {who}', 'rel.loading': 'Ищу DLC и похожие игры...', 'rel.none': 'DLC и похожих игр не найдено',
  'rel.fail': 'Не удалось загрузить: показано то, что есть', 'sp.hint': 'Вниз: подробности',
  // store extras (0.3)
  'store.importLink': 'Импорт по ссылке', 'store.importLinkTitle': 'Импорт списка желаемого по ссылке', 'store.importLinkHint': 'Вставьте ссылку на профиль Steam, SteamID или имя из адреса профиля. Список должен быть открыт для всех. Входить в аккаунт не нужно.', 'store.importDo': 'Импортировать',
  'store.importBadLink': 'Не удалось распознать профиль: проверьте ссылку',
  'ask.ok': 'Готово', 'ask.cancel': 'Отмена', 'pick.here': 'Выбрать эту папку', 'pick.up': 'На папку выше',
  'store.targetTitle': 'Желаемая цена', 'store.targetNone': 'Не задана', 'store.targetSet0': 'Желаемая цена…', 'store.targetNote': 'Желаемая цена: {price}',
  'store.targetCut': '{price}  (−{n}%)', 'store.targetClear': 'Убрать желаемую цену', 'store.targetNoPrice': 'У игры пока нет цены, ждать нечего',
  'store.targetSet': 'Скажу, когда цена будет не выше {price}', 'store.targetCleared': 'Желаемая цена убрана', 'store.targetReached': 'Желаемая цена достигнута', 'store.targetHint': 'Когда игра подешевеет до неё, придёт уведомление',
  'store.targetHit': '{title}: {price}, желаемая цена достигнута',
  'store.history': 'История цены', 'store.histLow': 'Минимум: {price}', 'store.histHigh': 'Максимум: {price}',
  'store.dsort.discount': 'Скидка', 'store.dsort.price': 'Цена', 'store.dsort.ending': 'Скоро закончится', 'store.dmin': 'Скидка от {n}%', 'store.dminAny': 'Любая скидка', 'store.dealsNone': 'Таких больших скидок сейчас нет',
  'store.freeWeek': 'Бесплатно на этой неделе', 'store.freeWeekNone': 'Сейчас бесплатной игры нет, следующая скоро', 'store.freeForever': 'Бесплатно навсегда', 'store.offlineHint': 'Проверьте подключение и повторите', 'store.retrying': 'Обновляю данные...',
  'cat.recent': 'Недавно смотрели', 'cat.src.gog': 'GOG: популярное', 'cat.src.epic': 'Epic: со скидкой',
  'sale.title': 'Ближайшие распродажи', 'sale.from': 'с {date}', 'sale.until': 'идёт до {date}',
  'sale.steam': 'Steam', 'sale.epic': 'Epic', 'sale.gog': 'GOG', 'sale.steamWinter': 'Зимняя распродажа Steam', 'sale.epicHoliday': 'Праздничная распродажа Epic', 'sale.gogWinter': 'Зимняя распродажа GOG',
  'sale.steamNextFest': 'Steam Next Fest', 'sale.steamSpring': 'Весенняя распродажа Steam', 'sale.steamSummer': 'Летняя распродажа Steam',
  'sale.steamAutumn': 'Осенняя распродажа Steam',
  // shell and input (0.3): hint bar, exit dialog, on-screen keyboard, interface size
  'exit.title': 'Выйти из Hex?', 'exit.minimize': 'Свернуть', 'exit.close': 'Выйти',
  'hint.select': 'Выбрать', 'hint.open': 'Открыть', 'hint.menu': 'Меню', 'hint.tabs': 'Разделы', 'hint.back': 'Назад',
  'hint.filters': 'Фильтры', 'hint.close': 'Закрыть', 'hint.cancel': 'Отмена', 'hint.change': 'Изменить', 'hint.apply': 'Применить',
  'osk.title': 'Экранная клавиатура', 'osk.space': 'Пробел', 'osk.done': 'Готово', 'osk.bksp': 'Стереть', 'osk.shift': 'Заглавная', 'osk.abcRu': 'АБВ', 'osk.abcEn': 'ABC',
  'osk.ime': 'Иероглифы и хангыль: с обычной клавиатуры или с телефона (раздел «Телефон» в настройках).',
  'osk.hType': 'Ввод', 'osk.hDel': 'Стереть', 'osk.hSpace': 'Пробел',
  'set.w.text.standard': 'Обычный',
  'set.w.contrast': 'Более чёткий текст', 'set.w.contrast.on': 'Включён', 'set.w.contrast.off': 'Выключен',
  'store.targetCustom': 'Своя цена…', 'store.priceHint': 'Число в {cur}. Скажу, когда цена упадёт до неё или ниже.', 'store.priceOk': 'Задать цену', 'store.priceBad': 'Нужна цена цифрами',
  'store.histOne': 'Hex следит за ценой с {date}: сравнивать пока не с чем', 'store.histGoal': 'Желаемая цена: {price}', 'store.histSpan': 'Hex видел: {from} – {to}',
  'store.usualPrice': 'Обычная цена', 'store.left': 'осталось {n}\u00A0{u}', 'store.ownedIn': 'Уже есть в {store}', 'store.takeFree': 'Забрать бесплатно ↗',
  'store.wishFree': '{title} из желаемого сейчас бесплатно',
  'store.oneFailed': '{store} не отвечает: показаны сохранённые данные', 'store.dsort.best': 'Лучшие для вас',
  'store.why.target': 'Желаемая цена достигнута', 'store.why.wishlist': 'В желаемом', 'store.why.low': 'Минимум', 'store.why.taste': 'Похоже на ваши игры',
  // system: notification centre, look, startup, data, profiles, display per game
  'top.notes': 'Уведомления: {n}', 'exit.toTray': 'Закрыть в трей', 'exit.quit': 'Выйти из Hex Launcher',
  'set.cat.notifications': 'Уведомления',
  'set.cat.profiles': 'Кто играет', 'set.cat.profilesHint': 'Профили и дети',
  'set.n.toast': 'Уведомления Windows',
  'set.n.readAll': 'Отметить всё прочитанным', 'set.n.clearAsk': 'Очистить все уведомления?', 'set.n.clearDo': 'Очистить',
  'set.n.none': 'Пока ничего нового', 'set.n.new': 'Новое', 'set.n.about': 'Здесь видно, когда игра из желаемого дошла до вашей цены, появилась бесплатная, нашлись новые игры или вышло обновление.',
  'note.price': 'Цена на «{title}» опустилась до желаемой: {price}', 'note.free': 'Бесплатно: {title}', 'note.found': 'Найдена новая игра: {title}', 'note.foundMore': 'Найдены новые игры: {title} и ещё {n}',
  'note.signin': '{p}: войдите снова. Игры остаются в библиотеке', 'note.update': 'Обновление Hex Launcher: {v}', 'note.updateHint': 'Проверяю обновление...',
  'set.p.theme': 'Тема', 'set.p.accent': 'Цвет выделения',
  'set.p.wall': 'Обои', 'set.p.wallNone': 'Из игр',
  'set.p.wallFolder': 'Открыть папку с обоями…', 'set.p.wallFolderHint': 'Положите туда картинку и откройте этот пункт снова',
  'theme.dark': 'Тёмная', 'theme.graphite': 'Графит', 'theme.black': 'Чёрная',
  'accent.white': 'Белый', 'accent.silver': 'Серебро', 'accent.grey': 'Серый',
  'set.w.tray': 'При закрытии оставаться возле часов', 'set.w.trayHint': 'Кнопка «закрыть» прячет окно в трей; выйти можно из меню значка',
  'set.w.bigPad': 'Большой экран при подключении геймпада', 'set.w.bigPadHint': 'Окно откроется на весь экран, даже если оно спрятано в трей',
  'set.cat.gamepad': 'Геймпад',
  'set.g.vib': 'Вибрация', 'set.g.vibHint': 'Только в меню Hex',
  'set.g.v.off': 'Выключена', 'set.g.v.soft': 'Мягкая', 'set.g.v.normal': 'Обычная', 'set.g.v.strong': 'Сильная',
  'set.g.light': 'Подсветка геймпада',
  'set.g.l.keep': 'Не менять', 'set.g.l.dim': 'Тусклый белый', 'set.g.l.off': 'Выключена',
  'set.g.none': 'Геймпад не подключён', 'set.g.charging': 'заряжается',
  'set.vp.declined': 'Нужно разрешение администратора, запрос отклонён', 'set.vp.fail': 'Не удалось записать список приложений', 'exit.leaveMode': 'Выйти из режима',
  'set.d.empty': 'Пусто', 'set.d.cleared': 'Временные файлы удалены',
  'set.d.working': 'Работаю…',
  'bk.make': 'Сделать копию', 'bk.makeHint': 'Библиотека, картинки, желаемое и настройки. Паролей и входов в аккаунты в копии нет',
  'bk.made': 'Копия сделана', 'bk.makeFail': 'Не удалось сделать копию',
  'bk.none': 'Копий пока нет. Файл с другого ПК положите в папку с копиями, и он появится здесь.',
  'bk.auto': 'Автоматическая, перед изменениями', 'bk.shared': 'В общей папке', 'bk.folder': 'Открыть папку с копиями', 'bk.folderHint': 'Копию с другого ПК положите сюда, свою возьмите отсюда', 'bk.folderFail': 'Не удалось открыть папку. Она здесь: {dir}',
  'bk.reading': 'Читаю копию…', 'bk.from': 'Версия Hex: {v}', 'bk.profile': 'профиль: {n}', 'bk.oldFile': 'Копия старой версии Hex', 'bk.kb': '{n} КБ', 'bk.count': '{n} {w}', 'u.collection': 'коллекция|коллекции|коллекций',
  'bk.p.library': 'Библиотека', 'bk.p.settings': 'Настройки', 'bk.p.settingsHint': 'Заменят нынешние. Обои и автозапуск останутся как есть', 'bk.p.wishlist': 'Желаемое', 'bk.p.options': 'Параметры запуска и экрана',
  'bk.fav': 'в избранном: {n}', 'bk.status': 'со статусом: {n}', 'bk.played': 'сыграно: {t}', 'bk.custom': 'своих игр: {n}', 'bk.customMissing': 'нет на этом ПК: {n}', 'bk.looks': 'своё название или картинки: {n}', 'bk.looksMissing': 'картинок нет в копии: {n}',
  'bk.how': 'Как восстановить', 'bk.merge': 'Добавить к тому, что есть', 'bk.replace': 'Сделать как в копии',
  'bk.own': 'Свои игры из копии', 'bk.own.hint': 'Эти программы будут запускаться как игры. Восстанавливайте, только если узнаёте их.', 'bk.own.noName': 'Без названия', 'bk.own.more': '… и ещё символов: {n}',
  'bk.ef.games': 'обновится игр: {n}', 'bk.ef.colAdd': 'новых коллекций: {n}', 'bk.ef.cusAdd': 'своих игр добавится: {n}', 'bk.ef.keeps': 'ничего не удалится', 'bk.ef.lose': 'потеряют отметки или время: {n}', 'bk.ef.colDel': 'коллекций удалится: {n}', 'bk.ef.cusDel': 'своих игр уберётся: {n}', 'bk.ef.wishDel': 'уйдёт из желаемого: {n}', 'bk.ef.same': 'ничего не потеряется',
  'bk.do': 'Восстановить', 'bk.doHint': 'Сначала сохраню копию того, что есть сейчас', 'bk.askMerge': 'Добавить данные из копии?', 'bk.askReplace': 'Заменить нынешние данные данными из копии?', 'bk.done': 'Готово, данные восстановлены',
  'bk.unknown': 'Часть данных сделана другой версией Hex, она не изменится.', 'bk.syncNote': 'Синхронизация включена: изменения попадут и на другие ПК.',
  'set.cat.sync': 'Синхронизация между ПК', 'sync.on': 'Включена', 'sync.off': 'Выключена',
  'sync.pick': 'Папка, общая для ваших ПК', 'sync.other': 'Другая папка…',
  'sync.folder': 'Папка',
  'sync.pcs': 'ПК с этой папкой', 'sync.here': 'Этот ПК', 'sync.alone': 'Других ПК пока нет. Включите синхронизацию на втором ПК и выберите там ту же папку.',
  'sync.inUse': 'здесь уже есть библиотека Hex',
  'sync.turnOn': 'Проще всего включить {name} в системе: после этого папка появится здесь сама. Подойдёт и любая другая общая папка.',
  'sync.noCloud': 'Общую папку удобно держать в Syncthing или Nextcloud: оба бесплатны и работают на Windows, macOS и Linux. Подойдёт и сетевой диск.',
  'sync.backups': 'Хранить в этой папке и резервные копии',
  'sync.backupsHint': 'Каждая ваша копия и ещё одна раз в неделю: на случай, если диск сломается',
  'sync.e.inHex': 'Это папка самого Hex. Выберите другую', 'sync.e.otherProfile': 'Эту папку уже использует другой профиль. Выберите другую',
  'bk.e.tooBig': 'Файл слишком большой для копии Hex', 'bk.e.damaged': 'Файл повреждён или скопирован не до конца. Ничего не изменилось', 'bk.e.notOurs': 'Это не копия Hex Launcher', 'bk.e.newer': 'Копия сделана более новой версией Hex. Обновите лаунчер', 'bk.e.unreadable': 'Не удалось открыть файл', 'bk.e.safety': 'Не удалось сохранить копию нынешних данных, поэтому ничего не изменилось', 'bk.e.failed': 'Не получилось. Все данные остались прежними',
  'bug.report': 'Сообщить об ошибке', 'bug.rowHint': 'Описание и отчёт уйдут разработчику. Сначала вы увидите всё, что отправится', 'bug.title': 'Что случилось?', 'bug.hint': 'Опишите, что делали и что пошло не так. На следующем шаге вы увидите всё, что отправится', 'bug.ph': 'Например: VALORANT не запускается из библиотеки', 'bug.next': 'Далее', 'bug.check': 'Вот что отправится', 'bug.checkHint': 'Ваш текст, версия, система и отчёт. Названия игр, папки, имена и ключи в отчёте заменены. Больше ничего не уйдёт', 'bug.sendText': 'Отправить без отчёта', 'bug.back': 'Назад к тексту', 'bug.send': 'Отправить', 'bug.sending': 'Отправляю отчёт…', 'bug.sent': 'Отчёт отправлен {id}. Спасибо!', 'bug.fail': 'Нет связи с сервером. Отчёт сохранён файлом', 'bug.tooMany': 'Слишком много отчётов подряд. Попробуйте через час', 'set.d.diagDone': 'Диагностика сохранена',
  'bk.note': 'Сохранения самих игр сюда не входят.',
  'prof.main': 'Основной', 'prof.intro': 'У каждого профиля свои избранное, статусы, желаемое и настройки. Установленные игры и входы в аккаунты общие для всех профилей.',
  'prof.current': 'Сейчас активен', 'prof.add': 'Добавить профиль…', 'prof.addTitle': 'Новый профиль', 'prof.addHint': 'Короткое имя, например «Аня»', 'prof.placeholder': 'Имя', 'prof.create': 'Создать',
  'prof.created': 'Профиль создан', 'prof.exists': 'Такой профиль уже есть',
  'prof.switch': 'Переключиться', 'prof.switchAsk': 'Hex перезапустится. Перейти в профиль «{name}»?', 'prof.switchDo': 'Перезапустить',
  'prof.deleteAsk': 'Удалить профиль «{name}» и все его данные?', 'prof.deleteDo': 'Удалить',
  // disk space (views/storage.js, room.js)
  'dsk.title': 'Место на дисках',
  'dsk.counting': 'Считаю…', 'dsk.system': 'Системный диск',
  'dsk.free': 'Свободно {s}', 'dsk.games': 'Игры {s}', 'dsk.total': 'Всего {s}', 'dsk.other': 'Другое {s}', 'dsk.offline': 'Диск отключён', 'dsk.noAnswer': 'Диск не отвечает',
  'dsk.allGames': 'Установленные игры', 'dsk.gamesOn': 'Игры на диске {d}', 'dsk.none': 'Установленных игр не найдено', 'dsk.noneHere': 'На этом диске игр нет', 'dsk.fail': 'Не удалось прочитать диски',
  'dsk.played': 'Последний запуск: {w}', 'dsk.noDate': 'Нет данных о запусках', 'dsk.shared': 'в одной папке с «{t}»', 'dsk.waiting': 'Ждёт удаления в {app}',
  'dsk.askFree': 'Освободится около {s}.', 'dsk.askShared': 'Папка общая с «{t}»: места может не прибавиться.',
  'dsk.openedApp': 'Открываю {app}: удалите там «{t}»', 'dsk.removing': '«{t}» удаляется…', 'dsk.removed': '«{t}» удалена', 'dsk.removedFree': '«{t}» удалена. На {d} свободно {s}', 'dsk.isRunning': 'Сначала закройте «{t}»',
  'dsk.offlineHint': '«{t}»: подключите диск, чтобы управлять игрой',
  'dsk.short': 'Мало места: на {d} свободно {f}, нужно около {n}.', 'dsk.fits': 'Поместится на диск {d}', 'dsk.makeRoom': 'Освободить место', 'dsk.installAnyway': 'Всё равно установить',
  // launch options, verify files, uninstall
  'menu.verify': 'Проверить файлы', 'menu.uninstall': 'Удалить игру',
  'lo.none': 'Нет', 'lo.auto': 'Не менять',
  'lo.argsTitle': 'Аргументы запуска', 'lo.argsHint': 'Через пробел, например: -windowed -novid', 'lo.save': 'Сохранить',
  'lo.argsHintUri': 'Этот лаунчер запускает игру по ссылке, поэтому аргументы сработают только вместе с выбранным файлом запуска.',
  'lo.exeTitle': 'Файл запуска', 'lo.noExes': 'В папке игры нет подходящих файлов', 'lo.saved': 'Параметры запуска сохранены', 'lo.fail': 'Не удалось сохранить параметры запуска',
  'lo.loadFail': 'Не удалось получить параметры запуска',
  'verify.steam': 'Steam проверяет файлы «{t}»', 'verify.page': 'Открыл «{t}» в {app}: проверка файлов в меню игры', 'verify.fail': 'Не удалось запустить проверку файлов',
  'uninstall.askFrom': 'Удалить «{t}» с диска {d}?', 'uninstall.askGame': 'Удалить «{t}»?',
  'uninstall.askIn': 'Удалить «{t}» в {app}?', 'uninstall.askWin': 'Удалить «{t}» в параметрах Windows?', 'uninstall.openWin': 'Открыть параметры Windows', 'mg.uninstallIn': 'Откроет {app}: удалить игру нужно там',
  'uninstall.nextHex': 'Файлы игры не вернуть.', 'uninstall.nextSetup': 'Откроется программа удаления игры.', 'uninstall.nextWin': 'Там нажмите «Удалить»', 'uninstall.nextClient': '{app} попросит подтверждение.', 'uninstall.nextMenu': 'Удаление там: в меню игры',
  'uninstall.do': 'Удалить игру', 'uninstall.client': '{app} спросит подтверждение: «{t}»',
  'uninstall.win': 'Открыл «{t}» в параметрах Windows: нажмите там «Удалить»', 'mg.uninstallWin': 'Откроет параметры Windows: удалить игру нужно там',
  'uninstall.page': 'Открыл «{t}» в {app}: удаление в меню игры', 'uninstall.fail': 'Не удалось запустить удаление',
  // statistics
  'stats.title': 'Статистика', 'set.cat.stats': 'Статистика',
  'stats.today': 'Сегодня', 'u.session': 'сеанс|сеанса|сеансов', 'stats.sessions': '{n} {w}',
  'stats.perDay': 'По дням за 30 дней',
  'stats.empty': 'Сыграйте в первую игру', 'stats.emptyHint': 'Здесь появится время в играх, которые вы запускаете из Hex Launcher', 'stats.tabOverview': 'Обзор', 'stats.tabMonths': 'По месяцам',
  'wp.title': 'Во что поиграть?', 'wp.time': 'Время', 'wp.time.any': 'сколько угодно', 'wp.time.30': 'полчаса', 'wp.time.120': 'два часа', 'wp.time.240': 'весь вечер',
  'wp.mode': 'Хочу', 'wp.mode.any': 'что угодно', 'wp.mode.continue': 'продолжить начатое', 'wp.mode.new': 'начать новое', 'wp.another': 'Другую', 'wp.notInstalled': 'не установлена',
  'wp.why.left': 'До конца сюжета примерно {h}', 'wp.why.usual': 'Обычно играете около {n} за раз', 'wp.why.last': 'Последний запуск: {when}', 'wp.why.played': 'Уже наиграно {h}', 'wp.why.playedHex': 'Через Hex Launcher наиграно {h}',
  'wp.putOff': 'Отложить',
  'wp.why.playing': 'Отмечена как «Играю»', 'wp.why.story': 'Сюжет примерно на {h}', 'wp.why.planned': 'У вас в планах', 'wp.why.like': 'Жанр «{g}», как у {t}', 'wp.why.neverInst': 'Установлена, но ни разу не запускалась', 'wp.why.never': 'Ни разу не запускалась', 'wp.why.neverHex': 'Через Hex Launcher ещё не запускалась',
  'wp.fail': 'Не удалось подобрать игры', 'wp.noLibrary': 'В библиотеке пока нет игр', 'wp.allRefused': 'Вы отложили все подходящие игры', 'wp.showAgain': 'Показать их снова', 'wp.none.continue': 'Начатых игр нет', 'wp.none.new': 'Неначатых игр нет', 'wp.none.any': 'Выбирать не из чего: всё пройдено или брошено', 'wp.showAny': 'Показать любые',
  'stats.tabHistory': 'История', 'hist.night': 'с полуночи', 'hist.more': 'Более ранние дни: на странице «По месяцам»', 'hist.game': 'Последние сеансы', 'hist.viaHex': 'Всего через Hex',
  'stats.prevMonth': 'Месяц раньше', 'stats.nextMonth': 'Месяц позже',
  'stats.noMonth': '{m}: игр не было', 'stats.loadFail': 'Не удалось загрузить статистику', 'stats.min': 'мин', 'stats.none': 'не играли',
  // свои игры, картинки по названию
  'cg.add': 'Добавить игру…', 'cg.pickTitle': 'Выберите игру', 'cg.pickFilter': 'Игры и ярлыки (*.exe, *.lnk, *.url)',
  'cg.added': 'Добавлено: {title}', 'cg.artAsk': 'Картинки Hex ищет по названию в Steam, Microsoft Store и PlayStation Store', 'cg.confirmAsk': 'Добавить ярлык с аргументами?\n\n{cmd}', 'cg.confirmAdd': 'Добавить', 'cg.exists': '«{title}» уже в библиотеке', 'cg.addedMany': 'Добавлено игр: {n}', 'cg.fail': 'Не удалось добавить игру',
  'cg.err.missing': 'файл не найден', 'cg.err.kind': 'нужен .exe, ярлык или ссылка на игру', 'cg.err.lnk': 'у ярлыка нет программы', 'cg.err.other': 'что-то пошло не так',
  'cg.dropRejected': 'Перетащите .exe, ярлык или ссылку на игру', 'cg.artOffline': 'Нет связи: картинки появятся позже',
  'cg.artNone': 'Картинки не нашлись. Их можно выбрать в «Управление игрой»', 'cg.saved': 'Сохранено', 'cg.removed': '«{title}» убрана из библиотеки', 'cg.running': 'Игра запущена',
  'cg.sec': 'Игра в библиотеке', 'cg.file': 'Файл запуска',
  'cg.remove': 'Убрать из библиотеки', 'cg.removeHint': 'Файл игры не удаляется', 'cg.removeAsk': 'Убрать «{title}» из библиотеки?', 'cg.removeYes': 'Убрать',
  // папка с играми
  'fs.menu': 'Добавить папку с играми…', 'fs.title': 'Папка с играми', 'fs.u.games': 'игру|игры|игр',
  'fs.intro': 'Выберите папку, где лежат игры без лаунчеров или эмуляторы. Hex найдёт их и покажет список, добавятся только отмеченные', 'fs.pick': 'Выбрать папку…', 'fs.pickTitle': 'Выберите папку с играми',
  'fs.mine': 'Ваши папки', 'fs.missing': 'Диск или папка недоступны. Добавленные игры остаются в библиотеке', 'fs.looked': 'Проверена: {when}', 'fs.fresh': 'Новых: {n}', 'fs.again': 'Проверить снова',
  'fs.forget': 'Забыть папку', 'fs.forgotten': 'Папка забыта, игры остались в библиотеке', 'fs.stop': 'Остановить поиск', 'fs.starting': 'Начинаю…', 'fs.progress': 'Просмотрено папок: {done} из {total}',
  'fs.background': 'Можно выйти с этого экрана: поиск продолжится, а список подождёт вас здесь',
  'fs.add': 'Добавить {n}', 'fs.adding': 'Добавляю…', 'fs.addHint': 'Только отмеченные. Файлы игр не меняются', 'fs.addNone': 'Ничего не добавлять', 'fs.addNoneHint': 'Запомнить папку и больше не предлагать эти игры',
  'fs.waits': 'Игры ещё не добавлены, список ждёт здесь',
  'fs.all': 'Отметить все', 'fs.none': 'Снять все отметки', 'fs.other': 'Другая папка', 'fs.g.found': 'Найдены', 'fs.g.check': 'Проверьте', 'fs.g.before': 'Уже предлагались',
  'fs.sure.medium': 'Скорее всего', 'fs.sure.low': 'Не уверены',
  'fs.why.several': 'подходит несколько программ', 'fs.why.name': 'имя программы не похоже на папку', 'fs.why.launcher': 'нашёлся только лаунчер или утилита', 'fs.why.notGame': 'не похоже на игру',
  'fs.why.args': 'запускается с аргументами', 'fs.why.loose': 'отдельная программа',
  'fs.program': 'Программа запуска', 'fs.rename': 'Изменить название', 'fs.otherFile': 'Другой файл…', 'fs.tick': 'Отметить', 'fs.argsAsk': 'Отметить игру с аргументами?\n\n{cmd}',
  'fs.skipped': 'Не показаны: {list}', 'fs.skip.launcher': 'из лаунчеров: {n}', 'fs.skip.added': 'уже добавлены: {n}', 'fs.skip.installer': 'только установщик: {n}', 'fs.skip.links': 'ссылки на другие папки: {n}', 'fs.skip.unreadable': 'нет доступа: {n}',
  'fs.cap.folders': 'Папок слишком много: просмотрены первые 2000', 'fs.cap.rows': 'Показаны первые 500 игр. Добавьте их и проверьте папку снова', 'fs.cap.time': 'Поиск шёл слишком долго и остановлен. Добавьте найденное и проверьте папку снова',
  'fs.nothing': 'Новых игр здесь не нашлось', 'fs.done': 'Добавлено: {n}. Картинки появятся чуть позже', 'fs.library': 'Открыть библиотеку', 'fs.undo': 'Отменить: убрать {n}', 'fs.undoHint': 'Из библиотеки. Файлы игр не удаляются', 'fs.undone': 'Убрано: {n}', 'fs.undoSome': 'Убрано: {n}. Запущенная игра осталась',
  'fs.remembered': 'Папка запомнена', 'fs.failed': 'Не удалось добавить: {title} (всего {n})', 'fs.ready': 'Поиск закончен: можно добавить {n}', 'fs.readyNone': 'Поиск закончен: новых игр нет',
  'fs.err.network': 'Сетевые папки не поддерживаются', 'fs.err.missing': 'Папка недоступна. Подключите диск и попробуйте снова', 'fs.err.file': 'Этот файл не подходит: нужен .exe игры', 'fs.err.other': 'Не получилось. Попробуйте ещё раз',
  'note.folder': 'Новая игра в вашей папке: {title}', 'note.folderMore': 'Новые игры в вашей папке: {title} и ещё {n}',
  'ap.title': 'Картинки игры', 'ap.searching': 'Ищу…', 'ap.intro': 'Выберите игру, чьи картинки показывать', 'ap.none': 'По запросу «{q}» ничего не найдено', 'ap.offline': 'Нет сети. Попробуйте позже',
  'ap.other': 'Искать другое название', 'ap.searchTitle': 'Поиск картинок', 'ap.searchHint': 'Название игры, как в Steam', 'ap.search': 'Искать', 'ap.clear': 'Убрать картинки Steam',
  'ap.linked': 'Картинки подобраны', 'ap.set': 'Картинки: {name}', 'ap.cleared': 'Картинки убраны', 'ap.loadFail': 'Не удалось найти картинки',
  'hint.section': 'Раздел',
  // details screen extras
  'det.pcgw': 'Сохранения и настройки (PCGamingWiki)', 'pcgw.saves': 'Сохранения', 'pcgw.cloud': 'Облачные сохранения', 'pcgw.hdr': 'HDR', 'pcgw.ultrawide': 'Ультраширокий экран',
  'pcgw.controller': 'Геймпад', 'pcgw.yes': 'Да', 'pcgw.no': 'Нет', 'pcgw.hackable': 'Только с правками', 'pcgw.limited': 'Частично', 'pcgw.full': 'Полная поддержка',
  'det.hltb': 'Сколько проходить (HowLongToBeat)', 'hltb.main': 'Сюжет', 'hltb.plus': 'Сюжет и допы', 'hltb.full': 'На 100%', 'hltb.hours': '{h} ч',
  'det.myShots': 'Мои скриншоты',
  // trophies (Steam achievements the PS5 way)
  'tro.title': 'Трофеи', 'det.tro': 'Трофеи', 'set.cat.trophies': 'Трофеи',
  'tro.line': '{u}/{n} · {p}%', 'tro.platinum': 'Платина', 'tro.summary': 'Получено {u} из {n}', 'tro.hidden': 'Скрытый трофей', 'tro.hiddenHint': 'Что это за трофей, станет известно после получения',
  'tro.tier.ultraRare': 'Ультраредкий', 'tro.tier.veryRare': 'Очень редкий', 'tro.tier.rare': 'Редкий', 'tro.tier.common': 'Обычный',
  'tro.at': 'получен {date}', 'tro.locked': 'Ещё не получен', 'tro.rarity': '{p}% игроков',
  'tro.recent': 'Недавно получены', 'tro.byGame': 'Игры по завершённости',
  'tro.scan': 'Читаю игры: {d} из {n}', 'tro.rescan': 'Обновить', 'tro.none': 'Пока нет трофеев', 'tro.noneHint': 'Запустите Steam и сыграйте в игру с достижениями',
  'tro.noAccount': 'Трофеи берутся из Steam', 'tro.noAccountHint': 'Откройте Steam на этом компьютере или войдите в него в настройках', 'tro.openAccounts': 'Настройки Steam',
  'gtro.all': 'Все', 'gtro.earned': 'Полученные', 'gtro.locked': 'Не полученные',
  'gtro.sortTitle': 'Сортировка', 'gtro.sort.default': 'Сначала новые', 'gtro.sort.rare': 'Сначала редкие', 'gtro.sort.common': 'Сначала частые', 'gtro.sort.name': 'По названию',
  'hint.trophies': 'Все трофеи',
  'tro.loadFail': 'Не удалось загрузить трофеи', 'toast.trophy': 'Трофей: {n}', 'toast.trophies': 'Новых трофеев: {n}. {g}', 'tro.more': 'и ещё {n}',
  'det.friends': 'Друзья',
  // optional data settings
  'set.x.ach': 'Трофеи', 'set.x.achHint': 'Работает и с закрытым профилем, если вы вошли в Steam',
  'set.x.profile': 'Профиль Steam', 'set.x.profileHint': 'Ссылка или ID. Пусто: аккаунт Steam на этом ПК', 'set.x.profileAsk': 'Профиль Steam',
  'set.x.profileAskHint': 'Ссылка вида steamcommunity.com/id/имя или длинный ID', 'set.x.profilePh': 'steamcommunity.com/id/...',
  'set.x.keyAsk': 'Ключ Steam Web API', 'set.x.keyAskHint': '32 символа, берётся на странице steamcommunity.com/dev/apikey', 'set.x.keySet': 'Задан', 'set.x.keyNone': 'Не задан',
  'set.x.keyClear': 'Удалить ключ', 'set.x.keyBad': 'Это не похоже на ключ Steam Web API', 'set.x.profileClear': 'Сбросить профиль',
  'set.x.hltb': 'Время прохождения игр',
  // friends (panel, wizard step, settings page)
  'top.friends': 'Друзья', 'top.friendsIn': 'Друзья, в игре: {n}',
  'fr.title': 'Друзья', 'fr.loading': 'Загружаю друзей...', 'fr.failed': 'Не удалось загрузить друзей',
  'fr.failedHint': 'Проверьте соединение и попробуйте ещё раз', 'fr.refresh': 'Обновить', 'fr.refreshing': 'Обновляю...', 'fr.refreshFail': 'Не удалось обновить', 'fr.opening': 'Открываю {p}...',
  'fr.off': 'Друзья выключены', 'fr.offHint': 'Список остаётся на этом ПК. Когда вы зовёте друга, Hex спрашивает у Steam, какие у него игры', 'fr.open.settings': 'Настройки друзей', 'fr.open.accounts': 'Лаунчеры и аккаунты',
  'fr.noAcc': 'Нет подключённых аккаунтов', 'fr.noAccHint': 'Войдите в Steam, Epic Games, EA или Xbox',
  'fr.none': 'Друзей пока не видно', 'fr.noneHint': 'Список пуст или аккаунты ещё не ответили',
  'fr.inGame': 'В игре', 'fr.online': 'В сети', 'fr.offline': 'Не в сети',
  'fr.st.online': 'В сети', 'fr.st.away': 'Нет на месте', 'fr.st.offline': 'Не в сети', 'fr.st.unknown': 'Статус неизвестен',
  'fr.line.expired': '{p}: войдите снова', 'fr.line.network': '{p}: нет связи, показан прошлый список', 'fr.line.rate': '{p}: слишком часто, обновлю позже', 'fr.line.error': '{p}: не удалось обновить',
  'fr.line.noAccount': '{p}: у этой записи Microsoft нет профиля Xbox', 'fr.line.child': '{p}: детская запись не подходит', 'fr.line.denied': '{p}: доступ запрещён',
  'fr.line.keyPrivate': '{p}: список друзей скрыт, ключ его не видит', 'fr.line.local': '{p}: имена из клиента, без статуса',
  'fr.find': 'Найти друга', 'fr.findAll': 'Показать всех', 'fr.findNone': 'Никого не нашлось',
  'fr.same': 'Объединить с другим аккаунтом', 'fr.same.who': 'С кем объединить', 'fr.sameAsk': '{a} и {b}: это один человек?', 'fr.sameDo': 'Объединить',
  'fr.apart': 'Разделить аккаунты', 'fr.apartAsk': '{n}: разделить аккаунты?', 'fr.apartDo': 'Разделить', 'fr.parted': '{n}: аккаунты теперь отдельно', 'fr.linked': '{a} и {b} теперь один человек',
  'wz.f.title': 'Друзья', 'wz.f.text': 'Один список друзей со всех ваших аккаунтов: кто в сети и во что играет. Чата внутри Hex нет: переписка открывается в приложении платформы.',
  'wz.f.local': 'Список остаётся на этом ПК. Когда вы зовёте друга, Hex спрашивает у Steam, какие у него игры. Выключить можно в любой момент.',
  'wz.f.master': 'Показывать друзей', 'wz.f.masterHint': 'Значок наверху и панель справа',
  'wz.f.xboxBusy': 'Жду вход в окне Microsoft...',
  // MCP: AI assistants
  'set.cat.mcp': 'ИИ-ассистенты (MCP)', 'set.cat.mcpHint': 'Доступ для Claude и других ассистентов', 'set.cat.mcplog': 'Журнал обращений',
  'set.mcp.intro': 'Ассистенты вроде Claude смогут смотреть вашу библиотеку, статистику, желаемое и друзей в сети. Доступ есть только у программ на этом компьютере, но то, что ассистент прочитал, он может отправить своему разработчику. Перед запуском игры Hex спросит вас, если вы не разрешили запуск на 24 часа.',
  'set.mcp.master': 'Доступ для ИИ-ассистентов', 'set.mcp.off': 'Выключено: подключиться нельзя', 'set.mcp.on': 'Включено: ждёт подключения ассистента', 'set.mcp.err': 'Не удалось включить: {e}',
  'set.mcp.copy': 'Подключить ассистента…', 'set.mcp.copyHint': 'Скопирует настройку: вставьте её в ассистента', 'set.mcp.copied': 'Скопировано', 'set.mcp.copyFail': 'Не удалось скопировать',
  'set.mcp.cd': 'Claude Desktop', 'set.mcp.cc': 'Claude Code', 'set.mcp.other': 'Другие приложения',
  'set.mcp.log': 'Журнал обращений', 'set.mcp.logHint': 'Что и когда запрашивали ассистенты', 'set.mcp.logEmpty': 'Пока пусто', 'set.mcp.logClear': 'Очистить журнал', 'set.mcp.logClearAsk': 'Очистить журнал обращений?',
  'set.mcp.trusted': 'Запускают игры без вопроса: {names}', 'set.mcp.forget': 'Снова спрашивать перед запуском',
  'set.mcp.revokeHint': 'Новый ключ: все ассистенты отключатся', 'set.mcp.revokeAsk': 'Отозвать доступ у всех ассистентов?', 'set.mcp.revokeDo': 'Отозвать', 'set.mcp.revoked': 'Доступ отозван. Перезапустите ассистента, чтобы он подключился заново',
  'set.mcp.note': 'MCP {v} · только этот компьютер',
  'mcp.o.ok': 'Выполнено', 'mcp.o.denied': 'Отказано', 'mcp.o.limited': 'Слишком часто', 'mcp.o.invalid': 'Неверный запрос', 'mcp.o.error': 'Ошибка',
  'mcp.t.list_games': 'Список игр', 'mcp.t.game_info': 'Сведения об игре', 'mcp.t.recently_played': 'Недавно играли', 'mcp.t.not_played_for': 'Давно не играли', 'mcp.t.stats': 'Статистика',
  'mcp.t.wishlist_deals': 'Скидки на желаемое', 'mcp.t.search_store': 'Поиск в магазине', 'mcp.t.friends_online': 'Друзья в сети', 'mcp.t.launch_game': 'Запуск игры',
  'mcp.t.mcp_on': 'Доступ включён', 'mcp.t.mcp_off': 'Доступ выключен', 'mcp.t.revoke': 'Доступ отозван',
  'mcp.ask': 'Разрешить «{client}» запустить «{game}»?', 'mcp.once': 'Запустить', 'mcp.always': 'Разрешить «{client}» на 24 часа',
  'set.f.conn': 'Аккаунт подключён', 'set.f.viaKey': 'Видно по вашему ключу Steam Web API', 'set.f.notConn': 'Аккаунт не подключён', 'set.f.xboxOutAsk': 'Друзья Xbox пропадут из списка. Выйти из Xbox?',
  'wz.f.key': 'Использовать мой ключ Steam', 'wz.f.keyHint': 'Для друзей со скрытым профилем, без входа в Steam. Ключ остаётся на этом ПК', 'wz.f.keySet': 'Ключ задан: друзья читаются по нему, даже при скрытом профиле', 'wz.f.keyEnter': 'Ввести', 'wz.f.keyChange': 'Изменить', 'wz.f.keyHow': 'Как получить ключ', 'set.f.steamNeed': 'Нужен вход для друзей',
  'set.f.xboxNote': 'Вход в Xbox нужен только для друзей: установленные игры Xbox видны и без него.',
  // Downloads
  'dl.title': 'Загрузки', 'dl.now': 'Сейчас', 'dl.next': 'В очереди', 'dl.recent': 'Недавние',
  'dl.clear': 'Очистить недавние', 'dl.none': 'Загрузок нет', 'dl.noneHint': 'Установите игру из библиотеки: загрузка появится здесь', 'dl.top': 'Загрузки: {p}%',
  'dl.s.preparing': 'Подготовка', 'dl.s.downloading': 'Скачивается', 'dl.s.paused': 'На паузе', 'dl.s.verifying': 'Проверка файлов', 'dl.s.installing': 'Установка', 'dl.s.moving': 'Копируется',
  'dl.done.install': 'Установлено', 'dl.done.update': 'Обновлено', 'dl.done.move': 'Перенесено',
  'dl.u.downloading': 'Обновление скачивается', 'dl.u.paused': 'Обновление на паузе', 'dl.u.installing': 'Установка обновления', 'dl.u.next': 'Обновление скоро начнётся', 'dl.u.gameRunning': 'Обновление начнётся, когда вы закроете игру', 'dl.u.otherDownload': 'Обновление начнётся, когда {app} закончит текущую загрузку', 'dl.u.storeQueue': 'Обновление начнёт {app}', 'dl.m.next': 'Перенос скоро начнётся', 'dl.m.gameRunning': 'Перенос начнётся, когда вы закроете игру', 'dl.m.otherDownload': 'Перенос начнётся, когда {app} закончит текущую загрузку', 'dl.fail.install': 'Установка не удалась', 'dl.fail.update': 'Обновление не удалось', 'dl.fail.move': 'Перенос не удался', 'dl.fail.room': 'на {d} не хватает места',
  'dl.of': '{a} из {b}', 'dl.ofAbout': '≈ {a} из {b}', 'dl.speed': '{s}/с', 'dl.free': 'свободно {s}', 'dl.tooSmall': 'Мало места',
  'dl.wait.next': 'Скоро начнётся', 'dl.wait.gameRunning': 'Начнётся, когда вы закроете игру', 'dl.wait.otherDownload': 'Начнётся, когда {app} закончит текущую загрузку',
  'dl.wait.closeClient': 'Закройте {app}, чтобы продолжить', 'dl.wait.storeQueue': '{app} начнёт сам', 'dl.wait.closingClient': '{app} закрывается',
  'dl.a.install': 'Установить', 'dl.a.update': 'Обновить сейчас', 'dl.a.pause': 'Пауза', 'dl.a.resume': 'Продолжить', 'dl.a.cancel': 'Прекратить загрузку', 'dl.a.cancelIn': 'Отменить в {app}', 'dl.a.move': 'Перенести', 'dl.a.openClient': 'Открыть {app}',
  'dl.which': 'Что установить?', 'dl.t.asking': 'Узнаю у {app}, что можно установить...', 'dl.t.held': '{t}: на паузе', 'dl.t.resumed': '{t}: продолжаю',
  'dl.issue.upToDate': 'Новой версии нет', 'dl.issue.signIn': 'Войдите в {app} снова', 'dl.issue.toolFailed': 'Не удалось получить или запустить butler, инструмент itch.io. Проверьте интернет и попробуйте ещё раз',
  'acc.signingInWeb': 'Жду вход в браузере...', 'acc.itchNote': 'Вход откроется в браузере, на сайте itch.io. Для установки игр Hex один раз скачает butler, инструмент самого itch.io (около 10 МБ).',
  'acc.itchPlain': 'Исключение — itch.io: его ключ лежит в папке данных Hex без шифрования.', 'acc.itchKey': 'Игры ставит butler, инструмент itch.io. Ключ доступа хранит он сам, без шифрования, в папке данных Hex.', 'acc.err.butler': 'Не удалось скачать или запустить butler. Проверьте интернет и попробуйте ещё раз',
  'mg.uninstallHex': 'Hex удалит файлы игры сам',
  'uninstall.setup': 'Открыл программу удаления: «{t}»', 'mg.uninstallSetup': 'Откроет программу удаления игры',
  'dl.retry': 'Повторить', 'dl.where': 'Куда установить?',
  'dl.need': 'Нужно около {s}.', 'dl.drive': 'Диск {d}', 'dl.a.cancelMove': 'Прекратить перенос', 'dl.askStop': 'Удалить скачанное ({s})?', 'dl.show': 'Показать в загрузках',
  'dl.inClient': 'Установить через окно {app}', 'dl.restartNote': '{app} закроется на несколько секунд', 'dl.closeNote': '{app} нужно будет закрыть',
  'dl.pauseNote': 'На время паузы {app} закрыт', 'dl.noPause': 'Пауза сейчас только в окне {app}: идёт игра или он занят',
  'dl.move': 'Перенести на другой диск', 'dl.moveHint': 'Игра останется установленной, сохранения не изменятся', 'dl.moveWhere': 'Куда перенести?', 'dl.noTargets': 'У {app} нет папки на другом диске. Добавьте её в настройках {app}',
  'play.loading': 'Загрузка {p}%', 'dl.t.install': '{t}: установлено, можно играть', 'dl.t.update': '{t}: обновлено', 'dl.t.move': '{t}: перенесено',
  'dl.t.window': 'Продолжите в окне {app}', 'dl.t.cancelled': 'Отменено', 'dl.t.paused': '{t}: на паузе, {app} закрыт', 'dl.t.queued': '{t}: добавлено в загрузки', 'dl.t.closed': '{t}: начнётся, когда вы закроете {app}',
  'dl.issue.clientMissing': '{app} не найден на этом ПК', 'dl.issue.clientDidNotClose': '{app} не закрылся вовремя. Ничего не изменено', 'dl.issue.unknownFormat': 'Hex не узнал файлы {app} и ничего не менял. Сделайте это в {app}',
  'dl.issue.noSpace': 'Не хватает места на диске', 'dl.issue.folderTaken': 'В этой папке уже есть файлы. Ничего не изменено', 'dl.issue.writeFailed': 'Не удалось записать файлы {app}. Прежние возвращены на место',
  'dl.issue.moveFailed': 'Перенос не удался. Игра осталась на прежнем месте', 'dl.issue.interrupted': 'Hex закрылся во время работы. Игра осталась на прежнем месте', 'dl.issue.storeError': '{app} сообщает об ошибке', 'dl.issue.startFailed': 'Не удалось запустить {app}', 'dl.issue.notNow': 'Сейчас {app} закрывать нельзя: идёт игра или другая загрузка. Ничего не изменено',
  // game menu (short) and "Управление игрой"
  'menu.statusColl': 'Статус и коллекции', 'menu.manage': 'Управление игрой…',
  'mg.title': 'Управление игрой', 'mg.launch': 'Запуск', 'mg.args': 'Аргументы запуска', 'mg.argsHint': 'Например -windowed. Передаются игре при каждом запуске из Hex',
  'mg.exe': 'Файл запуска', 'mg.exeHint': 'Какой файл из папки игры запускать',
  'mg.skip': 'Пропускать лаунчер игры', 'mg.skipHint': 'Игра стартует сразу, без своего окна с кнопкой «Играть» ({arg})',
  'mg.skipSteam': 'Игра стартует сразу, без своего окна с кнопкой «Играть» ({arg}). Steam будет спрашивать подтверждение при каждом запуске',
  'mg.verifyHint': 'Проверку выполнит {app}', 'mg.remove': 'Удаление', 'mg.uninstallHint': 'Игру удалит {app}',
  'sw.ownerAway': 'не активен: Hex спросит при запуске',
  'sw.forgot': 'Аккаунт {name} убран из списка Steam на этом ПК', 'sw.forget.running': 'Сначала закройте Steam: пока он запущен, список аккаунтов менять нельзя',
  'sw.forget.active': 'Это активный аккаунт. Сначала переключитесь на другой',
  // Settings > Accounts
  'acc.games': '{n} {w}', 'acc.gamesPc': '{n} {w} на этом ПК', 'acc.inShort': 'Вошли', 'acc.syncShort': 'Обновляю список...', 'acc.xboxSub': 'Друзья и профиль Xbox',
  'acc.count': '{n} {w}', 'acc.active': 'Активный', 'u.account': 'аккаунт|аккаунта|аккаунтов',
  'acc.gamesBoth': '{n} {w}  ·  {p} на этом ПК', 'acc.onPc': 'Установлено с этого аккаунта', 'acc.reLoginStore': 'Вход в магазин нужен для списка купленных игр',
  'acc.add': 'Добавить аккаунт', 'acc.makeActive': 'Играть с этого аккаунта (Steam перезапустится)', 'acc.reLogin': 'Войти снова', 'acc.store': 'Вход в магазин',
  'acc.removeAsk': 'Игры останутся в библиотеке. Выйти из {name}?', 'acc.removeSteamAsk': 'Убрать {name} из списка Steam на этом ПК?',
  'acc.replaceAsk': 'Заменить аккаунт {name} в {app}?', 'acc.replaceDo': 'Войти другим аккаунтом',
  // addons (docs/addons.md)
  'set.cat.addons': 'Дополнения', 'set.cat.addonsHint': 'Расширения, ИИ-ассистенты, Hex в Steam',
  'addon.none': 'Дополнений пока нет.',
  'addon.install': 'Установить из файла…', 'addon.installHint': 'Файл .hexaddon',
  'addon.folder': 'Открыть папку дополнений', 'addon.folderHint': 'Папка, которую Hex просматривает сам',
  'addon.askTitle': 'Установка дополнения',
  'addon.installed': '«{n}» установлено. Проверьте разрешения.', 'addon.updated': '«{n}» обновлено до {v}.', 'addon.installFail': 'Не удалось установить: {e}',
  'addon.state.on': 'Включено', 'addon.state.off': 'Выключено', 'addon.state.err': 'Выключено после ошибки: {e}',
  'addon.menu.details': 'Подробности', 'addon.menu.perms': 'Разрешения', 'addon.menu.remove': 'Удалить',
  'addon.enable': 'Дополнение',
  'addon.allow': 'Разрешить и включить', 'addon.allowHint': 'Дополнению нужны разрешения ниже. Любое можно отозвать позже.',
  'addon.h.perms': 'Разрешения', 'addon.h.settings': 'Настройки', 'addon.h.about': 'Сведения',
  'addon.noPerms': 'Дополнению не нужны разрешения.',
  'addon.risk.high': 'Осторожно',
  'addon.perm.storage': 'Хранить свои данные', 'addon.perm.storageHint': 'Небольшое хранилище только для этого дополнения',
  'addon.perm.notifications': 'Показывать сообщения', 'addon.perm.notificationsHint': 'Короткие уведомления внизу окна',
  'addon.perm.games.read': 'Видеть список игр', 'addon.perm.games.readHint': 'Названия игр в вашей библиотеке. По нажатию в дополнении одна из них может запуститься',
  'addon.perm.home.sections': 'Раздел на главной', 'addon.perm.home.sectionsHint': 'Свой ряд плиток. Нажатие на плитку может открыть страницу сайта или магазина',
  'addon.perm.game.actions': 'Действия для игры', 'addon.perm.game.actionsHint': 'Пункт в «Управление игрой». Дополнение узнает, у какой игры вы его нажали',
  'addon.perm.library.source': 'Добавлять игры в библиотеку', 'addon.perm.library.sourceHint': 'Свой список рядом с остальными. Нажатие может открыть страницу сайта или магазина',
  'addon.perm.theme': 'Менять цвета оформления', 'addon.perm.themeHint': 'Только цвета, ничего больше',
  'addon.perm.launch.exe': 'Запускать программы на ПК', 'addon.perm.launch.exeHint': 'Только по вашему нажатию и только из папок, которые вы укажете. Перед первым запуском Hex покажет команду',
  'addon.perm.net': 'Выходить в сеть: {host}', 'addon.perm.netHint': 'Только на этот адрес и только по https',
  'addon.about.version': 'Версия', 'addon.about.author': 'Автор', 'addon.about.id': 'Идентификатор', 'addon.about.storage': 'Хранилище',
  'addon.removeHint': 'Вместе с его данными', 'addon.removeAsk': 'Удалить «{n}» вместе с его данными?', 'addon.removeDo': 'Удалить', 'addon.removed': 'Дополнение удалено',
  'addon.autoOff': '«{n}» выключено: оно не отвечало', 'addon.failed': 'Дополнение не ответило',
  'addon.perm.override': 'Работать с {host} вместо Hex', 'addon.perm.overrideHint': 'Дополнение увидит ваши игры из этого магазина и будет само их запускать. Включайте, только если доверяете автору',
  'addon.perm.game.panels': 'Блок на странице игры', 'addon.perm.game.panelsHint': 'Короткая справка в «Управление игрой». Дополнение узнает, какую игру вы открыли',
  'addon.perm.store.data': 'Данные магазина', 'addon.perm.store.dataHint': 'Свой ряд с ценами и скидками на главной. Нажатие откроет страницу предложения',
  'addon.perm.metadata': 'Сведения об играх', 'addon.perm.metadataHint': 'Описание, разработчик, жанры. Получает названия ваших игр',
  'addon.perm.wallpapers': 'Обои', 'addon.perm.wallpapersHint': 'Свои картинки в списке обоев',
  'addon.perm.launch.hooks': 'Действия при запуске игры', 'addon.perm.launch.hooksHint': 'Выполняется до и после запуска, не дольше нескольких секунд. Дополнение узнает, какую игру вы запускаете',
  'addon.perm.commands': 'Команды', 'addon.perm.commandsHint': 'Кнопки на странице дополнения',
  'addon.perm.background': 'Работать в фоне', 'addon.perm.backgroundHint': 'Редкие задачи по расписанию, не чаще раза в 15 минут',
  'addon.h.commands': 'Команды',
  'addon.prov.use': 'Заменить встроенный {p}', 'addon.prov.useHint': 'Дополнение увидит ваши игры в «{p}» и решит, что запускать',
  'addon.prov.ask': 'Заменить «{p}» на «{n}»?', 'addon.prov.yes': 'Заменить',
  'addon.prov.fellBack': 'Дополнение для «{n}» не отвечало. С этим магазином снова работает сам Hex',
  'addon.prov.needOn': 'Сначала дайте дополнению остальные разрешения',
  'addon.state.restored': 'Файл с настройками дополнений был повреждён и восстановлен из резервной копии', 'addon.state.reset': 'Файл с настройками дополнений повреждён, копии нет. Все дополнения выключены: включите их снова в разделе «Дополнения»', 'addon.state.notSaved': 'Не удалось сохранить настройки дополнений: после перезапуска последнее изменение пропадёт',
  'addon.from': 'Дополнение «{n}»', 'addon.linkRefused': 'Hex не открыл эту ссылку: она не просто показывает страницу магазина', 'addon.noGame': 'Этой игры нет среди установленных',
  'addon.exe.fail': 'Программа не запустилась: её нет или она не из выбранных папок', 'addon.exe.addPh': 'D:\\Games',
  'addon.meta.developer': 'Разработчик', 'addon.meta.publisher': 'Издатель', 'addon.meta.release': 'Выход', 'addon.meta.genres': 'Жанры',
  'addon.exe.ask': 'Разрешить «{n}» запустить программу?', 'addon.exe.run': 'Запустить', 'addon.exe.head': 'Папки для программ', 'addon.exe.add': 'Добавить папку…',
  'addon.perm.games.activity': 'Видеть, во что вы играете', 'addon.perm.games.activityHint': 'Время в играх, последний запуск и избранное',
  'addon.perm.events.library': 'Знать об изменениях в библиотеке', 'addon.perm.events.libraryHint': 'Сигнал, когда игры появляются, удаляются или устанавливаются',
  'addon.perm.events.games': 'Знать, когда вы играете', 'addon.perm.events.gamesHint': 'Сигнал о начале и конце игры. Какая это игра, дополнение узнает, только если видит список игр',
  'addon.perm.events.downloads': 'Знать о загрузках', 'addon.perm.events.downloadsHint': 'Сколько скачано и с какой скоростью. Что именно, дополнение узнает, только если видит список игр',
  'addon.perm.store.provider': 'Добавить свой магазин', 'addon.perm.store.providerHint': 'Свои игры в библиотеке: установка, обновление и запуск через это дополнение. Доступа к вашим файлам не даёт',
  'addon.h.broken': 'Не удалось прочитать',
  'addon.store.h': 'Загрузки', 'addon.store.where': 'Куда: {t}', 'addon.store.free': 'свободно {s}', 'addon.store.speed': '{s}/с', 'addon.store.nothing': 'Сейчас ничего нельзя сделать',
  'addon.store.update': 'Обновить', 'addon.store.pause': 'Пауза', 'addon.store.resume': 'Продолжить', 'addon.store.cancel': 'Отменить загрузку', 'addon.store.move': 'Перенести на другой диск…',
  'addon.store.uninstall': 'Удалить игру', 'addon.store.uninstallAsk': 'Удалить «{t}» с компьютера?',
  'addon.store.done.install': 'Установлено: {t}', 'addon.store.done.update': 'Обновлено: {t}', 'addon.store.done.move': 'Перенесено: {t}', 'addon.store.failed': 'Не получилось: {t}',
  'addon.store.s.queued': 'В очереди', 'addon.store.s.preparing': 'Подготовка', 'addon.store.s.downloading': 'Скачивается', 'addon.store.s.paused': 'Пауза', 'addon.store.s.verifying': 'Проверка файлов', 'addon.store.s.installing': 'Устанавливается', 'addon.store.s.done': 'Готово', 'addon.store.s.failed': 'Ошибка',
  'set.cat.addondev': 'Для разработчиков', 'set.cat.addonlog': 'Журнал', 'set.cat.addoncheck': 'Проверка',
  'addon.dev.entryHint': 'Своё дополнение: шаблон, журнал, проверка', 'addon.dev.onHint': 'Режим разработчика включён',
  'addon.dev.mode': 'Режим разработчика', 'addon.dev.modeHint': 'Дополнения можно запускать прямо из папки, они перезапускаются при каждом сохранении. Разрешения действуют как обычно',
  'addon.dev.new': 'Новое дополнение…', 'addon.dev.newHint': 'Создаст папку с рабочим примером и подсказками для редактора', 'addon.dev.newName': 'Название дополнения', 'addon.dev.next': 'Далее',
  'addon.dev.newFolder': 'Папка для дополнения', 'addon.dev.newFolderHint': 'Полный путь к новой или пустой папке', 'addon.dev.create': 'Создать',
  'addon.dev.link': 'Запустить из папки…', 'addon.dev.linkRowHint': 'Папка, где лежит hexaddon.json', 'addon.dev.linkTitle': 'Папка дополнения', 'addon.dev.linkHint': 'Папка, где лежит hexaddon.json. В Проводнике: «Копировать как путь».', 'addon.dev.linkOk': 'Запустить',
  'addon.dev.mine': 'Из папок', 'addon.dev.from': 'Из папки {p}', 'addon.dev.folder': 'Папка', 'addon.dev.linked': '«{n}» подключено. Разрешите доступ, и оно заработает',
  'addon.dev.log': 'Журнал', 'addon.dev.logEmpty': 'Пока пусто', 'addon.dev.logEmptyHint': 'Здесь появятся ошибки и всё, что пишет hex.log', 'addon.dev.logClear': 'Очистить журнал',
  'addon.dev.lv.debug': 'отладка', 'addon.dev.lv.info': 'сообщение', 'addon.dev.lv.warn': 'внимание', 'addon.dev.lv.error': 'ошибка',
  'addon.dev.check': 'Проверить', 'addon.dev.checking': 'Проверяю…', 'addon.dev.checkOk': 'Всё в порядке.', 'addon.dev.checkWarn': 'Дополнение установится, но есть замечания.', 'addon.dev.checkBad': 'В таком виде дополнение не установится.', 'addon.dev.checkAgain': 'Проверить ещё раз',
  'addon.dev.reload': 'Перезапустить', 'addon.dev.reloaded': '«{n}» перезапущено', 'addon.dev.reloadedPerms': '«{n}» просит новые разрешения', 'addon.dev.reloadFail': '«{n}» не обновлено: {e}',
  'addon.dev.pack': 'Собрать файл .hexaddon', 'addon.dev.unlink': 'Убрать из Hex', 'addon.dev.unlinkAsk': 'Ваша папка останется. Убрать «{n}»?', 'addon.dev.fail': 'Не получилось: {e}',
  'addon.exe.none': 'Без папки дополнение ничего не запустит', 'addon.exe.rootHint': 'Нажмите, чтобы убрать',
  'addon.exe.addTitle': 'Папка с программами', 'addon.exe.bad': 'Эта папка не подходит. Нужна папка с программами, а не целый диск, не вся домашняя папка и не папка системы',
  'cp.row': 'Версии игры', 'cp.rowHint': 'Из какого магазина запускать', 'cp.title': 'Версии игры', 'cp.intro': 'Кнопка «Играть» запускает отмеченную версию',
  'cp.installed': 'Установлена', 'cp.notInstalled': 'Не установлена', 'cp.viaHex': '{t} через Hex', 'cp.instead': 'пока запускается версия {store}',
  'cp.set': 'Теперь запускается версия {store}', 'cp.setLater': 'Версия {store} будет запускаться, когда вы её установите', 'cp.auto': 'Выбирать автоматически', 'cp.autoSet': 'Hex снова выбирает версию сам',
  'cp.once': 'Запустить эту версию один раз', 'cp.install': 'Установить эту версию', 'cp.separate': 'Показать отдельной игрой', 'cp.separated': '«{t}» теперь отдельная игра',
  'cp.join': 'Объединить с другой игрой…', 'cp.joinHint': 'Если это одна игра под разными названиями', 'cp.joinTitle': 'Объединить игры', 'cp.joinIntro': 'Выберите вторую игру. Время, статус и коллекции сохранятся',
  'cp.noSimilar': 'Игр с похожим названием нет', 'cp.none': 'По запросу «{q}» ничего не нашлось', 'cp.findRow': 'Найти по названию', 'cp.findTitle': 'Найти игру', 'cp.findHint': 'Название игры из вашей библиотеки', 'cp.find': 'Найти',
  'cp.joinAsk': 'Объединить «{a}» и «{b}»?', 'cp.joinDo': 'Объединить', 'cp.joined': 'Теперь это одна игра', 'cp.loadFail': 'Не удалось загрузить список версий',
  // game saves (views/saves.js)
  'sv.title': 'Сохранения', 'sv.kb': 'КБ', 'u.file': 'файл|файла|файлов',
  'sv.today': 'Сегодня, {time}', 'sv.yesterday': 'Вчера, {time}', 'sv.searching': 'Ищу сохранения...', 'sv.loadFail': 'Не удалось найти сохранения',
  'sv.now': 'Создать копию', 'sv.last': 'Последняя: {when}', 'sv.never': 'Копий пока нет', 'sv.copying': 'Копирую...', 'sv.restoring': 'Восстанавливаю...',
  'sv.auto': 'Копировать после игры', 'sv.autoHint': 'Hex сделает копию сам, когда вы выйдете из игры', 'sv.autoFail': 'В прошлый раз не вышло. {why}',
  'sv.where': 'Где лежат сохранения', 'sv.folder': 'Папка сохранений {n}', 'sv.by.steam': 'папка Steam Cloud', 'sv.by.user': 'указана вами', 'sv.noFiles': 'Файлов пока нет', 'sv.excluded': 'Не копируется',
  'sv.none': 'Сохранения не нашлись', 'sv.noneHint': 'Если знаете, где они лежат, укажите папку',
  'sv.add': 'Указать папку', 'sv.addHint': 'Если сохранения лежат в другом месте', 'sv.pickTitle': 'Папка с сохранениями игры', 'sv.added': 'Папка добавлена',
  'sv.open': 'Открыть папку', 'sv.exclude': 'Не копировать', 'sv.include': 'Копировать', 'sv.forget': 'Убрать из списка',
  'sv.registry': 'Часть сохранений эта игра держит в реестре Windows. Их Hex не копирует.',
  'sv.regOnly': 'Hex не может копировать эти сохранения', 'sv.regOnlyHint': 'Они в реестре Windows. Если часть лежит в файлах, укажите их папку',
  'sv.copies': 'Копии', 'sv.k.manual': 'Вручную', 'sv.k.auto': 'После игры', 'sv.k.safety': 'Перед восстановлением',
  'sv.cloud': 'Сохранения этой игры синхронизирует {name}. После восстановления облако может вернуть свою версию: если игра или лаунчер спросит, выберите файлы на этом компьютере.',
  'sv.cloudMaybe': 'Если {name} синхронизирует сохранения этой игры, после восстановления облако может вернуть свою версию.',
  'sv.keep': 'Сколько копий сохранений хранить', 'sv.keepHint': 'Для каждой игры: столько ручных и столько автоматических. Старые удаляются', 'sv.openCopies': 'Открыть папку копий',
  'sv.restore': 'Восстановить', 'sv.restoreAsk': 'Нынешние сохранения останутся в копиях. Вернуть: {when}?', 'sv.cloudAsk': '{name} может потом вернуть свою версию.', 'sv.restoreYes': 'Восстановить',
  'sv.restored': 'Сохранения восстановлены. Прежние лежат в списке копий', 'sv.restoredNew': 'Сохранения восстановлены',
  'sv.delete': 'Удалить копию', 'sv.deleteAsk': 'Удалить копию навсегда: {when}?', 'sv.deleteYes': 'Удалить',
  'sv.largeAsk': 'Сохранения занимают {size}. Копировать?', 'sv.largeYes': 'Копировать', 'sv.done': 'Копия готова: {what}', 'sv.unchanged': 'С прошлой копии ничего не изменилось',
  'sv.interrupted': 'Прошлое восстановление прервалось, и отменить его пока не вышло. Закройте игру и откройте этот экран снова. Прежние сохранения целы, они в списке копий.',
  'sv.e.broad': 'Это слишком общая папка. Выберите папку именно этой игры', 'sv.e.path': 'Эту папку нельзя использовать', 'sv.e.network': 'Сетевые папки не поддерживаются', 'sv.e.link': 'Папка стала ссылкой на другое место, поэтому Hex её не трогает',
  'sv.e.empty': 'Файлов сохранений нет', 'sv.e.locked': 'Файлы заняты другой программой. Закройте игру и попробуйте снова', 'sv.e.full': 'Не хватает места на диске', 'sv.e.toobig': 'Папка слишком большая для сохранений',
  'sv.e.changed': 'Файлы менялись во время копирования. Попробуйте ещё раз', 'sv.e.damaged': 'Эта копия повреждена, восстановить её нельзя', 'sv.e.running': 'Сначала закройте игру', 'sv.e.unfinished': 'Восстановление прервалось. Закройте игру и откройте этот экран снова',
  'sv.e.busy': 'Hex ещё работает с сохранениями', 'sv.e.io': 'Не вышло прочитать или записать файлы',
  'set.d.saves': 'Копировать сохранения после игры', 'set.d.savesHint': 'Для всех игр. Для одной игры: «Управление игрой», «Сохранения»',
  'mg.addons': 'Дополнения Hex',

  // system menu (js/parts/couch.js)
  'couch.title': 'Звук и питание', 'hint.system': 'Звук и питание', 'hint.mute': 'Звук вкл/выкл', 'couch.volume': 'Громкость', 'couch.muted': 'Без звука', 'couch.output': 'Куда выводить звук',
  'couch.sleep': 'Спящий режим', 'couch.restart': 'Перезагрузить', 'couch.shutdown': 'Выключить', 'couch.exit': 'Выйти из Hex Launcher',
  'couch.ask.sleep': 'Перевести компьютер в спящий режим?', 'couch.ask.restart': 'Перезагрузить компьютер?', 'couch.ask.shutdown': 'Выключить компьютер?', 'couch.ask.exit': 'Выйти из Hex Launcher?',
  'couch.game': 'Сейчас запущена игра: {g}.', 'couch.gameUnknown': 'Сейчас запущена игра.', 'couch.gameLost': 'Несохранённый прогресс пропадёт.', 'couch.gameSleep': 'Сетевая игра прервётся.',
  'couch.net.wifi': 'Wi‑Fi', 'couch.net.wired': 'Кабель', 'couch.net.other': 'Сеть есть', 'couch.net.local': 'Без интернета', 'couch.net.offline': 'Нет сети',
  'couch.charging': 'заряжается', 'couch.level.empty': 'почти разряжен', 'couch.level.low': 'низкий заряд', 'couch.level.medium': 'средний заряд', 'couch.level.full': 'заряжен',
  'couch.soundFail': 'Не удалось изменить громкость', 'couch.outputFail': 'Не удалось переключить вывод звука', 'couch.powerFail': 'Система не выполнила команду',
};

const en = {
  'top.search': 'Search', 'top.fullscreen': 'Full screen', 'top.window': 'Windowed',
  'win.min': 'Minimise', 'win.max': 'Maximise', 'win.restore': 'Restore', 'win.close': 'Close',
  'home.games': 'Games', 'tile.library': 'Library', 'home.libraryTitle': 'Game Library', 'home.libLine': '{n} {w} · open the library',
  'home.openApp': 'Open {app}', 'home.more': 'More',
  'home.empty': 'No games found yet', 'home.emptyHint': 'Games from the launchers on this computer show up here by themselves. If there is no launcher yet, Hex helps you install one',
  'play.quit': 'Quit game', 'quit.ask': 'The game is not closing. Force close it?', 'quit.force': 'Force close',
  'toast.quitNothing': 'The game seems to be closed already', 'toast.quitFail': 'Could not close the game', 'toast.quitStill': 'The game is still running',
  'fmt.unknown': 'Unknown', 'size.approx': '≈ {s}',
  'det.loading': 'Loading game data...', 'det.noData': 'No data for this game', 'det.fail': 'Could not load game data',
  'det.noDataHint': 'That does not matter for playing: the game starts as usual',
  'det.about': 'About', 'det.family': 'from your family', 'det.srcWiki': 'Source: Wikipedia and Wikidata (CC BY-SA)', 'det.srcRiot': 'Source: the official Riot Games site', 'det.srcEpic': 'Source: the Epic Games Store', 'det.srcGog': 'Source: the GOG catalog', 'det.enOnlyStore': 'This description is English only in the store', 'det.enOnlyWiki': 'There is no article in this language: the text is from the English Wikipedia', 'det.enOnly': 'This description is English only in Steam', 'det.full': 'Show full text', 'det.short': 'Collapse', 'det.developer': 'Developer', 'det.publisher': 'Publisher',
  'det.release': 'Release date', 'det.genres': 'Genres', 'det.trailers': 'Trailers', 'det.screens': 'Screenshots', 'det.shotN': 'Screenshot {i} of {n}', 'det.reviews': 'Reviews',
  'det.score.1': 'Overwhelmingly Negative', 'det.score.2': 'Very Negative', 'det.score.3': 'Negative', 'det.score.4': 'Mostly Negative', 'det.score.5': 'Mixed', 'det.score.6': 'Mostly Positive', 'det.score.7': 'Positive', 'det.score.8': 'Very Positive', 'det.score.9': 'Overwhelmingly Positive',
  'det.positive': '{p}% positive', 'det.total': '{n} in total', 'det.hours': '{h} h played', 'det.up': 'Recommended', 'det.down': 'Not recommended',
  'det.mute': 'Unmute', 'det.unmute': 'Mute', 'det.volume': 'Volume', 'det.close': 'Close', 'det.play': 'Play', 'det.pause': 'Pause', 'det.openInBrowser': 'Open in browser', 'det.noPlay': 'The built-in player could not play this trailer.',
  'det.hint': 'Down: details',
  'play.play': 'Play', 'play.install': 'Install', 'play.launching': 'Launching...', 'play.running': 'In game', 'play.closing': 'Closing...', 'play.closeAsk': 'Close "{t}" and start this game?', 'play.closeDo': 'Close and play', 'play.closeNot': 'Play without closing', 'play.waitFor': 'Opening {app}...', 'play.stuck': 'Not starting?', 'launch.openApp': 'Open {app}', 'launch.stopWaiting': 'Stop waiting', 'launch.close': 'Close', 'err.retry': 'Try again', 'err.getApp': 'Get {app}', 'launch.failTitle': 'Could not start "{t}"', 'launch.stuckTitle': 'The game did not start', 'launch.never': '"{t}" did not start',
  'launch.why.launcher': 'The launcher of this game is not installed', 'launch.why.saves': 'Saves are being restored: wait a minute', 'launch.why.unknown': 'Hex does not know how to start it: open the game in its launcher', 'launch.why.file': 'The game file was not found: the drive is not connected or the game was removed', 'launch.why.denied': 'Windows did not allow the start',
  'stage.label': 'Starting "{t}"', 'stage.needsYou': '{app} needs you: its window is open', 'stage.welcome': 'Welcome back · {time} played',
  'stage.preGame': 'Press Play in the game\'s launcher', 'stage.preSteam': 'Confirm the launch in Steam\'s window', 'stage.prePlay': 'Press Play in {app}',
  'info.time': 'Time played', 'info.timeHex': 'Played via Hex', 'info.timeIn': 'Time in {s}', 'info.timePlaynite': 'Playnite and Hex', 'info.last': 'Last played', 'info.size': 'Size', 'info.mac': 'On Mac', 'mac.native': 'Native', 'mac.crossover': 'Via CrossOver', 'mac.maybe': 'With issues', 'mac.no': "Won't run", 'info.launcher': 'Launcher', 'info.hltb': 'To beat', 'page.friendsIn': 'Playing now: {names}',
  'info.notInstalled': 'Not installed', 'info.details': 'Details',
  'fmt.never': 'Never played', 'fmt.neverLaunched': 'Not launched yet', 'fmt.justNow': 'Just now', 'fmt.minAgo': '{n} min ago',
  'fmt.min': '{n} min', 'fmt.hm': '{h} h {m} min', 'fmt.h': '{h} h', 'fmt.yesterday': 'Yesterday',
  'fmt.hoursAgo': '{n} {w} ago', 'fmt.daysAgo': '{n} {w} ago', 'fmt.monthsAgo': '{n} {w} ago', 'fmt.yearsAgo': '{n} {w} ago',
  'u.hour': 'hour|hours|hours', 'u.day': 'day|days|days', 'u.month': 'month|months|months', 'u.year': 'year|years|years', 'u.game': 'game|games|games', 'u.country': 'country|countries|countries',
  'size.gb': 'GB', 'size.mb': 'MB',
  'menu.page': 'Game page', 'menu.fav': 'Add to favourites', 'menu.unfav': 'Remove from favourites', 'menu.folder': 'Open game folder',
  'menu.hide': 'Hide from library', 'menu.show': 'Show in library', 'menu.openApp': 'Open {app}',
  'lib.title': 'Game Library', 'lib.installed': 'Installed', 'lib.all': 'All owned', 'lib.favorites': 'Favourites',
  'lib.allLaunchers': 'All',
  'sort.recent': 'Recent', 'sort.name': 'By name', 'sort.time': 'By time played', 'sort.size': 'By size',
  'lib.emptyHidden': 'No hidden games', 'lib.emptyHiddenHint': 'You can hide a game in its menu',
  'lib.emptyInstalled': 'No installed games yet', 'lib.emptyAll': 'No games found', 'lib.emptyFav': 'No favourites yet',
  'lib.notInstalled': 'Not installed',
  'lib.hidden': 'Hidden', 'lib.reset': 'Reset filters',
  'lib.emptyFiltered': 'Nothing matches the filters', 'lib.emptyFilteredHint': 'Reset the filters or switch the tab',
  'lib.emptyFavHint': 'You can add a game to favourites in its menu', 'lib.emptyInstalledHint': 'Games you own but have not installed are under "All owned"',
  'lib.emptyScanHint': 'If games should be here, look for them again', 'lib.showAll': 'Show all games',
  'lf.title': 'Filters and order', 'lf.sort': 'Order', 'lf.hint': 'Genres are not known for every game yet. Hex finds out the rest by itself.',
  'u.gameSee': 'game|games|games', 'sheet.showN': 'Show {n}', 'sheet.showNone': 'No matching games',
  'sel.start': 'Select several', 'sel.n': 'Selected: {n}', 'sel.pick': 'Mark the games', 'sel.all': 'Select all', 'sel.clear': 'Clear selection', 'sel.none': 'Mark at least one game first', 'sel.addon': 'This tile comes from an add-on and cannot be marked',
  'sel.coll': 'Collections…', 'sel.collTitle': 'Add to a collection', 'sel.status': 'Status…', 'sel.undo': 'Undo', 'sel.undone': 'Undone: {n}', 'sel.undoFail': 'Can no longer be undone',
  'sel.didAdd': '"{c}": {n} added', 'sel.didDel': '"{c}": {n} removed', 'sel.didStatus': '{s}: {n}', 'sel.didNoStatus': 'Status cleared: {n}', 'sel.didFav': 'Added to favourites: {n}', 'sel.didUnfav': 'Removed from favourites: {n}', 'sel.didHide': 'Hidden: {n}', 'sel.didShow': 'Back in the library: {n}',
  'hint.mark': 'Mark', 'hint.actions': 'Actions', 'hint.undo': 'Undo',
  'lf.ttb': 'Time to beat', 'lf.anyN': 'Any', 'lf.anyI': 'Any', 'lf.played': 'Last played', 'lf.size': 'Size on disk', 'lf.installed': 'Installed', 'lf.instYes': 'Installed', 'lf.instNo': 'Not installed', 'lf.favOnly': 'Favourites only',
  'lf.never': 'Never', 'lf.month': 'In the last month', 'lf.halfYear': 'Over half a year ago', 'lf.within': 'In the last {n} days', 'lf.notFor': 'Over {n} days ago',
  'r.to': 'up to {n} {u}', 'r.from': 'from {n} {u}', 'r.span': '{a}–{b} {u}', 'r.hours': 'h', 'st.open': 'Unfinished', 'set.h.smart': 'Smart collection',
  'sc.save': 'Save as a collection…', 'sc.nothing': 'Choose some filters first', 'sc.saved': 'Collection "{c}" is saved and will keep itself up to date', 'sc.changed': 'Conditions of "{c}" are saved',
  'sc.taken': 'There is already a collection with this name', 'sc.tooMany': 'Too many collections: delete the ones you do not need', 'sc.newer': 'The collections were saved by a newer version of Hex Launcher',
  'sc.rename': 'Rename', 'sc.change': 'Change conditions…', 'sc.delete': 'Delete…', 'sc.edit': 'Change "{c}"…', 'sc.all': 'Collections…',
  'sc.hint': 'Games come and go here on their own.', 'sc.partly': 'Some conditions come from a newer version: they do nothing here but are kept.',
  'lf.genre': 'Genre', 'lf.status': 'Status', 'lf.collection': 'Collection', 'lf.text': 'Title', 'lf.textAsk': 'Part of the title', 'lf.any': 'Any', 'lf.anyF': 'Any', 'lf.unset': 'Not set',
  'st.playing': 'Playing', 'st.done': 'Completed', 'st.planned': 'Planned', 'st.dropped': 'Dropped', 'st.none': 'No status',
  'menu.status': 'Status', 'menu.collections': 'Collections',
  'coll.new': 'New collection...', 'coll.newTitle': 'New collection', 'coll.newHint': 'A short name, for example "Co-op"', 'coll.placeholder': 'Name', 'coll.create': 'Create',
  'coll.delete': 'Delete a collection...', 'coll.deleteTitle': 'Which one?', 'coll.deleteAsk': 'The games stay. Delete the collection "{c}"?', 'coll.deleteDo': 'Delete',
  'toast.status': '"{t}": {s}', 'toast.statusOff': '"{t}": status cleared', 'toast.collAdd': '"{t}" added to "{c}"', 'toast.collDel': '"{t}" removed from "{c}"',
  'toast.collNew': 'Collection "{c}" created', 'toast.collRemoved': 'Collection "{c}" deleted', 'toast.collFail': 'Could not change the collection',
  'hr.title': 'Home rows', 'hr.up': 'Back up',
  'set.cat.home': 'Home', 'set.cat.homeHint': 'Which rows to show and in what order',
  'set.h.pins': 'Pinned games', 'set.h.noPins': 'To pin a game to the front of Home, open its "…" menu.', 'set.h.rows': 'Rows under the games',
  'set.h.intro': 'These rows open with Down from the {l} tile. Change their order with the "{b}" button or the mouse.',
  'set.h.resetRows': 'Reset the rows', 'set.h.resetAll': 'Reset the rows and unpin all games', 'set.h.preview': 'How Home will look', 'set.h.fromAddon': 'Add-on',
  'menu.pin': 'Pin to Home', 'menu.unpin': 'Unpin from Home', 'menu.pinMove': 'Move on Home', 'home.pinned': 'Pinned to the front of Home', 'home.pinsFull': 'You can pin up to {n} games',
  'home.moving': 'Move left and right, Enter or A when done', 'hint.rows': 'Rows', 'hint.games': 'To games', 'hint.done': 'Done',
  'set.h.col': 'Collection', 'set.h.empty': 'Nothing here yet',
  'set.h.noRows': 'Your collections and add-on rows will appear here. To make a collection, open a game\'s menu and choose "Status and collections".', 'set.h.reset': 'Restore the default rows and order', 'set.h.move': 'Move',
  'search.placeholder': 'Games, settings, actions', 'search.recent': 'Recent games', 'search.none': 'Nothing found', 'search.noneChild': 'Check the spelling', 'search.noneOffline': 'No network, so the store was not searched',
  'set.title': 'Settings', 'set.loadFail': 'Could not load the data of this page.', 'set.partFail': 'Could not load',
  'set.p.addonThemes': 'Add-on themes', 'set.p.wallList': 'List of wallpapers', 'set.l.scanFail': 'Could not look for launchers. Try again',
  'sync.lost': 'Could not read the state of the sync. The sync itself is not affected.', 'sg.lost': 'Could not read the state of the transfer. The transfer itself is not affected.',
  'dl.lost': 'Could not read the list of downloads', 'dl.lostHint': 'The downloads themselves are not affected', 'dl.old': 'Could not update the list: showing what is known.', 'set.n.fail': 'Could not load the notifications.', 'set.back': 'Back',
  'set.cat.pictures': 'Look', 'set.cat.language': 'Language',
  'set.cat.quit': 'Exit Hex Launcher',
  'set.cat.picturesHint': 'Theme, wallpaper, home, menu sounds',
  'set.l.games': '{n} {w}', 'set.l.noGames': 'No games',
  'set.l.tp': 'Third-party launchers', 'tp.count': '{n} {w}', 'u.launcher': 'launcher|launchers|launchers', 'tp.last': 'Used last', 'tp.def': 'Starts by default', 'tp.open': 'Open', 'tp.pick': 'Start {g} with', 'tp.change': 'Choose launcher', 'tp.gone': '{g}: the launcher was not found on this computer', 'tp.needsJava': 'Requires Java', 'tp.needJava': '{g} needs Java. Install it and the launcher will start', 'src.thirdparty': 'Third-party launchers', 'src.thirdpartyShort': 'Third-party',
  'set.l.report': 'Copy the game detection report', 'set.l.reportDone': 'Report copied: send it to the developer', 'set.l.reportFail': 'Could not copy the report', 'set.l.none': 'No launchers found. Add the first one or look again.',
  'set.p.ai': 'Enhance pictures', 'set.p.aiHint': 'Makes backgrounds sharper. Needs a fairly recent graphics card',
  'set.p.busy': 'Downloading: {p}%',
  'set.lang.auto': 'Same as Windows', 'set.lang.note': 'The interface reloads after you choose.',
  'set.w.fullscreen': 'Full screen',
  'set.w.autostart': 'Start with Windows',
  'set.w.motion': 'Reduce motion',
  'set.lib.scanning': 'Scanning...',
  'toast.installOpen': 'Opening the installer for "{t}"', 'toast.installLauncher': 'The launcher is open: install "{t}" from there', 'toast.installFail': 'Could not open the installer for "{t}"',
  'toast.launcherFail': 'Could not open {app}', 'toast.folderFail': 'The game folder is not available', 'toast.favFail': 'Could not change favourites',
  'toast.hidden': '"{t}" hidden. To bring it back: library, Hidden tab', 'toast.unhidden': '"{t}" is visible again',
  'toast.fav': '"{t}" added to favourites', 'toast.unfav': '"{t}" removed from favourites',
  'notice.undone': 'Restoring a backup was interrupted. The previous data is back', 'notice.undoLost': 'Restoring a backup was interrupted, and some data may be lost. Restore the backup again',
  'notice.settings.restored': 'The settings were damaged. The previous ones are back, without the latest changes', 'notice.settings.reset': 'The settings were damaged and reset. If you have a backup, restore them from it',
  'notice.library.restored': 'The library data was damaged. The previous data is back, without the latest changes', 'notice.library.reset': 'The library data was damaged and reset. If you have a backup, restore it from there',
  'notice.library.mended': 'Some of the library data was damaged and left out. Everything else is there',
  'toast.refreshed': 'Library updated', 'toast.upToDate': 'Up to date', 'toast.refreshFail': 'Could not refresh the library', 'toast.saveFail': 'That did not work. Try again',
  'toast.libSaveFail': 'Changes cannot be written to the disk: check the free space. They are kept while Hex Launcher is open', 'toast.libSaved': 'Library changes saved',
  'toast.compFail': 'The download failed. Check the internet and try again', 'fatal': 'The interface could not start:',
  'src.custom': 'My games', 'src.customShort': 'Mine', 'app.custom': 'the launcher',
  'wz.r.offline': 'No internet connection: pictures will be fetched later, once it is back.', 'wz.r.error': 'Not everything worked: {e}',
  'set.about': 'Hex Launcher {v}', 'set.sandboxOff': 'The window runs without the browser sandbox (a fallback for this run only). Restart the launcher; if it keeps happening, update WebView2 or run without administrator rights.', 'toast.autostartFail': 'Could not turn on autostart', 'set.p.noVulkan': 'This graphics card is not supported',
  'wz.skipAll': 'Skip setup', 'wz.next': 'Next', 'wz.back': 'Back', 'wz.skip': 'Skip', 'wz.step': 'Step {i} of {n}',
  'wz.w.title': 'Welcome', 'wz.w.text': 'Hex Launcher puts the games from all your launchers on one screen. Setup takes a minute and every step can be skipped.',
  'wz.w.lang': 'Interface language', 'wz.w.other': 'Other language',
  'wz.l.title': 'Your launchers', 'wz.l.text': 'Hex Launcher reads game lists and starts nothing without your command. You can sign in to your accounts on the next step, if you like.', 'wz.l.short': 'Hex Launcher reads game lists and starts nothing without your command. Switch off the ones you do not need.',
  'wz.l.scanning': 'Looking for launchers...',
  'wz.l.missing': 'Not found on this computer: {list}.', 'wz.l.none': 'No launchers found. Hex can install one and finds its games right away. A game without a launcher can be added by itself.',
  'wz.l.rescan': 'Look again', 'wz.l.report': 'Games missing? Copy the report', 'wz.l.off': 'Hidden',
  'wz.p.title': 'Import from Playnite', 'wz.p.text': 'Playnite is installed on this computer. If you used it, Hex Launcher can take over:',
  'wz.p.games': 'your list of games', 'wz.p.time': 'time played and last played dates', 'wz.p.covers': 'covers and backgrounds',
  'wz.p.safe': 'Playnite is not changed: its data is only read.', 'wz.p.do': 'Import', 'wz.p.busy': 'Importing...',
  'wz.p.done': 'Done: {n} games imported.', 'wz.p.fail': 'The import did not work.', 'wz.p.retry': 'Try again', 'wz.p.skip': 'Do not import',
  'wz.q.title': 'Picture quality', 'wz.q.text': 'Games are shown full screen, so pictures matter. Hex Launcher uses what is already on this computer and can fetch better ones.',
  'wz.q.steam': 'Download covers and backgrounds', 'wz.q.steamHint': 'The numbers and titles of your games go to Steam, the Microsoft Store and the PlayStation Store, without an account. The search by title can be turned off in Settings.',
  'wz.q.ai': 'Enhance pictures with a neural network', 'wz.q.aiHint': 'Downloads {mb} MB. Needs a fairly recent graphics card',
  'wz.q.busy': 'Downloading: {p}%', 'wz.q.ready': 'Installed. Backgrounds get sharper over time by themselves.', 'wz.q.cancel': 'Cancel', 'wz.q.retry': 'Try again',
  'wz.q.cancelled': 'Download cancelled.', 'wz.q.failed': 'The download failed.',
  'wz.win.title': 'How should Hex Launcher open?', 'wz.win.text': 'You can change this at any time: F11 toggles full screen.',
  'wz.win.full': 'Full screen', 'wz.win.fullHint': 'Like a console', 'wz.win.window': 'Window', 'wz.win.windowHint': 'Size and place are remembered',
  'wz.win.auto': 'Start with Windows', 'wz.win.autoHint': 'Opens after you sign in',
  'wz.r.title': 'Preparing your library', 'wz.r.text': 'No need to wait: everything carries on in the background.',
  'wz.r.scan': 'Looking for games', 'wz.r.scanned': 'Games', 'wz.r.arts': 'Pictures', 'wz.r.found': 'Games found: {n}',
  'wz.r.art': 'Fetching pictures', 'wz.r.artN': '{done} of {total} downloaded', 'wz.r.artOff': 'Picture download is switched off.',
  'wz.r.doneTitle': 'All set',
  'wz.s.games': 'Found', 'wz.s.accounts': 'Accounts', 'wz.s.noAccounts': 'none yet, sign in from Settings',
  'wz.r.doneText': 'Arrows and Enter, Esc to go back. To find a game, just start typing.', 'wz.r.donePad': 'Your gamepad is connected, its buttons are shown at the bottom of the screen.',
  'wz.r.open': 'Get started',
  'err.offline': 'No internet connection. Check your connection and try again.',
  'err.blocked': 'The server does not answer. An antivirus, firewall or the network may be blocking it.',
  'err.checksum': 'The file arrived damaged and was discarded. Please try again.',
  'err.disk': 'Not enough disk space, or the folder is not accessible.',
  'err.other': 'Something went wrong. Please try again.',
  // accounts
  'wz.a.title': 'Accounts', 'wz.a.text': 'Sign in to your stores to also see games you bought but have not installed. All optional.',
  'acc.privacy': 'You sign in on the store\'s own website. Hex Launcher never sees your password; it keeps only an access key, encrypted by Windows, on this PC.',
  'acc.none': 'The account list is not available right now.', 'acc.beta': 'beta',
  'acc.out': 'Not signed in', 'acc.noNeed': 'No sign-in needed', 'acc.signingIn': 'Waiting for sign-in in the store window...', 'acc.in': 'Signed in as {name}', 'acc.inN': 'Signed in as {name}, {n} {w}',
  'acc.syncing': 'Signed in as {name}, updating the list...', 'acc.expired': 'Sign in again', 'acc.expiredKeep': 'Games stay in the library',
  'acc.local': 'In the Steam client: {name}',
  'sw.title': 'Steam account', 'sw.row': 'Steam account', 'sw.rowHint': 'Switch without a password: Steam restarts with another account',
  'sw.only': 'Other accounts show up here once you have signed in to them in the Steam client', 'sw.needsPw': 'Steam will ask for the password', 'sw.already': 'Account {name} is already selected',
  'sw.switching': 'Switching Steam to {name}...', 'sw.done': 'Steam: account {name}', 'sw.donePlay': 'Steam: account {name}, starting the game', 'sw.login': 'Steam is waiting for {name} to sign in: enter the password in its own window',
  'sw.ask': 'This game is on account {name}. Switch and play?', 'sw.askHere': 'Play on this account',
  'sw.err.timeout': 'Steam did not close in time. Close it yourself and try again', 'sw.err.game': 'Close the game first: Steam cannot be restarted under it', 'sw.err.busy': 'A switch is already running',
  'sw.err.nosteam': 'Steam was not found', 'sw.err.start': 'Steam closed but did not start: start it yourself', 'sw.err.other': 'Could not switch the Steam account',
  'acc.signIn': 'Sign in', 'acc.signInAgain': 'Sign in again', 'acc.signOut': 'Sign out', 'acc.cancel': 'Cancel', 'acc.refresh': 'Refresh the list',
  'acc.openLauncher': 'Open launcher', 'acc.download': 'Install the launcher', 'acc.signOutOf': 'Sign out of {name}',
  'acc.err.timeout': 'Sign-in took too long and was stopped', 'acc.err.window': 'Could not open the sign-in window', 'acc.err.ea': 'EA did not return the game list (beta). Try again later',
  'acc.err.sync': 'Could not update the game list', 'acc.err.other': 'Could not sign in. Please try again',
  'acc.err.network': 'Cannot reach the store. The list will update later', 'acc.err.rate': 'The store asks to wait. Try again later',
  'acc.err.partial': 'The list came in only partly; the games already known were kept', 'acc.err.expired': 'The session ended, sign in again',
  'acc.err.signin': 'The store did not accept the sign-in. Please try again',
  'acc.err.locked': 'Sign-out is not finished: the session folder is in use. Close the store windows and try again',
  'toast.signedIn': 'Signed in to {name}', 'toast.signedOut': 'Signed out of {name}', 'toast.accFail': 'Could not sign out. Try again', 'toast.downloadFail': 'Could not open the download page',
  // store
  'tab.games': 'Games', 'tab.store': 'Store', 'tab.storeNew': '(something new)', 'top.sections': 'Sections', 'lib.source': 'Launcher',
  'store.wishlist': 'Wishlist', 'store.free': 'Free', 'store.deals': 'Deals',
  'store.emptyWish': 'Your wishlist is empty', 'store.emptyWishHint': 'Add a game from its store page: its discounts will show up here',
  'store.importSteam': 'Import from Steam', 'store.addSearch': 'Add via search', 'store.addGames': 'Add games',
  'store.importOk': 'Added from Steam: {n}', 'store.importNone': 'No new games in your Steam list', 'store.importPrivate': 'The Steam profile is private or the list is empty',
  'store.importNoSteam': 'Sign in to Steam in Settings to import the list', 'store.importFail': 'Could not get the Steam list',
  'store.claimEpic': 'Claim on Epic ↗', 'store.freeUntil': 'until {date}', 'store.freeFrom': 'from {date}', 'store.freeSoon': 'Free soon',
  'store.mystery': 'Mystery game', 'store.mysteryWait': 'Epic names this game when the giveaway starts', 'store.noFree': 'No free games right now', 'store.noDeals': 'No deals for your region',
  'store.owned': 'In library',
  'store.prices': 'Prices', 'store.comparing': 'Comparing prices...', 'store.moreOffers': 'More offers: {n}',
  'store.typeKey': 'key', 'store.typeGift': 'gift',
  'store.goodPrice': 'A good price right now', 'store.atLow': 'Lowest seen on Steam so far',
  'store.seenLow': 'Lowest Steam price Hex has seen: {price} ({date})',
  'store.priceLater': 'No price in your region', 'store.notReleased': 'Coming soon',
  'store.hiddenOffers': 'Doubtful offers hidden: {n}',
  'store.age': 'updated {n} {u} ago', 'store.ageNow': 'updated just now', 'au.min': 'min', 'au.h': 'h', 'au.d': 'd',
  'store.rates': '≈, CBR rate of {date}', 'store.sellerGood': '{p}% positive', 'store.regionsOf': 'region: {r}', 'store.regionUnknown': 'region not stated',
  'store.addWish': 'Add to wishlist', 'store.removeWish': 'Remove from wishlist',
  'store.offline': 'No connection: showing saved data', 'store.loading': 'Loading...', 'bk.listFail': 'Could not read the backup folder', 'store.pageFail': 'Could not load the game page',
  'store.free0': 'Free', 'store.discount': '-{n}%', 'store.lowNote': 'Low',
  'store.menu.open': 'Game page', 'store.menu.web': 'Open in the store ↗', 'store.menu.epic': 'Claim on Epic ↗',
  'store.openFail': 'Could not open the link', 'store.wishAdded': 'Added to the wishlist', 'store.wishRemoved': 'Removed from the wishlist',
  'search.guess': 'Perhaps you meant',
  'search.inLibrary': 'In your library', 'search.inStore': 'In the store', 'search.storeNone': 'Nothing in the store', 'search.storeLoading': 'Searching the store...',
  'set.shop.region': 'Store region', 'set.shop.currency': 'Show prices in', 'set.shop.currencyHint': 'Converted at the CBR rate, marked ≈', 'set.shop.curAuto': 'As in Steam ({cur})', 'set.shop.curOffline': 'Exchange rates have not loaded yet: no connection', 'set.shop.find': 'Search', 'set.shop.findHint': 'Name or code', 'set.shop.findNone': 'Nothing found. Search again',
  'set.shop.riskyHint': 'Sellers with few positive reviews, and accounts instead of keys, are not shown',
  // store catalog
  'store.catalog': 'Catalog', 'cat.topSellers': 'Top sellers', 'cat.new': 'New releases', 'cat.soon': 'Coming soon', 'cat.genres': 'Genres', 'cat.all': 'All',
  'cat.more': 'Show more', 'cat.loadingMore': 'Loading more...', 'cat.filters': 'Filters', 'cat.sortBy': 'Sort: {s}', 'cat.reset': 'Reset',
  'cat.sort.popular': 'Popular', 'cat.sort.new': 'Newest', 'cat.sort.discount': 'On sale', 'cat.sort.rating': 'Best rated',
  'cat.back': 'Back to picks',
  'cat.empty': 'Nothing found', 'cat.emptyHint': 'Remove some filters or pick another genre',
  'cat.offline': 'Cannot reach the store', 'cat.offlineHint': 'The catalog will appear when the connection is back. Saved pages open right away.', 'cat.retry': 'Try again',
  'cat.score': '{p}%', 'cat.ignoredNote': 'hidden from the catalog',
  'cat.sum.price': 'up to {price}', 'cat.sum.disc': '{n}%+ off', 'cat.sum.rating': 'rating {n}%+', 'cat.sum.free': 'free', 'cat.sum.pad': 'controller',
  'cat.sum.soon': 'coming soon', 'cat.sum.unreleased': 'incl. unreleased', 'cat.sum.hideOwned': 'no owned', 'cat.sum.showIgnored': 'incl. hidden',
  'cat.sum.more': '+{n}',
  'sheet.title': 'Filters', 'sheet.tags': 'Genres and tags', 'sheet.tagsAny': 'Any', 'sheet.tagsN': '{n} selected', 'sheet.price': 'Price', 'sheet.priceAny': 'Any',
  'sheet.priceTo': 'Up to {price}', 'sheet.discount': 'Discount', 'sheet.discAny': 'Any', 'sheet.discFrom': '{n}% or more', 'sheet.rating': 'Review score',
  'sheet.ratingAny': 'Any', 'sheet.ratingFrom': '{n}% or more', 'sheet.ru': 'Russian language', 'sheet.ruAny': 'Any', 'sheet.ruInterface': 'Interface',
  'sheet.ruVoice': 'Voice-over', 'sheet.ruSubs': 'Subtitles', 'sheet.deck': 'Steam Deck', 'sheet.deckAny': 'Any', 'sheet.deckPlayable': 'Playable or better',
  'sheet.deckVerified': 'Verified', 'sheet.free': 'Free to play only', 'sheet.pad': 'Full controller support',
  'sheet.hideOwned': 'Hide games in my library', 'sheet.hideIgnored': 'Hide "not interested"', 'sheet.show': 'Show', 'sheet.reset': 'Reset all',
  'sheet.release': 'Release', 'sheet.relReleased': 'Released', 'sheet.relSoon': 'Coming soon', 'sheet.relAny': 'Any',
  'sheet.on': 'Yes', 'sheet.off': 'No', 'sheet.back': 'Done', 'sheet.tagsMax': 'Up to 5 tags', 'sheet.tagsHint': 'Chosen tags add up: a game must match all of them (up to 5).',
  'sheet.metaFail': 'The genre list did not load: the other filters work',
  'sheet.allTags': 'All tags…', 'sheet.allTagsTitle': 'All tags', 'sheet.tagFind': 'Find a tag', 'sheet.tagNone': 'No such tags',
  'store.menu.ignore': 'Not interested', 'store.menu.unignore': 'Show again', 'store.ignored': 'Hidden. You can bring it back in the catalog filters', 'store.unignored': 'Shown again',
  'sp.released': 'Released {date}', 'sp.soon': 'Coming soon', 'sp.noDate': 'Release date not announced', 'sp.soonOn': 'Out {date}', 'sp.noScore': 'No reviews yet', 'sp.liked': '{label}: {p}%',
  'sp.ru': 'Russian', 'sp.ruNone': 'No Russian', 'sp.ruI': 'interface', 'sp.ruV': 'voice-over', 'sp.ruS': 'subtitles',
  'rel.dlc': 'DLC', 'rel.demo': 'Demo', 'rel.similar': 'Similar games', 'rel.dev': 'More from {who}', 'rel.loading': 'Looking for DLC and similar games...', 'rel.none': 'No DLC or similar games found',
  'rel.fail': 'Could not load: showing what is there', 'sp.hint': 'Down: details',
  // store extras (0.3)
  'store.importLink': 'Import by link', 'store.importLinkTitle': 'Import a wishlist by link', 'store.importLinkHint': 'Paste a Steam profile link, a SteamID or the name from the profile address. The list must be public. No sign-in needed.', 'store.importDo': 'Import',
  'store.importBadLink': 'Could not recognise that profile: check the link',
  'ask.ok': 'Done', 'ask.cancel': 'Cancel', 'pick.here': 'Choose this folder', 'pick.up': 'One folder up',
  'store.targetTitle': 'Target price', 'store.targetNone': 'Not set', 'store.targetSet0': 'Target price…', 'store.targetNote': 'Target price: {price}',
  'store.targetCut': '{price}  (−{n}%)', 'store.targetClear': 'Remove the target price', 'store.targetNoPrice': 'The game has no price yet, so there is nothing to wait for',
  'store.targetSet': 'I will tell you when the price is {price} or lower', 'store.targetCleared': 'Target price removed', 'store.targetReached': 'Target price reached', 'store.targetHint': 'You get a notification when the game drops to it',
  'store.targetHit': '{title}: {price}, target price reached',
  'store.history': 'Price history', 'store.histLow': 'Low: {price}', 'store.histHigh': 'High: {price}',
  'store.dsort.discount': 'Discount', 'store.dsort.price': 'Price', 'store.dsort.ending': 'Ending soon', 'store.dmin': 'Discount from {n}%', 'store.dminAny': 'Any discount', 'store.dealsNone': 'No discounts that big right now',
  'store.freeWeek': 'Free this week', 'store.freeWeekNone': 'No free game right now, the next one is coming soon', 'store.freeForever': 'Free forever', 'store.offlineHint': 'Check the connection and try again', 'store.retrying': 'Refreshing...',
  'cat.recent': 'Recently viewed', 'cat.src.gog': 'GOG: popular', 'cat.src.epic': 'Epic: on sale',
  'sale.title': 'Upcoming sales', 'sale.from': 'from {date}', 'sale.until': 'on until {date}',
  'sale.steam': 'Steam', 'sale.epic': 'Epic', 'sale.gog': 'GOG', 'sale.steamWinter': 'Steam Winter Sale', 'sale.epicHoliday': 'Epic Holiday Sale', 'sale.gogWinter': 'GOG Winter Sale',
  'sale.steamNextFest': 'Steam Next Fest', 'sale.steamSpring': 'Steam Spring Sale', 'sale.steamSummer': 'Steam Summer Sale',
  'sale.steamAutumn': 'Steam Autumn Sale',
  // shell and input (0.3): hint bar, exit dialog, on-screen keyboard, interface size
  'exit.title': 'Exit Hex?', 'exit.minimize': 'Minimise', 'exit.close': 'Exit',
  'hint.select': 'Select', 'hint.open': 'Open', 'hint.menu': 'Menu', 'hint.tabs': 'Tabs', 'hint.back': 'Back',
  'hint.filters': 'Filters', 'hint.close': 'Close', 'hint.cancel': 'Cancel', 'hint.change': 'Change', 'hint.apply': 'Apply',
  'osk.title': 'On-screen keyboard', 'osk.space': 'Space', 'osk.done': 'Done', 'osk.bksp': 'Backspace', 'osk.shift': 'Capital', 'osk.abcRu': 'АБВ', 'osk.abcEn': 'ABC',
  'osk.ime': 'For the characters of your language use a keyboard, or your phone ("Phone" in the settings).',
  'osk.hType': 'Type', 'osk.hDel': 'Delete', 'osk.hSpace': 'Space',
  'set.w.text.standard': 'Standard',
  'set.w.contrast': 'Clearer text', 'set.w.contrast.on': 'On', 'set.w.contrast.off': 'Off',
  'store.targetCustom': 'Custom price…', 'store.priceHint': 'A number in {cur}. I will tell you when the price drops to it or below.', 'store.priceOk': 'Set price', 'store.priceBad': 'Enter the price as a number',
  'store.histOne': 'Hex has watched this price since {date}: nothing to compare with yet', 'store.histGoal': 'Target price: {price}', 'store.histSpan': 'Seen by Hex: {from} – {to}',
  'store.usualPrice': 'The usual price', 'store.left': '{n} {u} left', 'store.ownedIn': 'Already on {store}', 'store.takeFree': 'Get it free ↗',
  'store.wishFree': '{title} from your wishlist is free now',
  'store.oneFailed': '{store} is not answering: showing saved data', 'store.dsort.best': 'Best for you',
  'store.why.target': 'Target price reached', 'store.why.wishlist': 'On your wishlist', 'store.why.low': 'Low', 'store.why.taste': 'Like your games',
  // system: notification centre, look, startup, data, profiles, display per game
  'top.notes': 'Notifications: {n}', 'exit.toTray': 'Close to tray', 'exit.quit': 'Exit Hex Launcher',
  'set.cat.notifications': 'Notifications',
  'set.cat.profiles': 'Who is playing', 'set.cat.profilesHint': 'Profiles and children',
  'set.n.toast': 'Windows notifications',
  'set.n.readAll': 'Mark all as read', 'set.n.clearAsk': 'Clear all notifications?', 'set.n.clearDo': 'Clear',
  'set.n.none': 'Nothing new yet', 'set.n.new': 'New', 'set.n.about': 'Here you see when a wishlist game reaches your price, a game is free, new games are found or an update is out.',
  'note.price': 'Price of "{title}" reached your target: {price}', 'note.free': 'Free now: {title}', 'note.found': 'New game found: {title}', 'note.foundMore': 'New games found: {title} and {n} more',
  'note.signin': '{p}: sign in again. Your games stay in the library', 'note.update': 'Hex Launcher update: {v}', 'note.updateHint': 'Checking the update...',
  'set.p.theme': 'Theme', 'set.p.accent': 'Highlight colour',
  'set.p.wall': 'Wallpaper', 'set.p.wallNone': 'From your games',
  'set.p.wallFolder': 'Open the wallpapers folder…', 'set.p.wallFolderHint': 'Put a picture there, then open this item again',
  'theme.dark': 'Dark', 'theme.graphite': 'Graphite', 'theme.black': 'Black',
  'accent.white': 'White', 'accent.silver': 'Silver', 'accent.grey': 'Grey',
  'set.w.tray': 'Keep running when closed', 'set.w.trayHint': 'The close button hides the window to the tray; quit from the icon menu',
  'set.w.bigPad': 'Big screen when a controller connects', 'set.w.bigPadHint': 'The window opens full screen, even from the tray',
  'set.cat.gamepad': 'Controller',
  'set.g.vib': 'Vibration', 'set.g.vibHint': 'Only in the menus of Hex',
  'set.g.v.off': 'Off', 'set.g.v.soft': 'Soft', 'set.g.v.normal': 'Normal', 'set.g.v.strong': 'Strong',
  'set.g.light': 'Controller light',
  'set.g.l.keep': 'Leave as is', 'set.g.l.dim': 'Dim white', 'set.g.l.off': 'Off',
  'set.g.none': 'No controller found', 'set.g.charging': 'charging',
  'set.vp.declined': 'Administrator permission is needed, the request was declined', 'set.vp.fail': 'Could not write the app list', 'exit.leaveMode': 'Exit big-screen mode',
  'set.d.empty': 'Empty', 'set.d.cleared': 'Temporary files deleted',
  'set.d.working': 'Working…',
  'bk.make': 'Create a backup', 'bk.makeHint': 'Library, pictures, wishlist and settings. No passwords or account sign-ins',
  'bk.made': 'Backup created', 'bk.makeFail': 'Could not create the backup',
  'bk.none': 'No backups yet. Put a file from another PC in the backup folder and it shows up here.',
  'bk.auto': 'Automatic, before a change', 'bk.shared': 'In the shared folder', 'bk.folder': 'Open the backup folder', 'bk.folderHint': 'Put a backup from another PC here, take yours from here', 'bk.folderFail': 'Could not open the folder. It is here: {dir}',
  'bk.reading': 'Reading the backup…', 'bk.from': 'Hex version: {v}', 'bk.profile': 'profile: {n}', 'bk.oldFile': 'Made by an old version of Hex', 'bk.kb': '{n} KB', 'bk.count': '{n} {w}', 'u.collection': 'collection|collections|collections',
  'bk.p.library': 'Library', 'bk.p.settings': 'Settings', 'bk.p.settingsHint': 'Replace the current ones. Wallpaper and autostart stay', 'bk.p.wishlist': 'Wishlist', 'bk.p.options': 'Launch and display options',
  'bk.fav': 'favourites: {n}', 'bk.status': 'with a status: {n}', 'bk.played': 'played: {t}', 'bk.custom': 'added by you: {n}', 'bk.customMissing': 'not on this PC: {n}', 'bk.looks': 'own name or pictures: {n}', 'bk.looksMissing': 'pictures not in the file: {n}',
  'bk.how': 'How to restore', 'bk.merge': 'Add to what is here', 'bk.replace': 'Make it like the backup',
  'bk.own': 'Your own games in this backup', 'bk.own.hint': 'These programs would be started as games. Restore only if you recognise them.', 'bk.own.noName': 'No name', 'bk.own.more': '… and {n} more characters',
  'bk.ef.games': 'games updated: {n}', 'bk.ef.colAdd': 'new collections: {n}', 'bk.ef.cusAdd': 'your games added: {n}', 'bk.ef.keeps': 'nothing is removed', 'bk.ef.lose': 'games losing marks or time: {n}', 'bk.ef.colDel': 'collections removed: {n}', 'bk.ef.cusDel': 'your games removed: {n}', 'bk.ef.wishDel': 'leaving the wishlist: {n}', 'bk.ef.same': 'nothing is lost',
  'bk.do': 'Restore', 'bk.doHint': 'A backup of what is here now is saved first', 'bk.askMerge': 'Add the data from the backup?', 'bk.askReplace': 'Replace the current data with the backup?', 'bk.done': 'Done, your data is restored',
  'bk.unknown': 'Some of the data comes from another version of Hex and is left alone.', 'bk.syncNote': 'Sync is on: the changes reach your other PCs too.',
  'set.cat.sync': 'Sync between PCs', 'sync.on': 'On', 'sync.off': 'Off',
  'sync.pick': 'A folder your PCs share', 'sync.other': 'Another folder…',
  'sync.folder': 'Folder',
  'sync.pcs': 'PCs with this folder', 'sync.here': 'This PC', 'sync.alone': 'No other PC yet. Turn sync on there and choose the same folder.',
  'sync.inUse': 'has a Hex library already',
  'sync.turnOn': 'The easiest way: turn on {name} in the system, then its folder shows up here by itself. Any other shared folder works too.',
  'sync.noCloud': 'Syncthing or Nextcloud are good for a shared folder: both are free and work on Windows, macOS and Linux. A network drive works too.',
  'sync.backups': 'Keep backups in this folder too',
  'sync.backupsHint': 'Every backup you make and one more each week, in case this disk fails',
  'sync.e.inHex': 'This is the folder of Hex itself. Choose another one', 'sync.e.otherProfile': 'Another profile already uses this folder. Choose another one',
  'bk.e.tooBig': 'The file is too large for a Hex backup', 'bk.e.damaged': 'The file is damaged or not fully copied. Nothing was changed', 'bk.e.notOurs': 'This is not a Hex Launcher backup', 'bk.e.newer': 'The backup was made by a newer Hex. Update the launcher', 'bk.e.unreadable': 'Could not open the file', 'bk.e.safety': 'Could not save a backup of the current data, so nothing was changed', 'bk.e.failed': 'It did not work. All your data is as it was',
  'bug.report': 'Report a bug', 'bug.rowHint': 'Your description and a report go to the developer. You see all of it first', 'bug.title': 'What happened?', 'bug.hint': 'Tell what you did and what went wrong. The next step shows everything that will be sent', 'bug.ph': 'For example: VALORANT does not start from the library', 'bug.next': 'Next', 'bug.check': 'This is what will be sent', 'bug.checkHint': 'Your text, the version, the system and the report. Game titles, folders, names and keys in the report are replaced. Nothing else is sent', 'bug.sendText': 'Send without the report', 'bug.back': 'Back to the text', 'bug.send': 'Send', 'bug.sending': 'Sending the report…', 'bug.sent': 'Report sent {id}. Thank you!', 'bug.fail': 'No connection to the server. The report is saved as a file', 'bug.tooMany': 'Too many reports in a row. Try again in an hour', 'set.d.diagDone': 'Diagnostics saved',
  'bk.note': 'The saves of the games themselves are not included.',
  'prof.main': 'Main', 'prof.intro': 'Each profile has its own favourites, statuses, wishlist and settings. Installed games and account sign-ins are shared by all profiles.',
  'prof.current': 'Active now', 'prof.add': 'Add a profile…', 'prof.addTitle': 'New profile', 'prof.addHint': 'A short name, for example "Anna"', 'prof.placeholder': 'Name', 'prof.create': 'Create',
  'prof.created': 'Profile created', 'prof.exists': 'A profile with this name exists',
  'prof.switch': 'Switch to it', 'prof.switchAsk': 'Hex restarts. Switch to the profile "{name}"?', 'prof.switchDo': 'Restart',
  'prof.deleteAsk': 'Delete the profile "{name}" and all its data?', 'prof.deleteDo': 'Delete',
  // disk space (views/storage.js, room.js)
  'dsk.title': 'Disk space',
  'dsk.counting': 'Measuring…', 'dsk.system': 'System drive',
  'dsk.free': '{s} free', 'dsk.games': 'Games {s}', 'dsk.total': '{s} in total', 'dsk.other': 'Other {s}', 'dsk.offline': 'Drive disconnected', 'dsk.noAnswer': 'Drive does not answer',
  'dsk.allGames': 'Installed games', 'dsk.gamesOn': 'Games on {d}', 'dsk.none': 'No installed games found', 'dsk.noneHere': 'No games on this drive', 'dsk.fail': 'Could not read the drives',
  'dsk.played': 'Last played: {w}', 'dsk.noDate': 'No play data', 'dsk.shared': 'in one folder with "{t}"', 'dsk.waiting': 'Waiting for {app} to remove it',
  'dsk.askFree': 'About {s} will be freed.', 'dsk.askShared': 'It shares a folder with "{t}", so little may be freed.',
  'dsk.openedApp': 'Opening {app}: uninstall "{t}" there', 'dsk.removing': 'Uninstalling "{t}"…', 'dsk.removed': '"{t}" was uninstalled', 'dsk.removedFree': '"{t}" was uninstalled. {d} has {s} free', 'dsk.isRunning': 'Close "{t}" first',
  'dsk.offlineHint': '"{t}": connect the drive to manage the game',
  'dsk.short': 'Low on space: {d} has {f} free, about {n} is needed.', 'dsk.fits': 'It fits on {d}', 'dsk.makeRoom': 'Free up space', 'dsk.installAnyway': 'Install anyway',
  // launch options, verify files, uninstall
  'menu.verify': 'Verify files', 'menu.uninstall': 'Uninstall',
  'lo.none': 'None', 'lo.auto': 'Leave as is',
  'lo.argsTitle': 'Launch arguments', 'lo.argsHint': 'Separated by spaces, for example: -windowed -novid', 'lo.save': 'Save',
  'lo.argsHintUri': 'This launcher starts the game through a link, so arguments only work together with a chosen executable.',
  'lo.exeTitle': 'Executable', 'lo.noExes': 'No suitable files in the game folder', 'lo.saved': 'Launch options saved', 'lo.fail': 'Could not save the launch options',
  'lo.loadFail': 'Could not read the launch options',
  'verify.steam': 'Steam is verifying the files of "{t}"', 'verify.page': 'Opened "{t}" in {app}: verify files is in the game menu', 'verify.fail': 'Could not start the file check',
  'uninstall.askFrom': 'Uninstall "{t}" from {d}?', 'uninstall.askGame': 'Uninstall "{t}"?',
  'uninstall.askIn': 'Uninstall "{t}" in {app}?', 'uninstall.askWin': 'Uninstall "{t}" in Windows settings?', 'uninstall.openWin': 'Open Windows settings', 'mg.uninstallIn': 'This is done in {app}',
  'uninstall.nextHex': 'The game files cannot be restored.', 'uninstall.nextSetup': 'The game\'s own uninstaller will open.', 'uninstall.nextWin': 'Press Uninstall there', 'uninstall.nextClient': '{app} will ask you to confirm.', 'uninstall.nextMenu': 'You will find it in the menu of the game',
  'uninstall.do': 'Uninstall', 'uninstall.client': '{app} will ask you to confirm: "{t}"',
  'uninstall.win': 'Opened "{t}" in Windows settings: press Uninstall there', 'mg.uninstallWin': 'This is done in Windows settings',
  'uninstall.page': 'Opened "{t}" in {app}: uninstall is in the game menu', 'uninstall.fail': 'Could not start the uninstall',
  // statistics
  'stats.title': 'Statistics', 'set.cat.stats': 'Statistics',
  'stats.today': 'Today', 'u.session': 'session|sessions|sessions', 'stats.sessions': '{n} {w}',
  'stats.perDay': 'By day, last 30 days',
  'stats.empty': 'Play your first game', 'stats.emptyHint': 'The time in the games you start from Hex Launcher shows up here', 'stats.tabOverview': 'Overview', 'stats.tabMonths': 'By month',
  'wp.title': 'What to play?', 'wp.time': 'Time', 'wp.time.any': 'as long as I like', 'wp.time.30': 'half an hour', 'wp.time.120': 'two hours', 'wp.time.240': 'all evening',
  'wp.mode': 'I want to', 'wp.mode.any': 'play anything', 'wp.mode.continue': 'continue something', 'wp.mode.new': 'start something new', 'wp.another': 'Another one', 'wp.putOff': 'Put off', 'wp.notInstalled': 'not installed',
  'wp.why.left': 'About {h} of the story left', 'wp.why.usual': 'You usually play about {n} at a time', 'wp.why.last': 'Last played: {when}', 'wp.why.played': '{h} played so far', 'wp.why.playedHex': '{h} played via Hex Launcher',
  'wp.why.playing': 'Marked as "Playing"', 'wp.why.story': 'The story takes about {h}', 'wp.why.planned': 'On your planned list', 'wp.why.like': '{g}, like {t}', 'wp.why.neverInst': 'Installed, never started', 'wp.why.never': 'Never started', 'wp.why.neverHex': 'Not started from Hex Launcher yet',
  'wp.fail': 'Could not pick games', 'wp.noLibrary': 'There are no games in the library yet', 'wp.allRefused': 'You have put off every game that fits', 'wp.showAgain': 'Show them again', 'wp.none.continue': 'No games in progress', 'wp.none.new': 'No unstarted games', 'wp.none.any': 'Nothing to pick from: everything is completed or dropped', 'wp.showAny': 'Show anything',
  'stats.tabHistory': 'History', 'hist.night': 'from midnight', 'hist.more': 'Earlier days are on the "By month" page', 'hist.game': 'Latest sessions', 'hist.viaHex': 'Total via Hex',
  'stats.prevMonth': 'Earlier month', 'stats.nextMonth': 'Later month',
  'stats.noMonth': '{m}: no games played', 'stats.loadFail': 'Could not load the statistics', 'stats.min': 'min', 'stats.none': 'not played',
  // custom games, pictures by title
  'cg.add': 'Add a game…', 'cg.pickTitle': 'Choose a game', 'cg.pickFilter': 'Games and shortcuts (*.exe, *.lnk, *.url)',
  'cg.added': 'Added: {title}', 'cg.artAsk': 'Pictures are looked up by title in Steam, the Microsoft Store and the PlayStation Store', 'cg.confirmAsk': 'Add a shortcut with arguments?\n\n{cmd}', 'cg.confirmAdd': 'Add', 'cg.exists': '"{title}" is already in the library', 'cg.addedMany': 'Games added: {n}', 'cg.fail': 'Could not add the game',
  'cg.err.missing': 'file not found', 'cg.err.kind': 'pick an .exe, a shortcut or a game link', 'cg.err.lnk': 'the shortcut has no program', 'cg.err.other': 'something went wrong',
  'cg.dropRejected': 'Drop an .exe, a shortcut or a game link', 'cg.artOffline': 'No connection: pictures will be found later',
  'cg.artNone': 'No pictures found. Pick them in "Manage game"', 'cg.saved': 'Saved', 'cg.removed': '"{title}" removed from the library', 'cg.running': 'The game is running',
  'cg.sec': 'Game in the library', 'cg.file': 'Launch file',
  'cg.remove': 'Remove from library', 'cg.removeHint': 'The game file is not deleted', 'cg.removeAsk': 'Remove "{title}" from the library?', 'cg.removeYes': 'Remove',
  // folder of games
  'fs.menu': 'Add a folder of games…', 'fs.title': 'Folder of games', 'fs.u.games': 'game|games',
  'fs.intro': 'Choose a folder with games that need no launcher, or with emulators. Hex finds them and shows a list; only the ticked ones are added', 'fs.pick': 'Choose a folder…', 'fs.pickTitle': 'Choose the folder with your games',
  'fs.mine': 'Your folders', 'fs.missing': 'The drive or folder is not available. Games already added stay in the library', 'fs.looked': 'Checked: {when}', 'fs.fresh': '{n} new', 'fs.again': 'Check again',
  'fs.forget': 'Forget this folder', 'fs.forgotten': 'Folder forgotten, its games stay in the library', 'fs.stop': 'Stop', 'fs.starting': 'Starting…', 'fs.progress': 'Folders checked: {done} of {total}',
  'fs.background': 'You can leave this screen: the search goes on and the list waits for you here',
  'fs.add': 'Add {n}', 'fs.adding': 'Adding…', 'fs.addHint': 'Only the ticked ones. Game files are not changed', 'fs.addNone': 'Add nothing', 'fs.addNoneHint': 'Remember the folder and stop offering these games',
  'fs.waits': 'Nothing is added yet, the list waits here',
  'fs.all': 'Tick all', 'fs.none': 'Untick all', 'fs.other': 'Another folder', 'fs.g.found': 'Found', 'fs.g.check': 'Check these', 'fs.g.before': 'Offered before',
  'fs.sure.medium': 'Likely', 'fs.sure.low': 'Not sure',
  'fs.why.several': 'several programs fit', 'fs.why.name': 'the program is not named like the folder', 'fs.why.launcher': 'only a launcher or a tool was found', 'fs.why.notGame': 'does not look like a game',
  'fs.why.args': 'starts with arguments', 'fs.why.loose': 'a single program',
  'fs.program': 'Program to start', 'fs.rename': 'Change the name', 'fs.otherFile': 'Another file…', 'fs.tick': 'Tick', 'fs.argsAsk': 'Tick a game with arguments?\n\n{cmd}',
  'fs.skipped': 'Not shown: {list}', 'fs.skip.launcher': 'from launchers: {n}', 'fs.skip.added': 'already added: {n}', 'fs.skip.installer': 'only an installer: {n}', 'fs.skip.links': 'links to other folders: {n}', 'fs.skip.unreadable': 'no access: {n}',
  'fs.cap.folders': 'Too many folders: the first 2000 were checked', 'fs.cap.rows': 'The first 500 games are shown. Add them and check the folder again', 'fs.cap.time': 'The search took too long and was stopped. Add what was found and check the folder again',
  'fs.nothing': 'No new games found here', 'fs.done': 'Added {n}. Pictures will appear shortly', 'fs.library': 'Open the library', 'fs.undo': 'Undo: remove {n}', 'fs.undoHint': 'From the library. Game files are not deleted', 'fs.undone': 'Removed {n}', 'fs.undoSome': 'Removed {n}. The running game stays',
  'fs.remembered': 'Folder remembered', 'fs.failed': 'Could not add: {title} ({n} in total)', 'fs.ready': 'Search finished: you can add {n}', 'fs.readyNone': 'Search finished: no new games',
  'fs.err.network': 'Network folders are not supported', 'fs.err.missing': 'The folder is not available. Connect the drive and try again', 'fs.err.file': 'This file does not fit: pick the .exe of the game', 'fs.err.other': 'That did not work. Try again',
  'note.folder': 'New game in your folder: {title}', 'note.folderMore': 'New games in your folder: {title} and {n} more',
  'ap.title': 'Game pictures', 'ap.searching': 'Searching…', 'ap.intro': 'Choose the game whose pictures to show', 'ap.none': 'Nothing found for "{q}"', 'ap.offline': 'No network. Try again later',
  'ap.other': 'Search another name', 'ap.searchTitle': 'Find pictures', 'ap.searchHint': 'The game name as it is on Steam', 'ap.search': 'Search', 'ap.clear': 'Remove Steam pictures',
  'ap.linked': 'Pictures found', 'ap.set': 'Pictures: {name}', 'ap.cleared': 'Pictures removed', 'ap.loadFail': 'Could not look for pictures',
  'hint.section': 'Section',
  // details screen extras
  'det.pcgw': 'Saves and settings (PCGamingWiki)', 'pcgw.saves': 'Save files', 'pcgw.cloud': 'Cloud saves', 'pcgw.hdr': 'HDR', 'pcgw.ultrawide': 'Ultrawide',
  'pcgw.controller': 'Controller', 'pcgw.yes': 'Yes', 'pcgw.no': 'No', 'pcgw.hackable': 'Only with tweaks', 'pcgw.limited': 'Partial', 'pcgw.full': 'Full support',
  'det.hltb': 'Time to beat (HowLongToBeat)', 'hltb.main': 'Story', 'hltb.plus': 'Story + extras', 'hltb.full': 'Completionist', 'hltb.hours': '{h} h',
  'det.myShots': 'My screenshots',
  // trophies (Steam achievements the PS5 way)
  'tro.title': 'Trophies', 'det.tro': 'Trophies', 'set.cat.trophies': 'Trophies',
  'tro.line': '{u}/{n} · {p}%', 'tro.platinum': 'Platinum', 'tro.summary': '{u} of {n} earned', 'tro.hidden': 'Hidden trophy', 'tro.hiddenHint': 'What it is will show once you earn it',
  'tro.tier.ultraRare': 'Ultra rare', 'tro.tier.veryRare': 'Very rare', 'tro.tier.rare': 'Rare', 'tro.tier.common': 'Common',
  'tro.at': 'earned {date}', 'tro.locked': 'Not earned yet', 'tro.rarity': '{p}% of players',
  'tro.recent': 'Recently earned', 'tro.byGame': 'Games by completion',
  'tro.scan': 'Reading games: {d} of {n}', 'tro.rescan': 'Refresh', 'tro.none': 'No trophies yet', 'tro.noneHint': 'Start Steam and play a game with achievements',
  'tro.noAccount': 'Trophies come from Steam', 'tro.noAccountHint': 'Open Steam on this computer or sign in to it in the settings', 'tro.openAccounts': 'Steam settings',
  'gtro.all': 'All', 'gtro.earned': 'Earned', 'gtro.locked': 'Not earned',
  'gtro.sortTitle': 'Sort', 'gtro.sort.default': 'Newest first', 'gtro.sort.rare': 'Rarest first', 'gtro.sort.common': 'Most common first', 'gtro.sort.name': 'By name',
  'hint.trophies': 'All trophies',
  'tro.loadFail': 'Could not load the trophies', 'toast.trophy': 'Trophy: {n}', 'toast.trophies': 'New trophies: {n}. {g}', 'tro.more': 'and {n} more',
  'det.friends': 'Friends',
  // optional data settings
  'set.x.ach': 'Trophies', 'set.x.achHint': 'Works with a private profile too when you are signed in to Steam',
  'set.x.profile': 'Steam profile', 'set.x.profileHint': 'A link or ID. Empty: the Steam account on this PC', 'set.x.profileAsk': 'Steam profile',
  'set.x.profileAskHint': 'A link like steamcommunity.com/id/name or the long ID', 'set.x.profilePh': 'steamcommunity.com/id/...',
  'set.x.keyAsk': 'Steam Web API key', 'set.x.keyAskHint': '32 characters, from steamcommunity.com/dev/apikey', 'set.x.keySet': 'Set', 'set.x.keyNone': 'Not set',
  'set.x.keyClear': 'Remove the key', 'set.x.keyBad': 'That does not look like a Steam Web API key', 'set.x.profileClear': 'Reset the profile',
  'set.x.hltb': 'Time to beat',
  // friends (panel, wizard step, settings page)
  'top.friends': 'Friends', 'top.friendsIn': 'Friends, in game: {n}',
  'fr.title': 'Friends', 'fr.loading': 'Loading friends...', 'fr.failed': 'Could not load friends',
  'fr.failedHint': 'Check the connection and try again', 'fr.refresh': 'Refresh', 'fr.refreshing': 'Refreshing...', 'fr.refreshFail': 'Could not refresh', 'fr.opening': 'Opening {p}...',
  'fr.off': 'Friends are off', 'fr.offHint': 'The list stays on this PC. When you invite a friend, Hex asks Steam which games they have', 'fr.open.settings': 'Friends settings', 'fr.open.accounts': 'Launchers and accounts',
  'fr.noAcc': 'No connected accounts', 'fr.noAccHint': 'Sign in to Steam, Epic Games, EA or Xbox',
  'fr.none': 'No friends to show yet', 'fr.noneHint': 'The list is empty or the accounts have not answered yet',
  'fr.inGame': 'In game', 'fr.online': 'Online', 'fr.offline': 'Offline',
  'fr.st.online': 'Online', 'fr.st.away': 'Away', 'fr.st.offline': 'Offline', 'fr.st.unknown': 'Status unknown',
  'fr.line.expired': '{p}: sign in again', 'fr.line.network': '{p}: no connection, showing the last list', 'fr.line.rate': '{p}: too often, will refresh later', 'fr.line.error': '{p}: could not refresh',
  'fr.line.noAccount': '{p}: this Microsoft account has no Xbox profile', 'fr.line.child': '{p}: a child account does not work here', 'fr.line.denied': '{p}: access denied',
  'fr.line.keyPrivate': '{p}: the friend list is hidden, the key cannot see it', 'fr.line.local': '{p}: names from the client, no status',
  'fr.find': 'Find a friend', 'fr.findAll': 'Show everyone', 'fr.findNone': 'Nobody found',
  'fr.same': 'Merge with another friend', 'fr.same.who': 'Merge with', 'fr.sameAsk': 'Are {a} and {b} the same person?', 'fr.sameDo': 'Merge',
  'fr.apart': 'Separate the accounts', 'fr.apartAsk': 'Separate the accounts of {n}?', 'fr.apartDo': 'Separate', 'fr.parted': '{n}: the accounts are now separate', 'fr.linked': '{a} and {b} are now one person',
  'wz.f.title': 'Friends', 'wz.f.text': 'One friends list from all your accounts: who is online and what they play. There is no chat inside Hex: conversations open in the platform\'s own app.',
  'wz.f.local': 'The list stays on this PC. When you invite a friend, Hex asks Steam which games they have. You can turn this off at any time.',
  'wz.f.master': 'Show friends', 'wz.f.masterHint': 'An icon at the top and a panel on the right',
  'wz.f.xboxBusy': 'Waiting for the Microsoft window...',
  // MCP: AI assistants
  'set.cat.mcp': 'AI assistants (MCP)', 'set.cat.mcpHint': 'Access for Claude and other assistants', 'set.cat.mcplog': 'Activity log',
  'set.mcp.intro': 'Assistants like Claude can look at your library, stats, wishlist and friends online. Only programs on this PC can connect, but an assistant may send what it reads to its developer. Hex asks you before a game starts, unless you allowed it for 24 hours.',
  'set.mcp.master': 'Access for AI assistants', 'set.mcp.off': 'Off: nothing can connect', 'set.mcp.on': 'On: waiting for an assistant to connect', 'set.mcp.err': 'Could not switch on: {e}',
  'set.mcp.copy': 'Connect an assistant…', 'set.mcp.copyHint': 'Copies the setup: paste it into the assistant', 'set.mcp.copied': 'Copied', 'set.mcp.copyFail': 'Could not copy',
  'set.mcp.cd': 'Claude Desktop', 'set.mcp.cc': 'Claude Code', 'set.mcp.other': 'Other apps',
  'set.mcp.log': 'Activity log', 'set.mcp.logHint': 'What assistants asked for, and when', 'set.mcp.logEmpty': 'Nothing yet', 'set.mcp.logClear': 'Clear the log', 'set.mcp.logClearAsk': 'Clear the activity log?',
  'set.mcp.trusted': 'Start games without asking: {names}', 'set.mcp.forget': 'Ask before every launch again',
  'set.mcp.revokeHint': 'A new key: every assistant is disconnected', 'set.mcp.revokeAsk': 'Revoke access for all assistants?', 'set.mcp.revokeDo': 'Revoke', 'set.mcp.revoked': 'Access revoked. Restart the assistant so it connects again',
  'set.mcp.note': 'MCP {v} · this computer only',
  'mcp.o.ok': 'Done', 'mcp.o.denied': 'Declined', 'mcp.o.limited': 'Too often', 'mcp.o.invalid': 'Bad request', 'mcp.o.error': 'Error',
  'mcp.t.list_games': 'List games', 'mcp.t.game_info': 'Game details', 'mcp.t.recently_played': 'Recently played', 'mcp.t.not_played_for': 'Not played for a while', 'mcp.t.stats': 'Statistics',
  'mcp.t.wishlist_deals': 'Wishlist deals', 'mcp.t.search_store': 'Store search', 'mcp.t.friends_online': 'Friends online', 'mcp.t.launch_game': 'Start a game',
  'mcp.t.mcp_on': 'Access switched on', 'mcp.t.mcp_off': 'Access switched off', 'mcp.t.revoke': 'Access revoked',
  'mcp.ask': 'Allow "{client}" to start "{game}"?', 'mcp.once': 'Start', 'mcp.always': 'Allow "{client}" for 24 hours',
  'set.f.conn': 'Account connected', 'set.f.viaKey': 'Seen through your Steam Web API key', 'set.f.notConn': 'Account not connected', 'set.f.xboxOutAsk': 'Xbox friends will leave the list. Sign out of Xbox?',
  'wz.f.key': 'Use my Steam key', 'wz.f.keyHint': 'For friends with hidden profiles, no Steam sign-in needed. The key stays on this PC', 'wz.f.keySet': 'Key set: friends are read with it, even with a hidden profile', 'wz.f.keyEnter': 'Enter', 'wz.f.keyChange': 'Change', 'wz.f.keyHow': 'How to get a key', 'set.f.steamNeed': 'Sign-in needed for friends',
  'set.f.xboxNote': 'The Xbox sign-in is used only for friends: installed Xbox games show without it.',
  // game menu (short) and "Manage game"
  'menu.statusColl': 'Status and collections', 'menu.manage': 'Manage game…',
  // Downloads
  'dl.title': 'Downloads', 'dl.now': 'Now', 'dl.next': 'Up next', 'dl.recent': 'Recent',
  'dl.clear': 'Clear recent', 'dl.none': 'No downloads', 'dl.noneHint': 'Install a game from the library: its download shows up here', 'dl.top': 'Downloads: {p}%',
  'dl.s.preparing': 'Preparing', 'dl.s.downloading': 'Downloading', 'dl.s.paused': 'Paused', 'dl.s.verifying': 'Checking files', 'dl.s.installing': 'Installing', 'dl.s.moving': 'Copying',
  'dl.done.install': 'Installed', 'dl.done.update': 'Updated', 'dl.done.move': 'Moved',
  'dl.u.downloading': 'Downloading the update', 'dl.u.paused': 'Update paused', 'dl.u.installing': 'Installing the update', 'dl.u.next': 'The update starts soon', 'dl.u.gameRunning': 'The update starts when you close the game', 'dl.u.otherDownload': 'The update starts when {app} finishes its current download', 'dl.u.storeQueue': '{app} will start the update', 'dl.m.next': 'The move starts soon', 'dl.m.gameRunning': 'The move starts when you close the game', 'dl.m.otherDownload': 'The move starts when {app} finishes its current download', 'dl.fail.install': 'The installation failed', 'dl.fail.update': 'The update failed', 'dl.fail.move': 'The move failed', 'dl.fail.room': 'not enough space on {d}',
  'dl.of': '{a} of {b}', 'dl.ofAbout': '≈ {a} of {b}', 'dl.speed': '{s}/s', 'dl.free': '{s} free', 'dl.tooSmall': 'Not enough space',
  'dl.wait.next': 'Starting soon', 'dl.wait.gameRunning': 'Starts when you close the game', 'dl.wait.otherDownload': 'Starts when {app} finishes its current download',
  'dl.wait.closeClient': 'Quit {app} to continue', 'dl.wait.storeQueue': '{app} will start it', 'dl.wait.closingClient': '{app} is closing',
  'dl.a.install': 'Install', 'dl.a.update': 'Update now', 'dl.a.pause': 'Pause', 'dl.a.resume': 'Resume', 'dl.a.cancel': 'Stop the download', 'dl.a.cancelIn': 'Cancel in {app}', 'dl.a.move': 'Move', 'dl.a.openClient': 'Open {app}',
  'dl.which': 'What to install?', 'dl.t.asking': 'Asking {app} what can be installed...', 'dl.t.held': '{t}: paused', 'dl.t.resumed': '{t}: resuming',
  'dl.issue.upToDate': 'There is no newer version', 'dl.issue.signIn': 'Sign in to {app} again', 'dl.issue.toolFailed': 'Could not get or start butler, the itch.io tool. Check the internet connection and try again',
  'acc.signingInWeb': 'Waiting for sign-in in the browser...', 'acc.itchNote': 'Sign-in opens in your browser, on the itch.io website. To install games, Hex downloads butler once, itch.io\'s own tool (about 10 MB).',
  'acc.itchPlain': 'The exception is itch.io: its key lies in the Hex data folder unencrypted.', 'acc.itchKey': 'butler, the itch.io tool, installs the games. It keeps the access key itself, unencrypted, in the Hex data folder.', 'acc.err.butler': 'Could not download or start butler. Check the internet connection and try again',
  'mg.uninstallHex': 'Hex deletes the game files itself',
  'uninstall.setup': 'Opened the uninstaller of "{t}"', 'mg.uninstallSetup': 'Opens the game\'s own uninstaller',
  'dl.retry': 'Try again', 'dl.where': 'Where to install?',
  'dl.need': 'About {s} needed.', 'dl.drive': 'Drive {d}', 'dl.a.cancelMove': 'Stop the move', 'dl.askStop': 'Delete what was downloaded ({s})?', 'dl.show': 'Show in Downloads',
  'dl.inClient': 'Install in the {app} window', 'dl.restartNote': '{app} will close for a few seconds', 'dl.closeNote': 'You will need to quit {app}',
  'dl.pauseNote': '{app} stays closed while paused', 'dl.noPause': 'Only the {app} window can pause it now: a game is running or {app} is busy',
  'dl.move': 'Move to another drive', 'dl.moveHint': 'The game stays installed, saves are not touched', 'dl.moveWhere': 'Where to move it?', 'dl.noTargets': '{app} has no folder on another drive. Add one in the {app} settings',
  'play.loading': 'Downloading {p}%', 'dl.t.install': '{t}: installed, ready to play', 'dl.t.update': '{t}: updated', 'dl.t.move': '{t}: moved',
  'dl.t.window': 'Continue in the {app} window', 'dl.t.cancelled': 'Cancelled', 'dl.t.paused': '{t}: paused, {app} is closed', 'dl.t.queued': '{t}: added to downloads', 'dl.t.closed': '{t}: starts when you quit {app}',
  'dl.issue.clientMissing': '{app} was not found on this PC', 'dl.issue.clientDidNotClose': '{app} did not close in time. Nothing was changed', 'dl.issue.unknownFormat': 'Hex does not recognise the files of {app} and changed nothing. Please do this in {app}',
  'dl.issue.noSpace': 'Not enough space on the drive', 'dl.issue.folderTaken': 'That folder already has files in it. Nothing was changed', 'dl.issue.writeFailed': 'The files of {app} could not be written. The previous ones were put back',
  'dl.issue.moveFailed': 'The move failed. The game is where it was', 'dl.issue.interrupted': 'Hex closed in the middle. The game is where it was', 'dl.issue.storeError': '{app} reports an error', 'dl.issue.startFailed': '{app} could not be started', 'dl.issue.notNow': '{app} must not be closed now: a game or another download is running. Nothing was changed',
  'mg.title': 'Manage game', 'mg.launch': 'Launch', 'mg.args': 'Launch arguments', 'mg.argsHint': 'For example -windowed. Passed to the game on every start from Hex',
  'mg.exe': 'Launch file', 'mg.exeHint': 'Which file in the game folder to start',
  'mg.skip': 'Skip the game\'s launcher', 'mg.skipHint': 'The game starts at once, without its own window with a Play button ({arg})',
  'mg.skipSteam': 'The game starts at once, without its own window with a Play button ({arg}). Steam asks to confirm every launch',
  'mg.verifyHint': '{app} does the check', 'mg.remove': 'Removal', 'mg.uninstallHint': '{app} removes the game',
  'sw.ownerAway': 'not active: Hex asks when you start it',
  'sw.forgot': 'Account {name} removed from the Steam list on this PC', 'sw.forget.running': 'Close Steam first: the account list cannot change while it runs',
  'sw.forget.active': 'This is the active account. Switch to another one first',
  // Settings > Accounts
  'acc.games': '{n} {w}', 'acc.gamesPc': '{n} {w} on this PC', 'acc.inShort': 'Signed in', 'acc.syncShort': 'Updating the list...', 'acc.xboxSub': 'Xbox friends and profile',
  'acc.count': '{n} {w}', 'acc.active': 'Active', 'u.account': 'account|accounts|accounts',
  'acc.gamesBoth': '{n} {w}  ·  {p} on this PC', 'acc.onPc': 'Installed from this account', 'acc.reLoginStore': 'The store sign-in gives the list of purchased games',
  'acc.add': 'Add account', 'acc.makeActive': 'Play with this account (Steam restarts)', 'acc.reLogin': 'Sign in again', 'acc.store': 'Store sign-in',
  'acc.removeAsk': 'The games stay in the library. Sign out of {name}?', 'acc.removeSteamAsk': 'Remove {name} from the Steam list on this PC?',
  'acc.replaceAsk': 'Replace the account {name} in {app}?', 'acc.replaceDo': 'Sign in with another account',
  // addons (docs/addons.md)
  'set.cat.addons': 'Add-ons', 'set.cat.addonsHint': 'Extensions, AI assistants, Hex in Steam',
  'addon.none': 'No add-ons yet.',
  'addon.install': 'Install from a file…', 'addon.installHint': 'A .hexaddon file',
  'addon.folder': 'Open the add-ons folder', 'addon.folderHint': 'Hex looks in this folder by itself',
  'addon.askTitle': 'Install an add-on',
  'addon.installed': '"{n}" installed. Check its permissions.', 'addon.updated': '"{n}" updated to {v}.', 'addon.installFail': 'Could not install: {e}',
  'addon.state.on': 'On', 'addon.state.off': 'Off', 'addon.state.err': 'Switched off after an error: {e}',
  'addon.menu.details': 'Details', 'addon.menu.perms': 'Permissions', 'addon.menu.remove': 'Remove',
  'addon.enable': 'Use this add-on',
  'addon.allow': 'Allow and turn on', 'addon.allowHint': 'The add-on needs the permissions below. You can take any back later.',
  'addon.h.perms': 'Permissions', 'addon.h.settings': 'Settings', 'addon.h.about': 'About',
  'addon.noPerms': 'This add-on needs no permissions.',
  'addon.risk.high': 'Careful',
  'addon.perm.storage': 'Keep its own data', 'addon.perm.storageHint': 'A small store that only this add-on can read',
  'addon.perm.notifications': 'Show messages', 'addon.perm.notificationsHint': 'Short notices at the bottom of the window',
  'addon.perm.games.read': 'See the list of games', 'addon.perm.games.readHint': 'The titles of the games in your library. When you press something in the add-on, one of them may start',
  'addon.perm.home.sections': 'A section on Home', 'addon.perm.home.sectionsHint': 'Its own row of tiles. Pressing a tile may open a web page or a store page',
  'addon.perm.game.actions': 'Actions for a game', 'addon.perm.game.actionsHint': 'An item in "Manage game". The add-on learns for which game you pressed it',
  'addon.perm.library.source': 'Add games to the library', 'addon.perm.library.sourceHint': 'Its own list next to the others. Pressing an entry may open a web page or a store page',
  'addon.perm.theme': 'Change the colours', 'addon.perm.themeHint': 'Colours only, nothing else',
  'addon.perm.launch.exe': 'Start programs on this PC', 'addon.perm.launch.exeHint': 'Only when you press, and only from folders you choose. Hex shows the command before the first start',
  'addon.perm.net': 'Reach the internet: {host}', 'addon.perm.netHint': 'Only this address, only over https',
  'addon.about.version': 'Version', 'addon.about.author': 'Author', 'addon.about.id': 'Identifier', 'addon.about.storage': 'Storage',
  'addon.removeHint': 'Together with its data', 'addon.removeAsk': 'Remove "{n}" together with its data?', 'addon.removeDo': 'Remove', 'addon.removed': 'Add-on removed',
  'addon.autoOff': '"{n}" was switched off: it stopped answering', 'addon.failed': 'The add-on did not answer',
  'addon.perm.override': 'Handle {host} instead of Hex', 'addon.perm.overrideHint': 'The add-on sees your games from this store and starts them itself. Allow only if you trust the author',
  'addon.perm.game.panels': 'A block on the game page', 'addon.perm.game.panelsHint': 'A short note in "Manage game". The add-on learns which game you opened',
  'addon.perm.store.data': 'Store data', 'addon.perm.store.dataHint': 'Its own row with prices and deals on Home. Pressing one opens the page of the offer',
  'addon.perm.metadata': 'Game details', 'addon.perm.metadataHint': 'Description, developer, genres. It receives the titles of your games',
  'addon.perm.wallpapers': 'Wallpapers', 'addon.perm.wallpapersHint': 'Its own pictures in the wallpaper list',
  'addon.perm.launch.hooks': 'Act when a game starts', 'addon.perm.launch.hooksHint': 'Runs before and after the start, for a few seconds at most. The add-on learns which game you start',
  'addon.perm.commands': 'Commands', 'addon.perm.commandsHint': 'Buttons on the add-on page',
  'addon.perm.background': 'Work in the background', 'addon.perm.backgroundHint': 'Rare scheduled tasks, at most once per 15 minutes',
  'addon.h.commands': 'Commands',
  'addon.prov.use': 'Replace the built-in {p}', 'addon.prov.useHint': 'The add-on will see your "{p}" games and decide what starts',
  'addon.prov.ask': 'Replace "{p}" with "{n}"?', 'addon.prov.yes': 'Replace',
  'addon.prov.fellBack': 'The add-on for "{n}" stopped answering. Hex handles this store itself again',
  'addon.prov.needOn': 'Give the add-on its other permissions first',
  'addon.state.restored': 'The file with your add-on settings was damaged. It is back from the backup', 'addon.state.reset': 'The file with your add-on settings is damaged and there is no backup. Every add-on is off: turn them on again under "Add-ons"', 'addon.state.notSaved': 'Add-on settings could not be saved: the last change will be gone after a restart',
  'addon.from': 'Add-on "{n}"', 'addon.linkRefused': 'Hex did not open this link: it does more than show a store page', 'addon.noGame': 'This game is not among the installed ones',
  'addon.exe.fail': 'The program did not start: it is gone or not in the folders you chose', 'addon.exe.addPh': 'D:\\Games',
  'addon.meta.developer': 'Developer', 'addon.meta.publisher': 'Publisher', 'addon.meta.release': 'Released', 'addon.meta.genres': 'Genres',
  'addon.exe.ask': 'Allow "{n}" to start a program?', 'addon.exe.run': 'Start', 'addon.exe.head': 'Program folders', 'addon.exe.add': 'Add a folder…',
  'addon.perm.games.activity': 'See what you play', 'addon.perm.games.activityHint': 'Play time, last launch and favourites',
  'addon.perm.events.library': 'Know when the library changes', 'addon.perm.events.libraryHint': 'A signal when games appear, go away or get installed',
  'addon.perm.events.games': 'Know when you play', 'addon.perm.events.gamesHint': 'A signal when a game starts and stops. The add-on learns which game only if it may see the list of games',
  'addon.perm.events.downloads': 'Know about downloads', 'addon.perm.events.downloadsHint': 'How much is done and how fast. The add-on learns what it is only if it may see the list of games',
  'addon.perm.store.provider': 'Add its own store', 'addon.perm.store.providerHint': 'Its games in your library: installed, updated and started through this add-on. It gives no access to your files',
  'addon.h.broken': 'Could not be read',
  'addon.store.h': 'Downloads', 'addon.store.where': 'Where to: {t}', 'addon.store.free': '{s} free', 'addon.store.speed': '{s}/s', 'addon.store.nothing': 'Nothing to do right now',
  'addon.store.update': 'Update', 'addon.store.pause': 'Pause', 'addon.store.resume': 'Resume', 'addon.store.cancel': 'Cancel the download', 'addon.store.move': 'Move to another drive…',
  'addon.store.uninstall': 'Uninstall', 'addon.store.uninstallAsk': 'Uninstall "{t}" from this PC?',
  'addon.store.done.install': 'Installed: {t}', 'addon.store.done.update': 'Updated: {t}', 'addon.store.done.move': 'Moved: {t}', 'addon.store.failed': 'Did not work: {t}',
  'addon.store.s.queued': 'Queued', 'addon.store.s.preparing': 'Preparing', 'addon.store.s.downloading': 'Downloading', 'addon.store.s.paused': 'Paused', 'addon.store.s.verifying': 'Checking files', 'addon.store.s.installing': 'Installing', 'addon.store.s.done': 'Done', 'addon.store.s.failed': 'Failed',
  'set.cat.addondev': 'For developers', 'set.cat.addonlog': 'Log', 'set.cat.addoncheck': 'Check',
  'addon.dev.entryHint': 'Make your own add-on: template, log, check', 'addon.dev.onHint': 'Developer mode is on',
  'addon.dev.mode': 'Developer mode', 'addon.dev.modeHint': 'Add-ons can run straight from a folder and restart every time you save. Permissions work as usual',
  'addon.dev.new': 'New add-on…', 'addon.dev.newHint': 'Creates a folder with a working example and editor hints', 'addon.dev.newName': 'Name of the add-on', 'addon.dev.next': 'Next',
  'addon.dev.newFolder': 'Folder for the add-on', 'addon.dev.newFolderHint': 'The full path of a new or empty folder', 'addon.dev.create': 'Create',
  'addon.dev.link': 'Run from a folder…', 'addon.dev.linkRowHint': 'The folder with hexaddon.json', 'addon.dev.linkTitle': 'Add-on folder', 'addon.dev.linkHint': 'The folder with hexaddon.json. In Explorer: "Copy as path".', 'addon.dev.linkOk': 'Run',
  'addon.dev.mine': 'From folders', 'addon.dev.from': 'From the folder {p}', 'addon.dev.folder': 'Folder', 'addon.dev.linked': '"{n}" is connected. Allow its permissions and it will run',
  'addon.dev.log': 'Log', 'addon.dev.logEmpty': 'Nothing yet', 'addon.dev.logEmptyHint': 'Errors and everything hex.log writes appear here', 'addon.dev.logClear': 'Clear the log',
  'addon.dev.lv.debug': 'debug', 'addon.dev.lv.info': 'message', 'addon.dev.lv.warn': 'warning', 'addon.dev.lv.error': 'error',
  'addon.dev.check': 'Check', 'addon.dev.checking': 'Checking…', 'addon.dev.checkOk': 'Everything is fine.', 'addon.dev.checkWarn': 'The add-on will install, but there are remarks.', 'addon.dev.checkBad': 'The add-on cannot be installed like this.', 'addon.dev.checkAgain': 'Check again',
  'addon.dev.reload': 'Restart', 'addon.dev.reloaded': '"{n}" restarted', 'addon.dev.reloadedPerms': '"{n}" asks for new permissions', 'addon.dev.reloadFail': '"{n}" was not updated: {e}',
  'addon.dev.pack': 'Make a .hexaddon file', 'addon.dev.unlink': 'Remove from Hex', 'addon.dev.unlinkAsk': 'Your folder stays. Remove "{n}"?', 'addon.dev.fail': 'Did not work: {e}',
  'addon.exe.none': 'Without a folder the add-on cannot start anything', 'addon.exe.rootHint': 'Click to remove',
  'addon.exe.addTitle': 'Folder with programs', 'addon.exe.bad': 'This folder cannot be used. Choose the folder with the programs, not a whole disk, your whole home folder or a system folder',


  'cp.row': 'Versions of the game', 'cp.rowHint': "Which store's version to start", 'cp.title': 'Versions of the game', 'cp.intro': 'Play starts the marked version',
  'cp.installed': 'Installed', 'cp.notInstalled': 'Not installed', 'cp.viaHex': '{t} via Hex', 'cp.instead': 'the {store} version starts for now',
  'cp.set': 'The {store} version starts now', 'cp.setLater': 'The {store} version will start once you install it', 'cp.auto': 'Choose automatically', 'cp.autoSet': 'Hex chooses the version again',
  'cp.once': 'Play this version once', 'cp.install': 'Install this version', 'cp.separate': 'Show as a separate game', 'cp.separated': '"{t}" is a separate game now',
  'cp.join': 'Join with another game…', 'cp.joinHint': 'For one game under two names', 'cp.joinTitle': 'Join games', 'cp.joinIntro': 'Choose the second game. Play time, status and collections are kept',
  'cp.noSimilar': 'No games with a similar name', 'cp.none': 'Nothing found for "{q}"', 'cp.findRow': 'Find by name', 'cp.findTitle': 'Find a game', 'cp.findHint': 'The name of a game in your library', 'cp.find': 'Find',
  'cp.joinAsk': 'Join "{a}" and "{b}"?', 'cp.joinDo': 'Join', 'cp.joined': 'This is one game now', 'cp.loadFail': 'Could not load the list of versions',
  // game saves (views/saves.js)
  'sv.title': 'Saves', 'sv.kb': 'KB', 'u.file': 'file|files',
  'sv.today': 'Today, {time}', 'sv.yesterday': 'Yesterday, {time}', 'sv.searching': 'Looking for saves...', 'sv.loadFail': 'Could not look for saves',
  'sv.now': 'Back up now', 'sv.last': 'Last one: {when}', 'sv.never': 'No backups yet', 'sv.copying': 'Copying...', 'sv.restoring': 'Restoring...',
  'sv.auto': 'Back up after playing', 'sv.autoHint': 'Hex makes a backup by itself when you leave the game', 'sv.autoFail': 'It did not work last time. {why}',
  'sv.where': 'Where the saves are', 'sv.folder': 'Save folder {n}', 'sv.by.steam': 'Steam Cloud folder', 'sv.by.user': 'added by you', 'sv.noFiles': 'No files yet', 'sv.excluded': 'Not backed up',
  'sv.none': 'No saves found', 'sv.noneHint': 'If you know where they are, choose the folder',
  'sv.add': 'Choose a folder', 'sv.addHint': 'If the saves are somewhere else', 'sv.pickTitle': 'Folder with the game\'s saves', 'sv.added': 'Folder added',
  'sv.open': 'Open folder', 'sv.exclude': 'Do not back up', 'sv.include': 'Back up', 'sv.forget': 'Remove from the list',
  'sv.registry': 'This game keeps some of its saves in the Windows registry. Hex does not back those up.',
  'sv.regOnly': 'Hex cannot back up these saves', 'sv.regOnlyHint': 'They are in the Windows registry. If some are in files, choose their folder',
  'sv.copies': 'Backups', 'sv.k.manual': 'By hand', 'sv.k.auto': 'After playing', 'sv.k.safety': 'Before a restore',
  'sv.cloud': '{name} syncs the saves of this game. After a restore the cloud may bring its own version back: if the game or launcher asks, choose the files on this computer.',
  'sv.cloudMaybe': 'If {name} syncs the saves of this game, the cloud may bring its own version back after a restore.',
  'sv.keep': 'Save backups to keep', 'sv.keepHint': 'For each game: this many made by hand and this many automatic. Older ones are deleted', 'sv.openCopies': 'Open the backup folder',
  'sv.restore': 'Restore', 'sv.restoreAsk': 'The current saves stay in the backups. Bring back: {when}?', 'sv.cloudAsk': '{name} may bring its own version back later.', 'sv.restoreYes': 'Restore',
  'sv.restored': 'Saves restored. The previous ones are in the list of backups', 'sv.restoredNew': 'Saves restored',
  'sv.delete': 'Delete backup', 'sv.deleteAsk': 'Delete the backup for good: {when}?', 'sv.deleteYes': 'Delete',
  'sv.largeAsk': 'The saves take {size}. Back them up?', 'sv.largeYes': 'Back up', 'sv.done': 'Backup ready: {what}', 'sv.unchanged': 'Nothing has changed since the last backup',
  'sv.interrupted': 'The last restore was interrupted and could not be undone yet. Close the game and open this screen again. The previous saves are safe in the list of backups.',
  'sv.e.broad': 'This folder is too general. Choose the folder of this game only', 'sv.e.path': 'This folder cannot be used', 'sv.e.network': 'Network folders are not supported', 'sv.e.link': 'The folder now links to another place, so Hex leaves it alone',
  'sv.e.empty': 'There are no save files', 'sv.e.locked': 'Another program is using the files. Close the game and try again', 'sv.e.full': 'Not enough disk space', 'sv.e.toobig': 'The folder is too large for saves',
  'sv.e.changed': 'The files changed while they were copied. Try again', 'sv.e.damaged': 'This backup is damaged and cannot be restored', 'sv.e.running': 'Close the game first', 'sv.e.unfinished': 'The restore was interrupted. Close the game and open this screen again',
  'sv.e.busy': 'Hex is still working on saves', 'sv.e.io': 'The files could not be read or written',
  'set.d.saves': 'Back up saves after playing', 'set.d.savesHint': 'For all games. For a single game: Manage game, Saves',
  'mg.addons': 'Hex add-ons',

  'couch.title': 'Sound and power', 'hint.system': 'Sound and power', 'hint.mute': 'Mute', 'couch.volume': 'Volume', 'couch.muted': 'Muted', 'couch.output': 'Sound output',
  'couch.sleep': 'Sleep', 'couch.restart': 'Restart', 'couch.shutdown': 'Shut down', 'couch.exit': 'Exit Hex Launcher',
  'couch.ask.sleep': 'Put the computer to sleep?', 'couch.ask.restart': 'Restart the computer?', 'couch.ask.shutdown': 'Shut down the computer?', 'couch.ask.exit': 'Exit Hex Launcher?',
  'couch.game': 'A game is running: {g}.', 'couch.gameUnknown': 'A game is running.', 'couch.gameLost': 'Unsaved progress will be lost.', 'couch.gameSleep': 'An online match will be cut off.',
  'couch.net.wifi': 'Wi‑Fi', 'couch.net.wired': 'Cable', 'couch.net.other': 'Connected', 'couch.net.local': 'No internet', 'couch.net.offline': 'No network',
  'couch.charging': 'charging', 'couch.level.empty': 'almost empty', 'couch.level.low': 'low', 'couch.level.medium': 'medium', 'couch.level.full': 'full',
  'couch.soundFail': 'Could not change the volume', 'couch.outputFail': 'Could not switch the sound output', 'couch.powerFail': 'The system did not carry out the command',
};

// The texts above name Windows. On macOS and Linux the same keys are overridden with what the system really does
// (Keychain or Secret Service instead of DPAPI, a LaunchAgent or autostart entry instead of the Run key).
const UA = typeof navigator !== 'undefined' ? navigator.userAgent : '';
const OS = /Mac/i.test(UA) && !/iPhone|iPad/i.test(UA) ? 'mac' : (/Linux/i.test(UA) && !/Android/i.test(UA) ? 'linux' : 'win');
const OS_TEXT = {
  mac: {
    ru: {
      'set.lang.auto': 'Как в macOS', 'set.w.autostart': 'Запускать вместе с системой', 'wz.win.auto': 'Запускать вместе с системой',
      'acc.privacy': 'Вход — на сайте самого магазина. Hex Launcher не видит пароль; хранит только ключ доступа в связке ключей macOS на этом Mac.',
      'set.n.toast': 'Уведомления macOS', 'cg.err.kind': 'выберите приложение (.app) или ссылку на игру (.url)',
    },
    en: {
      'set.lang.auto': 'Same as macOS', 'set.w.autostart': 'Start with the system', 'wz.win.auto': 'Start with the system',
      'acc.privacy': 'You sign in on the store\'s own website. Hex Launcher never sees your password; it keeps only an access key, in the macOS Keychain on this Mac.',
      'set.n.toast': 'macOS notifications', 'cg.err.kind': 'pick an application (.app) or a game link (.url)',
    },
  },
};
if (OS_TEXT[OS]) { Object.assign(ru, OS_TEXT[OS].ru); Object.assign(en, OS_TEXT[OS].en); }

Object.assign(ru, media.ru, signin.ru); Object.assign(en, media.en, signin.en);
Object.assign(ru, places.ru); Object.assign(en, places.en);
Object.assign(ru, stores.ru); Object.assign(en, stores.en);
Object.assign(ru, patchnotes.ru); Object.assign(en, patchnotes.en);
Object.assign(ru, social.ru); Object.assign(en, social.en);
Object.assign(ru, prompts.ru); Object.assign(en, prompts.en);
Object.assign(ru, update.ru); Object.assign(en, update.en);
Object.assign(ru, emulators.ru); Object.assign(en, emulators.en);
Object.assign(ru, mods.ru); Object.assign(en, mods.en);
Object.assign(ru, gamescreen.ru); Object.assign(en, gamescreen.en);
Object.assign(ru, phone.ru); Object.assign(en, phone.en);
Object.assign(ru, addons.ru); Object.assign(en, addons.en);
Object.assign(ru, edits.ru); Object.assign(en, edits.en);
Object.assign(ru, access.ru); Object.assign(en, access.en);
Object.assign(ru, family.ru); Object.assign(en, family.en);
Object.assign(ru, ambient.ru); Object.assign(en, ambient.en); Object.assign(ru, fresh.ru); Object.assign(en, fresh.en);
Object.assign(ru, calm.ru); Object.assign(en, calm.en);
Object.assign(ru, system.ru); Object.assign(en, system.en);
Object.assign(ru, outside.ru); Object.assign(en, outside.en);
Object.assign(ru, overlay.ru); Object.assign(en, overlay.en);
Object.assign(ru, ingame.ru); Object.assign(en, ingame.en);
Object.assign(ru, stream.ru); Object.assign(en, stream.en);
Object.assign(ru, year.ru); Object.assign(en, year.en);
Object.assign(ru, gamehelp.ru); Object.assign(en, gamehelp.en);
Object.assign(ru, trophywords.ru); Object.assign(en, trophywords.en);
Object.assign(ru, willrun.ru); Object.assign(en, willrun.en);
Object.assign(ru, next.ru); Object.assign(en, next.en);
Object.assign(ru, pcsync.ru); Object.assign(en, pcsync.en);
Object.assign(ru, pcsaves.ru); Object.assign(en, pcsaves.en);
Object.assign(ru, steamshelves.ru); Object.assign(en, steamshelves.en);
Object.assign(ru, storesaves.ru); Object.assign(en, storesaves.en);
Object.assign(ru, steamentry.ru); Object.assign(en, steamentry.en);
Object.assign(ru, goodfor.ru); Object.assign(en, goodfor.en);
Object.assign(ru, systems.ru); Object.assign(en, systems.en);
Object.assign(ru, offline.ru); Object.assign(en, offline.en);
Object.assign(ru, dlwake.ru); Object.assign(en, dlwake.en);
Object.assign(ru, dltruth.ru); Object.assign(en, dltruth.en);
Object.assign(ru, leftovers.ru); Object.assign(en, leftovers.en);
Object.assign(ru, xboxhelp.ru); Object.assign(en, xboxhelp.en);
export const IS_MAC = OS === 'mac', IS_LINUX = OS === 'linux';
Object.assign(ru, controller.ru); Object.assign(en, controller.en);
Object.assign(ru, cloudpad.ru); Object.assign(en, cloudpad.en);
if (OS === 'linux') { Object.assign(ru, linux.ru); Object.assign(en, linux.en); }
if (IS_MAC) { Object.assign(ru, mac.ru); Object.assign(en, mac.en); mac.fix(ru); mac.fix(en); }
const DICTS = { ru, en };
let current = 'ru';

let sysLang = null;
/** The UI language of the system reported by get_environment; used for "auto" instead of the webview's own guess. */
export const setSystemLang = (l) => { if (langInfo(l)) sysLang = l; };

export function resolveLang(setting) {
  if (langInfo(setting)) return setting;
  return sysLang || langOfTag(navigator.language) || 'en';
}
/** At once; a language in lang/ has to be there already (loadLang), else the texts are English. */
export function setLang(setting) {
  current = resolveLang(setting);
  document.documentElement.lang = current;
  return current;
}
/** Fetches the texts of a language if they are not here yet, then switches to it. */
export async function loadLang(setting) {
  const id = resolveLang(setting);
  if (!DICTS[id]) {
    try { DICTS[id] = forThisOs(await import(`./lang/${id}.js`)); } catch (e) { console.error(e); }
  }
  try { if (id in OWN) localStorage.removeItem(LAST); else localStorage.setItem(LAST, id); } catch { /* no storage */ }
  return setLang(setting);
}
const LAST = 'hex.lang', OWN = { ru, en };
/** Reads the language file of the last start before the settings have answered. */
export function warmLang() {
  let id = null;
  try { id = localStorage.getItem(LAST); } catch { /* no storage */ }
  if (id && !(id in OWN) && langInfo(id)) import(`./lang/${id}.js`).catch(() => {});
}
export const lang = () => current;
/** The second language of the keyboard: English, and next to English that of the system. */
export const otherLang = () => (current !== 'en' ? 'en' : sysLang && sysLang !== 'en' ? sysLang : 'ru');
/** The name of the language in Steam's addresses. */
export const steamLang = () => langInfo(current).steam;

/** The texts of a file in lang/ with the wording of this system. What English says otherwise here and the file does not, is left to English:
 *  the text for Windows would be wrong. */
function forThisOs(m) {
  const dict = { ...m.texts }, own = OS === 'win' ? {} : m[OS] || {};
  for (const k of Object.keys(osTables()[OS]?.en || {})) if (!(k in own)) delete dict[k];
  Object.assign(dict, own);
  if (IS_MAC) mac.fixKeys(dict, m.macFix);
  return dict;
}
/** What macOS and Linux say otherwise (tools/i18n.mjs reads it too). */
export const osTables = () => ({ mac: { ru: { ...OS_TEXT.mac.ru, ...mac.ru }, en: { ...OS_TEXT.mac.en, ...mac.en } }, linux: { ru: linux.ru, en: linux.en } });

/** Whose text `key` is: the current language, or English where that has none. */
const source = (key) => (DICTS[current] && key in DICTS[current] ? current : key in en ? 'en' : 'ru');

/** t('home.openApp', { app: 'Steam' }). A text missing in a language is English; a missing key shows the key itself, so gaps are visible. */
export function t(key, vars) {
  let s = DICTS[source(key)][key] ?? key;
  if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m));
  return s;
}

const RULES = {}, ORDER = ['zero', 'one', 'two', 'few', 'many', 'other'];
/** plural('u.game', 5) -> "игр" / "games". The forms of a text stand in the order of ORDER, only those its language has; the last one also
 *  serves the forms that are not written ("game|games" is enough for French, which has a third one for millions). */
export function plural(key, n) {
  const forms = t(key).split('|'), id = source(key);
  const r = RULES[id] ||= (() => { const pr = new Intl.PluralRules(langInfo(id).locale), has = pr.resolvedOptions().pluralCategories; return { pr, cats: ORDER.filter((c) => has.includes(c)) }; })();
  return forms[Math.min(r.cats.indexOf(r.pr.select(Math.abs(n))), forms.length - 1)];
}

/** "5 games": a number and its word. Chinese, Japanese and Korean write them without a space. */
export const numbered = (key, n, shown = n) => shown + (['zh-CN', 'ja', 'ko'].includes(source(key)) ? '' : ' ') + plural(key, n);

/** What somebody typed, in the quotation marks of the language. */
export const quoted = (s) => { const q = langInfo(current).quotes; return q[0] + s + q[1]; };
/** "Yesterday" as it stands within a sentence. Months and weekdays keep their capital in German. */
export const midSentence = (s) => (current === 'de' && /^(Jan|Feb|Mär|Apr|Mai|Jun|Jul|Aug|Sep|Okt|Nov|Dez|Mon|Die|Mit|Don|Fre|Sam|Son)/.test(s) ? s : s.charAt(0).toLocaleLowerCase(locale()) + s.slice(1));

/** A word of the interface with a capital first letter: Turkish makes "İ" of "i". Names of games and people keep `toUpperCase()`. */
export const cap = (s) => s.charAt(0).toLocaleUpperCase(locale()) + s.slice(1);

/** For Intl: dates, numbers, money. The country of the system when it speaks the same language (German in Austria, Spanish in Mexico). */
export function locale() {
  const own = langInfo(current).locale, sys = navigator.language || '';
  return ['de', 'fr', 'es'].includes(current) && /-[A-Z]{2}$/.test(sys) && sys.startsWith(current + '-') ? sys : own;
}

/** Dev check: keys present in one language only (both lists must be empty). */
export function i18nGaps() {
  const a = Object.keys(ru), b = Object.keys(en);
  return { missingInEn: a.filter((k) => !(k in en)), missingInRu: b.filter((k) => !(k in ru)), count: a.length };
}

/** Test hook: both dictionaries (the e2e harness uses them to find raw keys and text in the wrong language). */
export const i18nTables = () => ({ ru, en });
