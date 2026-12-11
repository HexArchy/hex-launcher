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
  'play.quit': 'Выйти из игры', 'quit.ask': 'Игра не закрывается. Закрыть принудительно?', 'quit.force': 'Закрыть принудительно', 'quit.wait': 'Подождать',
  'toast.quitNothing': 'Не нашёл процессов игры', 'toast.quitFail': 'Не удалось закрыть игру', 'toast.quitStill': 'Игра всё ещё работает',
  'fmt.unknown': 'Неизвестно', 'size.approx': '≈ {s}',
  'det.loading': 'Загружаю данные Steam...', 'det.noData': 'Нет данных в Steam', 'det.fail': 'Не удалось загрузить данные Steam',
  'det.about': 'Описание', 'det.full': 'Показать полностью', 'det.short': 'Свернуть', 'det.developer': 'Разработчик', 'det.publisher': 'Издатель',
  'det.release': 'Дата выхода', 'det.genres': 'Жанры', 'det.trailers': 'Трейлеры', 'det.screens': 'Скриншоты', 'det.reviews': 'Обзоры',
  'det.positive': '{p}% положительных', 'det.total': 'всего {n}', 'det.hours': '{h} ч в игре', 'det.up': 'Рекомендует', 'det.down': 'Не рекомендует',
  'det.mute': 'Включить звук', 'det.unmute': 'Выключить звук', 'det.close': 'Закрыть', 'det.noReviews': 'Обзоров пока нет', 'det.openBrowser': 'Открываю трейлер в браузере',
  'det.hint': 'Вниз: подробности',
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
  'lib.title': 'Библиотека игр', 'lib.installed': 'Только установленные', 'lib.all': 'Все купленные', 'lib.favorites': 'Избранное',
  'lib.sort': 'Сортировка', 'lib.launcher': 'Лаунчер', 'lib.allLaunchers': 'Все',
  'sort.recent': 'Недавние', 'sort.name': 'По названию', 'sort.time': 'По времени в игре', 'sort.size': 'По размеру',
  'lib.emptyInstalled': 'Установленных игр пока нет', 'lib.emptyAll': 'Игр не найдено', 'lib.emptyFav': 'В избранном пока ничего нет',
  'lib.notInstalled': 'Не установлена',
  // search
  'search.placeholder': 'Поиск игр', 'search.none': 'Ничего не найдено',
  // settings
  'set.title': 'Настройки', 'set.back': 'Назад', 'set.on': 'Вкл', 'set.off': 'Выкл',
  'set.cat.launchers': 'Лаунчеры', 'set.cat.pictures': 'Картинки', 'set.cat.language': 'Язык', 'set.cat.window': 'Окно и запуск',
  'set.cat.library': 'Библиотека', 'set.cat.setup': 'Мастер настройки', 'set.cat.quit': 'Закрыть Hex Launcher',
  'set.cat.launchersHint': 'Какие лаунчеры показывать', 'set.cat.picturesHint': 'Обложки, фоны и нейросеть',
  'set.cat.languageHint': 'Язык интерфейса', 'set.cat.windowHint': 'Полный экран и автозапуск',
  'set.cat.libraryHint': 'Обновление и скрытые игры', 'set.cat.setupHint': 'Пройти первые шаги ещё раз',
  'set.l.intro': 'Выключенный лаунчер скрывается из Hex Launcher. Игры и сами лаунчеры не затрагиваются.',
  'set.l.games': '{n} {w}', 'set.l.noGames': 'игр нет', 'set.l.missing': 'Не найден на этом компьютере',
  'set.l.rescan': 'Найти лаунчеры заново', 'set.l.none': 'Лаунчеры не найдены. Установите лаунчер и нажмите «Найти лаунчеры заново».',
  'set.p.steam': 'Скачивать обложки и фоны из Steam', 'set.p.steamHint': 'Передаётся только номер игры: без аккаунта и личных данных.',
  'set.p.ai': 'Улучшать картинки нейросетью', 'set.p.aiHint': 'Увеличивает фоны низкого разрешения на вашей видеокарте. Нужна поддержка Vulkan.',
  'set.p.comp': 'Компонент Real-ESRGAN', 'set.p.compFacts': 'Около {mb} МБ, скачивается с GitHub, проверяется по контрольной сумме.',
  'set.p.absent': 'Не установлен', 'set.p.ready': 'Установлен', 'set.p.busy': 'Скачивается: {p}%', 'set.p.failed': 'Не удалось скачать',
  'set.p.install': 'Скачать', 'set.p.cancel': 'Отменить', 'set.p.retry': 'Повторить', 'set.p.remove': 'Удалить',
  'set.p.removeHint': 'Удалить компонент с компьютера', 'set.p.needComp': 'Сначала нужно скачать компонент',
  'set.lang.auto': 'Как в Windows', 'set.lang.note': 'Интерфейс перезагрузится после выбора.',
  'set.w.fullscreen': 'Во весь экран', 'set.w.fullscreenHint': 'F11 переключает в любой момент, выбор запоминается.',
  'set.w.autostart': 'Запускать вместе с Windows', 'set.w.autostartHint': 'Hex Launcher откроется после входа в систему.',
  'set.w.motion': 'Меньше анимации', 'set.w.motionHint': 'Убирает плавные переходы и движение фона.',
  'set.lib.rescan': 'Обновлять библиотеку при запуске', 'set.lib.hidden': 'Показывать скрытые игры',
  'set.lib.refresh': 'Обновить библиотеку сейчас', 'set.lib.scanning': 'Сканирую...',
  'set.setup.run': 'Пройти настройку заново', 'set.setup.hint': 'Язык, лаунчеры, картинки и окно. Игры и данные не удаляются.',
  // toast / actions
  'toast.playFail': 'Не удалось запустить «{t}»', 'toast.installOpen': 'Открываю установку «{t}»', 'toast.installLauncher': 'Лаунчер открыт: установите «{t}» там', 'toast.installFail': 'Не удалось открыть установку «{t}»',
  'toast.launcherFail': 'Не удалось открыть {app}', 'toast.folderFail': 'Папка игры недоступна', 'toast.favFail': 'Не удалось изменить избранное',
  'toast.hidden': '«{t}» скрыта из библиотеки', 'toast.unhidden': '«{t}» снова видна', 'toast.hideFail': 'Не удалось изменить видимость',
  'notice.restored': 'Файл данных «{f}» был повреждён и восстановлен из резервной копии. Повреждённая копия сохранена рядом.', 'notice.reset': 'Файл данных «{f}» был повреждён и начат заново. Повреждённая копия сохранена рядом (.corrupt).',
  'toast.refreshed': 'Библиотека обновлена', 'toast.refreshFail': 'Не удалось обновить библиотеку', 'toast.saveFail': 'Не удалось сохранить настройки',
  'toast.compFail': 'Не удалось загрузить компонент', 'fatal': 'Не удалось запустить интерфейс:',
  // launchers
  'src.custom': 'Свои игры', 'src.customShort': 'Свои', 'app.custom': 'лаунчер',
  // wizard
  'wz.q.noVulkan': 'На этом компьютере не найден Vulkan, поэтому нейросеть работать не сможет.', 'wz.r.offline': 'Нет соединения с интернетом: картинки догрузятся позже, когда он появится.', 'wz.r.error': 'Не всё получилось: {e}',
  'set.about': 'Hex Launcher {v}', 'set.dataDir': 'Данные: {dir}', 'toast.autostartFail': 'Не удалось включить автозапуск', 'set.p.noVulkan': 'Vulkan не найден: нейросеть работать не сможет',
  'wz.skipAll': 'Пропустить настройку', 'wz.next': 'Далее', 'wz.back': 'Назад', 'wz.skip': 'Пропустить', 'wz.later': 'Не сейчас', 'wz.step': 'Шаг {i} из {n}',
  'wz.hint': 'Стрелки: выбор. Enter: подтвердить. Esc: назад.',
  'wz.w.title': 'Добро пожаловать', 'wz.w.text': 'Hex Launcher собирает игры из всех ваших лаунчеров на одном экране. Настройка займёт минуту, любой шаг можно пропустить.',
  'wz.w.lang': 'Язык интерфейса',
  'wz.l.title': 'Ваши лаунчеры', 'wz.l.text': 'Hex Launcher читает списки игр и ничего не запускает без вашей команды. Войти в аккаунты можно на следующем шаге, по желанию.',
  'wz.l.scanning': 'Ищу лаунчеры...', 'wz.l.games': '{n} {w}', 'wz.l.noGames': 'игр пока нет',
  'wz.l.missing': 'Не найдены на этом компьютере: {list}.', 'wz.l.none': 'Ни одного лаунчера не нашлось. Установите любой и нажмите «Найти заново».',
  'wz.l.rescan': 'Найти заново', 'wz.l.on': 'Показывать', 'wz.l.off': 'Скрыто',
  'wz.p.title': 'Перенос из Playnite', 'wz.p.text': 'На этом компьютере есть Playnite. Если вы им пользовались, Hex Launcher может подхватить оттуда:',
  'wz.p.games': 'список игр', 'wz.p.time': 'время в игре и дату последнего запуска', 'wz.p.covers': 'обложки и фоны',
  'wz.p.safe': 'Playnite не меняется: данные только читаются.', 'wz.p.do': 'Перенести', 'wz.p.busy': 'Переношу...',
  'wz.p.done': 'Готово: перенесено игр {n}.', 'wz.p.fail': 'Не удалось перенести.', 'wz.p.retry': 'Повторить', 'wz.p.skip': 'Не переносить',
  'wz.q.title': 'Качество картинки', 'wz.q.text': 'Игры показываются на весь экран, поэтому картинки важны. Hex Launcher берёт то, что уже есть на компьютере, и может докачать лучшее.',
  'wz.q.steam': 'Докачивать обложки и фоны из Steam', 'wz.q.steamHint': 'Передаётся только номер игры: без аккаунта и личных данных.',
  'wz.q.ai': 'Улучшать картинки нейросетью', 'wz.q.aiHint': 'Не обязательно, по умолчанию выключено. Скачивается около {mb} МБ с GitHub (Real‑ESRGAN). Работает на вашей видеокарте, нужна поддержка Vulkan.',
  'wz.q.busy': 'Скачиваю: {p}%', 'wz.q.ready': 'Установлено. Фоны будут улучшаться в фоновом режиме.', 'wz.q.cancel': 'Отменить', 'wz.q.retry': 'Повторить',
  'wz.q.cancelled': 'Скачивание отменено.', 'wz.q.failed': 'Не удалось скачать.',
  'wz.win.title': 'Как открывать Hex Launcher?', 'wz.win.text': 'Это можно изменить в любой момент: F11 переключает полный экран.',
  'wz.win.full': 'Во весь экран', 'wz.win.fullHint': 'Как на консоли', 'wz.win.window': 'В окне', 'wz.win.windowHint': 'Размер и место запоминаются',
  'wz.win.auto': 'Запускать вместе с Windows', 'wz.win.autoHint': 'Откроется после входа в систему',
  'wz.r.title': 'Готовлю библиотеку', 'wz.r.text': 'Это можно не ждать: всё продолжится в фоне.',
  'wz.r.scan': 'Ищу игры', 'wz.r.found': 'Найдено игр: {n}', 'wz.r.scanFail': 'Не удалось просмотреть библиотеку. Это можно повторить в настройках.',
  'wz.r.art': 'Картинки подтянутся в фоне', 'wz.r.artN': 'Загружено {done} из {total}', 'wz.r.artOff': 'Скачивание картинок выключено.',
  'wz.r.bg': 'Продолжить в фоне', 'wz.r.doneTitle': 'Всё готово',
  'wz.r.doneText': 'Управление: стрелки и Enter, Esc назад, F11 полный экран. Просто начните печатать, чтобы найти игру. Геймпад: A играть, B назад, LB и RB переключают лаунчеры.',
  'wz.r.open': 'Начать',
  'err.offline': 'Нет соединения с интернетом. Проверьте подключение и попробуйте ещё раз.',
  'err.blocked': 'Сервер не отвечает. Возможно, его блокирует антивирус, брандмауэр или сеть.',
  'err.checksum': 'Файл скачался повреждённым и был отброшен. Попробуйте ещё раз.',
  'err.disk': 'Не хватает места на диске или нет доступа к папке.',
  'err.other': 'Что-то пошло не так. Попробуйте ещё раз.',
  // accounts
  'set.cat.accounts': 'Аккаунты', 'set.cat.accountsHint': 'Вход в магазины и купленные игры',
  'wz.a.title': 'Аккаунты', 'wz.a.text': 'Войдите в магазины, чтобы видеть и купленные, но не установленные игры. Всё по желанию.',
  'acc.privacy': 'Вход — на сайте самого магазина. Hex Launcher не видит пароль; хранит только ключ доступа, зашифрованный Windows, на этом ПК.',
  'acc.none': 'Список аккаунтов сейчас недоступен.', 'acc.beta': 'бета',
  'acc.out': 'Не вошли', 'acc.signingIn': 'Жду вход в окне магазина...', 'acc.in': 'Вошли как {name}', 'acc.inN': 'Вошли как {name}, {n} {w}',
  'acc.syncing': 'Вошли как {name}, обновляю список...', 'acc.expired': 'Нужно войти снова', 'acc.expiredKeep': 'Игры остаются в библиотеке',
  'acc.unsupported': 'Игры видны, когда установлены', 'acc.local': 'в клиенте Steam: {name}',
  'acc.signIn': 'Войти', 'acc.signInAgain': 'Войти снова', 'acc.signOut': 'Выйти', 'acc.cancel': 'Отмена', 'acc.refresh': 'Обновить список',
  'acc.openLauncher': 'Открыть лаунчер', 'acc.download': 'Скачать лаунчер', 'acc.signOutOf': 'Выйти из {name}',
  'acc.err.timeout': 'Время ожидания входа вышло', 'acc.err.window': 'Не удалось открыть окно входа', 'acc.err.ea': 'EA пока не отдал список игр (бета). Попробуйте позже',
  'acc.err.sync': 'Не удалось обновить список игр', 'acc.err.other': 'Не удалось войти. Попробуйте ещё раз',
  'acc.err.network': 'Нет связи с магазином. Список обновится позже', 'acc.err.rate': 'Магазин просит подождать. Попробуйте позже',
  'acc.err.partial': 'Список получен не полностью, уже известные игры остались', 'acc.err.expired': 'Сеанс закончился, нужно войти снова',
  'acc.err.signin': 'Магазин не принял вход. Попробуйте ещё раз',
  'acc.err.locked': 'Выход не завершён: папка сеанса занята. Закройте окна магазина и попробуйте снова',
  'toast.signedIn': 'Вошли в {name}', 'toast.signedOut': 'Вышли из {name}', 'toast.accFail': 'Не удалось выполнить действие с аккаунтом', 'toast.downloadFail': 'Не удалось открыть страницу загрузки',
  // store (Магазин)
  'tab.games': 'Игры', 'tab.store': 'Магазин', 'tab.storeNew': '(есть новое)', 'top.sections': 'Разделы', 'lib.source': 'Источник',
  'store.wishlist': 'Желаемое', 'store.free': 'Бесплатно', 'store.deals': 'Скидки',
  'store.heroDrop': 'Подешевело: {title}', 'store.heroLow': 'Минимум за год: {title}', 'store.heroFree': 'Бесплатно: {title}',
  'store.open': 'Открыть', 'store.emptyWish': 'В списке желаемого пока ничего нет', 'store.emptyWishHint': 'Добавьте игру с её страницы в магазине: здесь появятся скидки на неё.',
  'store.importSteam': 'Импорт из Steam', 'store.addSearch': 'Добавить через поиск',
  'store.importOk': 'Добавлено из Steam: {n}', 'store.importNone': 'Новых игр в списке Steam нет', 'store.importPrivate': 'Профиль Steam закрыт или список пуст',
  'store.importNoSteam': 'Войдите в Steam в настройках, чтобы импортировать список', 'store.importFail': 'Не удалось получить список Steam',
  'store.claimEpic': 'Забрать в Epic ↗', 'store.freeUntil': 'до {date}', 'store.freeFrom': 'с {date}', 'store.freeSoon': 'Скоро бесплатно', 'store.freeNow': 'Бесплатно сейчас',
  'store.mystery': 'Загадочная игра', 'store.noFree': 'Сейчас бесплатных игр нет', 'store.noDeals': 'Скидок для вашего региона нет',
  'store.owned': 'В библиотеке', 'store.ownedHint': 'Эта игра уже у вас: покупать не нужно',
  'store.best': 'Лучшая цена для вашего региона', 'store.noBest': 'Подходящих предложений для региона {region} нет',
  'store.typeKey': 'ключ', 'store.typeGift': 'гифт', 'store.typeOfficial': 'официально',
  'store.steamPrice': 'Цена в Steam ({region})', 'store.goodPrice': 'Сейчас хорошая цена', 'store.atLow': 'Минимум за всё время наблюдения',
  'store.yearLow': 'Минимум за год: {price}', 'store.noHistory': 'История цены копится с момента добавления в желаемое',
  'store.platiTitle': 'Предложения на plati.ru', 'store.openPlati': 'Открыть на plati.ru ↗', 'store.openStore': 'Открыть в магазине ↗',
  'store.regions': 'Другие регионы Steam: для справки (нельзя купить с аккаунта {region})',
  'store.noData': 'нет данных', 'store.platiNoData': 'plati.ru не ответил', 'store.platiNone': 'Подходящих предложений на plati.ru не найдено',
  'store.hiddenOffers': 'Скрыто сомнительных предложений: {n}', 'store.official': 'Официальные магазины',
  'store.age': 'обновлено {n} {u} назад', 'store.ageNow': 'обновлено только что', 'au.min': 'мин', 'au.h': 'ч', 'au.d': 'дн',
  'store.rates': '≈, курс ЦБ от {date}', 'store.sold': 'продаж: {n}', 'store.sellerGood': '{p}% положит.', 'store.regionsOf': 'регион: {r}', 'store.regionUnknown': 'регион не указан',
  'store.addWish': 'В желаемое', 'store.removeWish': 'Убрать из желаемого',
  'store.offline': 'Нет связи: показаны сохранённые данные', 'store.loading': 'Загружаю...', 'store.pageFail': 'Не удалось загрузить страницу игры',
  'store.free0': 'Бесплатно', 'store.discount': '-{n}%', 'store.lowNote': 'Минимум', 'store.sec.reference': 'Справка',
  'store.menu.open': 'Страница игры', 'store.menu.web': 'Открыть в магазине ↗', 'store.menu.epic': 'Забрать в Epic ↗',
  'store.openFail': 'Не удалось открыть ссылку', 'store.wishAdded': 'Добавлено в желаемое', 'store.wishRemoved': 'Убрано из желаемого',
  'search.inLibrary': 'В библиотеке', 'search.inStore': 'В магазине', 'search.storeNone': 'В магазине ничего нет', 'search.storeLoading': 'Ищу в магазине...',
  'set.cat.shop': 'Магазин', 'set.cat.shopHint': 'Регион цен и предложения', 'set.shop.region': 'Регион магазина',
  'set.shop.regionHint': 'Цены и скидки показываются для покупки с аккаунта этого региона.', 'set.shop.risky': 'Скрывать сомнительных продавцов',
  'set.shop.riskyHint': 'Продавцы с низкой долей положительных отзывов и аккаунты вместо ключей не показываются.',
  'set.shop.note': 'Покупка всегда происходит на сайте магазина: приложение только показывает цены.',
};

const en = {
  'tab.all': 'All', 'top.search': 'Search', 'top.settings': 'Settings', 'top.fullscreen': 'Full screen', 'top.window': 'Windowed',
  'top.launchers': 'Launchers', 'win.min': 'Minimise', 'win.max': 'Maximise', 'win.restore': 'Restore', 'win.close': 'Close',
  'home.games': 'Games', 'tile.launcher': 'Launcher', 'tile.library': 'Library', 'home.libraryTitle': 'Game Library',
  'home.launchers': 'Launchers', 'home.openApp': 'Open {app}', 'home.gamesCount': '{n} {games}', 'home.more': 'More',
  'home.empty': 'No games found yet', 'home.emptyHint': 'Open the library or run the setup wizard from settings',
  'play.quit': 'Quit game', 'quit.ask': 'The game is not closing. Force close it?', 'quit.force': 'Force close', 'quit.wait': 'Keep waiting',
  'toast.quitNothing': 'No game processes found', 'toast.quitFail': 'Could not close the game', 'toast.quitStill': 'The game is still running',
  'fmt.unknown': 'Unknown', 'size.approx': '≈ {s}',
  'det.loading': 'Loading Steam data...', 'det.noData': 'No data in Steam', 'det.fail': 'Could not load Steam data',
  'det.about': 'About', 'det.full': 'Show full text', 'det.short': 'Collapse', 'det.developer': 'Developer', 'det.publisher': 'Publisher',
  'det.release': 'Release date', 'det.genres': 'Genres', 'det.trailers': 'Trailers', 'det.screens': 'Screenshots', 'det.reviews': 'Reviews',
  'det.positive': '{p}% positive', 'det.total': '{n} in total', 'det.hours': '{h} h played', 'det.up': 'Recommended', 'det.down': 'Not recommended',
  'det.mute': 'Unmute', 'det.unmute': 'Mute', 'det.close': 'Close', 'det.noReviews': 'No reviews yet', 'det.openBrowser': 'Opening the trailer in your browser',
  'det.hint': 'Down: details',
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
  'lib.title': 'Game Library', 'lib.installed': 'Installed only', 'lib.all': 'All owned', 'lib.favorites': 'Favourites',
  'lib.sort': 'Sort', 'lib.launcher': 'Launcher', 'lib.allLaunchers': 'All',
  'sort.recent': 'Recent', 'sort.name': 'By name', 'sort.time': 'By time played', 'sort.size': 'By size',
  'lib.emptyInstalled': 'No installed games yet', 'lib.emptyAll': 'No games found', 'lib.emptyFav': 'No favourites yet',
  'lib.notInstalled': 'Not installed',
  'search.placeholder': 'Search games', 'search.none': 'Nothing found',
  'set.title': 'Settings', 'set.back': 'Back', 'set.on': 'On', 'set.off': 'Off',
  'set.cat.launchers': 'Launchers', 'set.cat.pictures': 'Pictures', 'set.cat.language': 'Language', 'set.cat.window': 'Window and startup',
  'set.cat.library': 'Library', 'set.cat.setup': 'Setup wizard', 'set.cat.quit': 'Quit Hex Launcher',
  'set.cat.launchersHint': 'Which launchers to show', 'set.cat.picturesHint': 'Covers, backgrounds and the neural network',
  'set.cat.languageHint': 'Interface language', 'set.cat.windowHint': 'Full screen and autostart',
  'set.cat.libraryHint': 'Refresh and hidden games', 'set.cat.setupHint': 'Go through the first steps again',
  'set.l.intro': 'A launcher that is switched off is hidden in Hex Launcher. Your games and the launchers themselves are not touched.',
  'set.l.games': '{n} {w}', 'set.l.noGames': 'no games', 'set.l.missing': 'Not found on this computer',
  'set.l.rescan': 'Look for launchers again', 'set.l.none': 'No launchers found. Install one and choose "Look for launchers again".',
  'set.p.steam': 'Download covers and backgrounds from Steam', 'set.p.steamHint': 'Only the game number is sent: no account, no personal data.',
  'set.p.ai': 'Enhance pictures with a neural network', 'set.p.aiHint': 'Upscales low-resolution backgrounds on your own graphics card. Needs Vulkan support.',
  'set.p.comp': 'Real-ESRGAN component', 'set.p.compFacts': 'About {mb} MB, downloaded from GitHub and checked against a checksum.',
  'set.p.absent': 'Not installed', 'set.p.ready': 'Installed', 'set.p.busy': 'Downloading: {p}%', 'set.p.failed': 'Download failed',
  'set.p.install': 'Download', 'set.p.cancel': 'Cancel', 'set.p.retry': 'Try again', 'set.p.remove': 'Remove',
  'set.p.removeHint': 'Delete the component from this computer', 'set.p.needComp': 'Download the component first',
  'set.lang.auto': 'Same as Windows', 'set.lang.note': 'The interface reloads after you choose.',
  'set.w.fullscreen': 'Full screen', 'set.w.fullscreenHint': 'F11 switches at any time, the choice is remembered.',
  'set.w.autostart': 'Start with Windows', 'set.w.autostartHint': 'Hex Launcher opens after you sign in.',
  'set.w.motion': 'Reduce motion', 'set.w.motionHint': 'Removes smooth transitions and background movement.',
  'set.lib.rescan': 'Rescan library on start', 'set.lib.hidden': 'Show hidden games',
  'set.lib.refresh': 'Refresh library now', 'set.lib.scanning': 'Scanning...',
  'set.setup.run': 'Run the setup again', 'set.setup.hint': 'Language, launchers, pictures and window. Games and data are kept.',
  'toast.playFail': 'Could not start "{t}"', 'toast.installOpen': 'Opening the installer for "{t}"', 'toast.installLauncher': 'The launcher is open: install "{t}" from there', 'toast.installFail': 'Could not open the installer for "{t}"',
  'toast.launcherFail': 'Could not open {app}', 'toast.folderFail': 'The game folder is not available', 'toast.favFail': 'Could not change favourites',
  'toast.hidden': '"{t}" hidden from the library', 'toast.unhidden': '"{t}" is visible again', 'toast.hideFail': 'Could not change visibility',
  'notice.restored': 'The data file "{f}" was damaged and restored from its backup. The damaged copy was kept next to it.', 'notice.reset': 'The data file "{f}" was damaged and started afresh. The damaged copy was kept next to it (.corrupt).',
  'toast.refreshed': 'Library updated', 'toast.refreshFail': 'Could not refresh the library', 'toast.saveFail': 'Could not save settings',
  'toast.compFail': 'Could not download the component', 'fatal': 'The interface could not start:',
  'src.custom': 'My games', 'src.customShort': 'Mine', 'app.custom': 'the launcher',
  'wz.q.noVulkan': 'Vulkan was not found on this computer, so the neural network cannot run.', 'wz.r.offline': 'No internet connection: pictures will be fetched later, once it is back.', 'wz.r.error': 'Not everything worked: {e}',
  'set.about': 'Hex Launcher {v}', 'set.dataDir': 'Data: {dir}', 'toast.autostartFail': 'Could not turn on autostart', 'set.p.noVulkan': 'Vulkan not found: the neural network cannot run',
  'wz.skipAll': 'Skip setup', 'wz.next': 'Next', 'wz.back': 'Back', 'wz.skip': 'Skip', 'wz.later': 'Not now', 'wz.step': 'Step {i} of {n}',
  'wz.hint': 'Arrows: choose. Enter: confirm. Esc: back.',
  'wz.w.title': 'Welcome', 'wz.w.text': 'Hex Launcher puts the games from all your launchers on one screen. Setup takes a minute and every step can be skipped.',
  'wz.w.lang': 'Interface language',
  'wz.l.title': 'Your launchers', 'wz.l.text': 'Hex Launcher reads game lists and starts nothing without your command. You can sign in to your accounts on the next step, if you like.',
  'wz.l.scanning': 'Looking for launchers...', 'wz.l.games': '{n} {w}', 'wz.l.noGames': 'no games yet',
  'wz.l.missing': 'Not found on this computer: {list}.', 'wz.l.none': 'No launchers found. Install any of them and choose "Look again".',
  'wz.l.rescan': 'Look again', 'wz.l.on': 'Shown', 'wz.l.off': 'Hidden',
  'wz.p.title': 'Import from Playnite', 'wz.p.text': 'Playnite is installed on this computer. If you used it, Hex Launcher can take over:',
  'wz.p.games': 'your list of games', 'wz.p.time': 'time played and last played dates', 'wz.p.covers': 'covers and backgrounds',
  'wz.p.safe': 'Playnite is not changed: its data is only read.', 'wz.p.do': 'Import', 'wz.p.busy': 'Importing...',
  'wz.p.done': 'Done: {n} games imported.', 'wz.p.fail': 'The import did not work.', 'wz.p.retry': 'Try again', 'wz.p.skip': 'Do not import',
  'wz.q.title': 'Picture quality', 'wz.q.text': 'Games are shown full screen, so pictures matter. Hex Launcher uses what is already on this computer and can fetch better ones.',
  'wz.q.steam': 'Fetch covers and backgrounds from Steam', 'wz.q.steamHint': 'Only the game number is sent: no account, no personal data.',
  'wz.q.ai': 'Enhance pictures with a neural network', 'wz.q.aiHint': 'Optional, off by default. Downloads about {mb} MB from GitHub (Real‑ESRGAN). Runs on your own graphics card and needs Vulkan support.',
  'wz.q.busy': 'Downloading: {p}%', 'wz.q.ready': 'Installed. Backgrounds will be enhanced in the background.', 'wz.q.cancel': 'Cancel', 'wz.q.retry': 'Try again',
  'wz.q.cancelled': 'Download cancelled.', 'wz.q.failed': 'The download failed.',
  'wz.win.title': 'How should Hex Launcher open?', 'wz.win.text': 'You can change this at any time: F11 toggles full screen.',
  'wz.win.full': 'Full screen', 'wz.win.fullHint': 'Like a console', 'wz.win.window': 'Window', 'wz.win.windowHint': 'Size and place are remembered',
  'wz.win.auto': 'Start with Windows', 'wz.win.autoHint': 'Opens after you sign in',
  'wz.r.title': 'Preparing your library', 'wz.r.text': 'No need to wait: everything carries on in the background.',
  'wz.r.scan': 'Looking for games', 'wz.r.found': 'Games found: {n}', 'wz.r.scanFail': 'The library could not be scanned. You can try again in settings.',
  'wz.r.art': 'Pictures arrive in the background', 'wz.r.artN': '{done} of {total} downloaded', 'wz.r.artOff': 'Picture download is switched off.',
  'wz.r.bg': 'Continue in the background', 'wz.r.doneTitle': 'All set',
  'wz.r.doneText': 'Controls: arrows and Enter, Esc to go back, F11 for full screen. Just start typing to find a game. Gamepad: A play, B back, LB and RB switch launchers.',
  'wz.r.open': 'Get started',
  'err.offline': 'No internet connection. Check your connection and try again.',
  'err.blocked': 'The server does not answer. An antivirus, firewall or the network may be blocking it.',
  'err.checksum': 'The file arrived damaged and was discarded. Please try again.',
  'err.disk': 'Not enough disk space, or the folder is not accessible.',
  'err.other': 'Something went wrong. Please try again.',
  // accounts
  'set.cat.accounts': 'Accounts', 'set.cat.accountsHint': 'Store sign-in and purchased games',
  'wz.a.title': 'Accounts', 'wz.a.text': 'Sign in to your stores to also see games you bought but have not installed. All optional.',
  'acc.privacy': 'You sign in on the store\'s own website. Hex Launcher never sees your password; it keeps only an access key, encrypted by Windows, on this PC.',
  'acc.none': 'The account list is not available right now.', 'acc.beta': 'beta',
  'acc.out': 'Not signed in', 'acc.signingIn': 'Waiting for sign-in in the store window...', 'acc.in': 'Signed in as {name}', 'acc.inN': 'Signed in as {name}, {n} {w}',
  'acc.syncing': 'Signed in as {name}, updating the list...', 'acc.expired': 'Sign in again', 'acc.expiredKeep': 'Games stay in the library',
  'acc.unsupported': 'Games show up once installed', 'acc.local': 'in the Steam client: {name}',
  'acc.signIn': 'Sign in', 'acc.signInAgain': 'Sign in again', 'acc.signOut': 'Sign out', 'acc.cancel': 'Cancel', 'acc.refresh': 'Refresh the list',
  'acc.openLauncher': 'Open launcher', 'acc.download': 'Download the launcher', 'acc.signOutOf': 'Sign out of {name}',
  'acc.err.timeout': 'Sign-in took too long and was stopped', 'acc.err.window': 'Could not open the sign-in window', 'acc.err.ea': 'EA did not return the game list (beta). Try again later',
  'acc.err.sync': 'Could not update the game list', 'acc.err.other': 'Could not sign in. Please try again',
  'acc.err.network': 'Cannot reach the store. The list will update later', 'acc.err.rate': 'The store asks to wait. Try again later',
  'acc.err.partial': 'The list came in only partly; the games already known were kept', 'acc.err.expired': 'The session ended, sign in again',
  'acc.err.signin': 'The store did not accept the sign-in. Please try again',
  'acc.err.locked': 'Sign-out is not finished: the session folder is in use. Close the store windows and try again',
  'toast.signedIn': 'Signed in to {name}', 'toast.signedOut': 'Signed out of {name}', 'toast.accFail': 'The account action failed', 'toast.downloadFail': 'Could not open the download page',
  // store
  'tab.games': 'Games', 'tab.store': 'Store', 'tab.storeNew': '(something new)', 'top.sections': 'Sections', 'lib.source': 'Source',
  'store.wishlist': 'Wishlist', 'store.free': 'Free', 'store.deals': 'Deals',
  'store.heroDrop': 'Price drop: {title}', 'store.heroLow': 'Yearly low: {title}', 'store.heroFree': 'Free: {title}',
  'store.open': 'Open', 'store.emptyWish': 'Your wishlist is empty', 'store.emptyWishHint': 'Add a game from its store page: its discounts will show up here.',
  'store.importSteam': 'Import from Steam', 'store.addSearch': 'Add via search',
  'store.importOk': 'Added from Steam: {n}', 'store.importNone': 'No new games in your Steam list', 'store.importPrivate': 'The Steam profile is private or the list is empty',
  'store.importNoSteam': 'Sign in to Steam in Settings to import the list', 'store.importFail': 'Could not get the Steam list',
  'store.claimEpic': 'Claim on Epic ↗', 'store.freeUntil': 'until {date}', 'store.freeFrom': 'from {date}', 'store.freeSoon': 'Free soon', 'store.freeNow': 'Free now',
  'store.mystery': 'Mystery game', 'store.noFree': 'No free games right now', 'store.noDeals': 'No deals for your region',
  'store.owned': 'In library', 'store.ownedHint': 'You already own this game: no need to buy it',
  'store.best': 'Best price for your region', 'store.noBest': 'No suitable offers for region {region}',
  'store.typeKey': 'key', 'store.typeGift': 'gift', 'store.typeOfficial': 'official',
  'store.steamPrice': 'Steam price ({region})', 'store.goodPrice': 'A good price right now', 'store.atLow': 'Lowest seen so far',
  'store.yearLow': 'Yearly low: {price}', 'store.noHistory': 'Price history starts when the game is added to your wishlist',
  'store.platiTitle': 'Offers on plati.ru', 'store.openPlati': 'Open on plati.ru ↗', 'store.openStore': 'Open in the store ↗',
  'store.regions': 'Other Steam regions: for reference only (cannot be bought from a {region} account)',
  'store.noData': 'no data', 'store.platiNoData': 'plati.ru did not answer', 'store.platiNone': 'No suitable offers found on plati.ru',
  'store.hiddenOffers': 'Doubtful offers hidden: {n}', 'store.official': 'Official stores',
  'store.age': 'updated {n} {u} ago', 'store.ageNow': 'updated just now', 'au.min': 'min', 'au.h': 'h', 'au.d': 'd',
  'store.rates': '≈, CBR rate of {date}', 'store.sold': 'sold: {n}', 'store.sellerGood': '{p}% positive', 'store.regionsOf': 'region: {r}', 'store.regionUnknown': 'region not stated',
  'store.addWish': 'Add to wishlist', 'store.removeWish': 'Remove from wishlist',
  'store.offline': 'No connection: showing saved data', 'store.loading': 'Loading...', 'store.pageFail': 'Could not load the game page',
  'store.free0': 'Free', 'store.discount': '-{n}%', 'store.lowNote': 'Low', 'store.sec.reference': 'Reference',
  'store.menu.open': 'Game page', 'store.menu.web': 'Open in the store ↗', 'store.menu.epic': 'Claim on Epic ↗',
  'store.openFail': 'Could not open the link', 'store.wishAdded': 'Added to the wishlist', 'store.wishRemoved': 'Removed from the wishlist',
  'search.inLibrary': 'In your library', 'search.inStore': 'In the store', 'search.storeNone': 'Nothing in the store', 'search.storeLoading': 'Searching the store...',
  'set.cat.shop': 'Store', 'set.cat.shopHint': 'Price region and offers', 'set.shop.region': 'Store region',
  'set.shop.regionHint': 'Prices and deals are shown for buying with an account of this region.', 'set.shop.risky': 'Hide doubtful sellers',
  'set.shop.riskyHint': 'Sellers with few positive reviews, and accounts instead of keys, are not shown.',
  'set.shop.note': 'You always buy on the store\'s own site: the app only shows prices.',
};

const DICTS = { ru, en };
let current = 'ru';

let sysLang = null;
/** The Windows UI language reported by get_environment; used for "auto" instead of the webview's own guess. */
export const setSystemLang = (l) => { if (l === 'ru' || l === 'en') sysLang = l; };

export function resolveLang(setting) {
  if (setting === 'ru' || setting === 'en') return setting;
  if (sysLang) return sysLang;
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

/** Dev check: keys present in one language only (both lists must be empty). */
export function i18nGaps() {
  const a = Object.keys(ru), b = Object.keys(en);
  return { missingInEn: a.filter((k) => !(k in en)), missingInRu: b.filter((k) => !(k in ru)), count: a.length };
}
