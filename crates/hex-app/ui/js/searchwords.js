// What people type when they do not know what Hex calls a thing: name of the text of its row or screen -> their words for it, Russian then
// English, separated by spaces. The one table for the search (searchfind.js): to teach it a word, add the word here. "_" joins an expression ("не_запускается"), and
// what means the same everywhere stands in searchlang/ru.js and en.js. The order does not
// matter, endings do not either ("обложку", "covers"), and what the row says itself need not be repeated. Loaded with the search, not at start.
import { normalize } from './util.js';

// A word after "=" is a second name, worth as much as the first (what the page was called before).
export const WORDS = {
  // pages of the settings
  'lib.title': '=библиотека =library мои_игры все_игры my_games all_games games collection',
  'set.title': '=настройки =параметры =settings =options =preferences',
  'set.cat.region': '=магазин =store скидки цены настройки магазина deals prices settings',
  'set.w.size': 'масштаб крупнее мельче больше меньше увеличить scale zoom dpi bigger smaller larger шрифт буквы крупный мелкий большой плохо видно font letters small интерфейса текста interface text ui',
  'wz.p.title': 'playnite перенести импорт import',
  'set.cat.stores': 'мастер_настройки setup_wizard сторонние_лаунчеры third_party_launchers магазины лаунчер библиотека выключить отключить убрать_лаунчер убрать_магазин спрятать_лаунчер включить не видит =steam =epic =gog =ubisoft =battle_net =вход =логин =login =sign epic_games xbox itch amazon minecraft roblox эмуляторы игры войти залогиниться авторизация учётная запись пароль выйти подключить launcher stores library turn off disable remove_store remove_launcher emulators games log in account out connect link password',
  'set.cat.system': 'настройки система system settings',
  'set.cat.devices': 'подключения устройства connections devices',
  'set.cat.addons': 'плагины расширения моды темы аддоны plugins extensions themes addons',
  'set.cat.mcp': 'журнал_обращений activity_log claude chatgpt нейросеть ии ассистент помощник ai assistant',
  'set.cat.phone': 'смартфон мобильный пульт андроид айфон qr код приложение android iphone smartphone mobile remote control app',
  'set.cat.home': 'плитки tiles главный экран ряды порядок закреплённые настроить rows order home screen pinned customize arrange',
  'set.cat.pictures': 'внешний вид оформление дизайн appearance design look',
  'set.cat.language': 'english русский перевод сменить поменять английский translation change russian',
  'set.cat.screen': 'экран дисплей display screen',
  'set.cat.gamepad': 'контроллер джойстик пад подключить настроить кнопки gamepad joystick pad xbox dualsense dualshock playstation buttons connect',
  'set.cat.profiles': 'запретить_покупки ограничить_время_игры играет_много limit_time block_purchases =профиль =profile семья ребёнок ребёнка дети детский родители родительский контроль ограничить ограничение возраст пользователь пин family child kids children parents parental control controls limit user pin пароль_вход вход_пинкод пин_вход lock_hex password_hex',
  'set.cat.start': 'окно запуск window startup',
  'set.cat.backups': 'данные бэкап настройки перенести data backup',
  'set.cat.net': 'конфиденциальность слежка слежение данные интернет сеть отправляет телеметрия сбор privacy tracking data internet network sends telemetry',
  'set.cat.quit': 'закрыть программу лаунчер close quit app',
  'set.cat.stream': 'vibepollo apollo стрим стриминг moonlight sunshine удалённо другой компьютер телевизор стрима streaming stream remote_play другого_пк на_другом',
  // reached from another page
  'set.cat.signins': 'второй компьютер другой пк новый войти аккаунты second computer new pc accounts login',
  'upd.check': 'обновление обновить обновления версия новая hex update updates version new upgrade',
  'fam.add.kid': 'родительский контроль ребёнок ребёнка дети ограничения parental controls child kids limits',
  // launchers and accounts
  'st.add': 'установить поставить скачать новый магазин epic gog steam install download new store',
  'sh.row': 'избранное скрытые игры коллекции категории стим перенести импорт favourites favorites hidden games collections categories steam import',
  'st.closed': 'ключ api steam key стим закрытый_профиль private_profile скрытый профиль достижения друзья не видны hidden profile achievements friends',
  'set.lib.now': 'лаунчеры launchers сканировать обновить_список обновить_библиотеку поиск найти игры не видит не нашёл нет_игр мало_игр не_все_игры новые игра_пропала игра_исчезла game_disappeared game_gone rescan refresh scan find missing games new',
  'ran.row': 'низкий low фпс fps кадры кадров статтеры рывки фризы лаги тормозит дёргается плавность производительность статистика frames stutter lag smooth performance statistics fps_counter',
  'set.d.outside': 'замечать слежение notice outside track count time',
  // friends
  'wz.f.master': 'список онлайн друг list online friend',
  'soc.set': 'share позвать пригласить карточка присоединиться invite card join',
  // look
  'set.p.theme': 'тёмная чёрная светлая цвет цвета dark light black colour color mode',
  'set.p.accent': 'акцент accent colour color highlight',
  'set.p.wall': 'фон картинка background picture',
  'set.w.idle': 'скринсейвер бездействие простой простоя картинки screensaver idle pictures',
  'sys.art': 'нет_картинок нет_обложек пустые_картинки missing_covers no_covers скачивать обложки фоны картинки арт скачать искать по названию download covers backgrounds art images pictures title',
  'set.p.ai': 'качество картинки картинок quality pictures picture images upscale ai скачать download нейросеть нейросетью фонов neural network',
  // store
  'set.shop.region': 'страна country',
  'set.shop.currency': 'валюта рубли доллары тенге курс currency rubles dollars euro',
  'sys.plati': 'сомнительные продавцы ключи ключ подарки скрывать doubtful sellers keys gifts hide',
  'sys.gog': 'каталог источник цены catalog source', 'sys.epic': 'каталог источник цены catalog source',
  // window, screen, motion
  'set.w.fullscreen': 'полный полноэкранный оконный окно режим f11 fullscreen window windowed mode монитор телевизор дисплей второй monitor tv display second экран screen',
  'set.w.same': 'второй экран монитор два монитора мониторы дисплей игра открывается не там steam справа second screen monitor two monitors display wrong other',
  'set.w.autostart': 'автозапуск автозагрузка вместе с windows включать при включении autostart startup boot launch',
  'set.w.start': 'запуск свёрнутым геймпад startup minimized controller',
  'set.w.tray': 'трей tray закрыть свернуть сворачивать значок фон фоне часы close background minimize',
  'set.w.edges': 'телевизор обрезает рамка отступ не помещается overscan tv crop margin border cut',
  'set.w.contrast': 'контраст контрастность contrast зрение яркость чёткость доступность слабовидящий accessibility brightness vision clear',
  'set.w.read': 'экранный голос диктор речь озвучка доступность voice narrator speech screen reader accessibility',
  'set.w.motion': 'анимация анимации эффекты плавность убрать укачивает animation animations effects accessibility',
  // controller
  'ctl.try': 'тест кнопки проверка test buttons check дрейф уводит мёртвая зона чувствительность dead zone drift sensitivity deadzone стики сдвиги',
  'pp.row': 'bluetooth блютус блютуз беспроводной джойстик подключить_геймпад не_видит_геймпад pair_controller dualsense pair wireless',
  'ctl.confirm': 'крестик кружок поменять местами swap cross circle nintendo',
  'ctl.mouse': 'мышь мышка курсор указатель cursor pointer',
  'set.g.vib': 'отдача вибрирует haptics rumble',
  'snd.row': 'музыка_меню звуки_меню пищит menu_music menu_sounds beep громкость щелчки кнопок sound audio volume clicks интерфейса interface',
  'set.g.light': 'подсветка цвет led lightbar',
  // notifications
  'set.n.updates': 'патчи patches',
  'set.n.toast': 'всплывающие сообщения сообщать обновления игр патчи отключить popup messages game updates patches disable turn off',
  // data
  'bk.make': 'резервная бэкап сохранить сделать настройки backup save settings',
  'bk.folder': 'загрузить_копию load_backup восстановить из копии restore вернуть бэкап настройки восстановление backup recover settings',
  'set.cat.sync': 'облако синхронизировать два компьютера второй несколько ноутбук cloud onedrive icloud dropbox two computers second laptop',
  'set.d.saves': 'сейвы бэкап автоматически backup saves automatic',
  'sv.keep': 'сейвы бэкап количество копий старые backup number saves copies old',
  'set.d.clear': 'кэш кеш очистить cache clear место память временные удалить почистить space temporary files delete',
  'bug.report': 'диагностика логи diagnostics logs отчёт о поиске игр не найдена missing report баг поддержка отчёт проблема не_работает жалоба support issue problem broken not_working help feedback',
  // achievements
  'set.x.ach': 'дополнительные_данные extra_data достижения ачивки стим steam achievements',
  'set.x.hltb': 'время прохождения сколько часов длина length howlongtobeat hltb time how long',

  // screens of the menu
  'set.cat.ingame': 'оверлей overlay поверх игры внутри игры ingame',
  'ing.bar': 'оверлей game bar xbox геймбар выключить отключить другие оверлеи запись overlay turn off disable others',
  'ing.steam': 'оверлей steam стим выключить отключить другие оверлеи overlay turn off disable others shift tab',
  'ing.rest': 'steam стим закрыть память озу оперативная close memory ram background фон',
  'ing.byhand': 'оверлей discord nvidia amd geforce overlay выключить отключить disable turn off',
  'ing.dc': 'discord дискорд войс голосовой чат voice chat микрофон microphone mute',
  'ing.on': 'оверлей overlay поверх игры внутри игры ingame', 'ing.call': 'оверлей overlay кнопка сочетание клавиш hotkey shortcut button', 'ing.corner': 'счетчик фпс fps положение position counter',
  'ing.counter': 'фпс fps кадры счетчик counter frames',
  'wp.title': 'посоветуй совет выбрать случайная рандом скучно random suggest pick recommend bored',
  'fr.title': 'пригласить invite друг онлайн кто играет список friend online who playing list',
  'set.cat.stats': 'время часы сколько наиграл играл история итоги год time hours played playtime history year',
  'set.cat.trophies': 'ачивки достижения платина achievements platinum',
  'pl.shots': 'обрезать_видео вырезать_видео trim_video cut_video скрины снимки фото клипы видео записи галерея captures clips videos recordings gallery photos pictures',
  'dl.title': 'обновить_игры обновления_игр update_games скачивание качается скачать очередь пауза прогресс download downloading queue pause progress',
  'dsk.title': 'другой_диск перенести_игру another_drive move_game место свободное память ssd hdd освободить очистить почистить удалить_игру удалить мало_места нет_места uninstall_game размер занимает диск drive storage free clear uninstall size full disc hard',
  'set.cat.notifications': 'сообщения новости колокольчик messages news bell',
  // the library
  'lib.installed': 'библиотека мои_игры все список установленная library my_games all_games list',
  'lf.title': '=сортировка =фильтры =filters =sort сортировать упорядочить по_алфавиту отфильтровать отобрать жанр жанры вдвоем на_двоих двоих кооператив кооп совместная один_экран sorting sort_by filter genre genres for_two two_player co_op coop local_coop split_screen',
  'lib.all': 'библиотека все_игры установить_игру скачать_игру install_game download_game установить скачать не установленные купил покупки полный library install download not owned purchased bought every',
  'lib.favorites': 'избранные любимые отмеченные favorites favourite favorite library starred',
  'lib.hidden': 'спрятанные скрыл показать найти игры library show find games',
  'cg.add': 'своя сторонняя пиратская exe ярлык файл эмулятор вручную custom own file shortcut manually emulator',
  'fs.menu': 'папку каталог эмулятор эмуляторы ромы сканировать scan directory emulator emulators roms',
  // the store
  'store.wishlist': 'желаемое вишлист хочу ждать цену wish want list price',
  'store.free': 'бесплатные халява раздача даром epic freebies giveaway games',
  'store.deals': 'распродажа акции дешёвые выгодно sale discount discounts cheap offers',
  'store.catalog': 'магазин купить_игру новые_игры buy_game купить новинки найти store shop buy browse new catalogue',
  'rk.place': 'ключ код промокод активация ввести ваучер steam key code promo activate voucher enter',
  // the computer and Hex itself
  'couch.sleep': 'сон уснуть усыпить ждущий после загрузки компьютер таймер sleep suspend after download timer pc computer',
  'couch.shutdown': 'компьютер пк выключение отключить питание после загрузки turn off power pc computer after download выключить_компьютер turn_off_pc',
  'couch.restart': 'компьютер пк перезагрузка перезапустить ребут reboot pc computer',
  'couch.volume': 'звук громче тише музыка sound audio louder quieter mute volume',
  'couch.output': 'звук наушники колонки динамики телевизор sound audio headphones speakers headset device',
  'upd.place': 'обновление обновить обновления версия новая проверить update updates version new check upgrade',

  // what can be done with a game
  'play.install': 'скачать поставить загрузить инсталлировать download get',
  'menu.uninstall': 'стереть снести деинсталлировать игру uninstall delete remove game',
  'dl.move': 'переместить переезд игру другой диск папку ssd move transfer game relocate drive disk',
  'sv.title': 'сохранение сейв сейвы восстановить вернуть копия игры игру save saved backup restore recover game',
  'mods.title': 'модификации мод mod modding workshop',
  'ed.title': 'обложка обложку постер арт картинка картинку сменить поменять изменить переименовать название cover poster artwork art image picture change rename',
  'mg.opts': 'аргументы ключи опции запуск командная строка exe launch options arguments command line parameters',
  'gs.title': 'разрешение hdr герцы частота монитор игры громкость resolution refresh rate hz monitor game',
  'trb.row': 'починить сломалась repair fix broken не_запускается не_работает зависла закрыть_игру выйти_игры перестать_ждать stop_game quit_game close_game wont_start not_working stuck',
  'menu.verify': 'проверка целостность починить сломалась integrity repair fix broken check',
  'menu.folder': 'папка файлы где лежит установлена folder files location directory browse',
  'my.rating': 'оценить звёзды оценка поставить rate stars score',
  'my.note': 'записка записать пометка notes memo',
  'menu.hide': 'спрятать убрать скрыть игру hide game remove',
  'menu.statusColl': 'коллекция коллекцию добавить избранное закрепить пройдена пройдено бросил папка категория collection add favorite favourite pin finished completed category tag',
  'det.tro': 'ачивки достижения achievements',
  'help.title': 'гайд прохождение помощь подсказка карта секреты застрял как пройти guide walkthrough wiki map tips stuck',
  'sw.row': 'аккаунт сменить переключить другой switch change another',
  'fam.allowGame': 'разрешить игру ребенок детям дети родительский контроль allow game child kids parental control',
  'cp.join': 'дубликат дубль повтор одинаковые копии объединить duplicate double merge copies twice',
};

/** Words that say nothing about what is meant. */
export const FILLER = new Set(('как где что это мне мой моя мои мою я хочу нужно надо можно ли в во на с со к ко из от до для и или по у о об не а же бы сделать открыть открой зайти настроить настройка настройки изменить '
  + 'how do i to the a an my me is are can what where in on at of for with and or it make set setting settings open go please want need hex launcher лаунчере хекс change поменять сменить this').split(' '));

/** Said before the name of a game that is meant itself: "играть hades", "buy hades". */
export const VERBS = new Set('играть поиграть сыграть запустить запусти включить открыть открой найти найди купить скачать установить поставить загрузить страница игра игру play launch start run open find search buy get install download page game'.split(' '));

/** "играть hades", "buy hades": the name that is left when the verbs are gone, or ''. */
export function nameIn(query) {
  const all = query.trim().split(/\s+/), left = all.filter((w) => !VERBS.has(normalize(w)) && !FILLER.has(normalize(w)));
  return left.length && all.some((w) => VERBS.has(normalize(w))) ? left.join(' ') : '';
}
