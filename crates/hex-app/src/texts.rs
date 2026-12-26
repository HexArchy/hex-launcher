//! Every sentence the native side says itself: tray, notifications, message boxes, hints over a sign-in page. The page has its own
//! (`ui/js/i18n*.js`). Russian and English here, the other languages in `lang/<code>.txt`; see `docs/languages.md`.

use crate::state::AppState;
use hex_core::lang::{fill, Lang, Words};
use tauri::{AppHandle, Manager};

hex_core::lang_texts! {
    tray_open: "Открыть Hex Launcher", "Open Hex Launcher";
    tray_quit: "Выйти", "Quit";

    menu_about: "О программе Hex Launcher", "About Hex Launcher";
    menu_settings: "Настройки…", "Settings…";
    menu_hide: "Скрыть Hex Launcher", "Hide Hex Launcher";
    menu_others: "Скрыть остальные", "Hide Others";
    menu_all: "Показать все", "Show All";
    menu_quit: "Завершить Hex Launcher", "Quit Hex Launcher";
    menu_edit: "Правка", "Edit";
    menu_undo: "Отменить", "Undo";
    menu_redo: "Повторить", "Redo";
    menu_cut: "Вырезать", "Cut";
    menu_copy: "Скопировать", "Copy";
    menu_paste: "Вставить", "Paste";
    menu_select: "Выбрать все", "Select All";
    menu_window: "Окно", "Window";
    menu_minimize: "Убрать в Dock", "Minimize";
    menu_zoom: "Изменить масштаб", "Zoom";
    menu_full: "На весь экран", "Full Screen";
    menu_close: "Закрыть окно", "Close Window";

    note_price: "Цена опустилась до желаемой", "Price target reached";
    note_free: "Бесплатная игра", "Free game";
    note_release: "Игра из желаемого вышла", "A wished game is out";
    note_found: "Найдены новые игры", "New games found";
    note_folder: "Новые игры в вашей папке", "New games in your folder";
    note_time: "Осталось {n} мин", "{n} min left";
    note_time_evening: "Скоро пора заканчивать. Самое время сохраниться.", "Time to finish soon. A good moment to save.";
    note_time_today: "Время на сегодня почти вышло. Самое время сохраниться.", "Today's time is nearly over. A good moment to save.";
    note_time_over: "Время на сегодня вышло", "Time is up for today";
    note_time_over_line: "Сохранитесь и закройте игру. Hex считает это время, и родители его увидят.", "Save and close the game. Hex counts this time, and your parents will see it.";
    note_update: "Доступно обновление", "Update available";
    note_more: "{title} и ещё {n}", "{title} and {n} more";
    note_done: "Загрузка завершена", "Download finished";
    note_done_one: "Можно играть", "A game is ready to play";
    note_done_many: "Несколько игр готовы к запуску", "Several games are ready to play";
    later_sleep: "Больше ничего не загружается. Через минуту компьютер уснёт", "Nothing is downloading any more. The computer sleeps in a minute";
    later_shutdown: "Больше ничего не загружается. Через минуту компьютер выключится", "Nothing is downloading any more. The computer shuts down in a minute";
    later_game: "Всё скачано, но идёт игра", "Downloads are done, but a game is running";
    timer_sleep: "Время вышло. Через минуту компьютер уснёт", "Time is up. The computer sleeps in a minute";
    timer_game: "Пора спать, но идёт игра", "Time to sleep, but a game is running";
    timer_ask: "Компьютер ждёт ответа в Hex Launcher", "The computer waits for your answer in Hex Launcher";
    stayed_sleep: "Компьютер не уснул", "The computer stayed awake";
    stayed_shutdown: "Компьютер не выключился", "The computer stayed on";
    stayed_game: "Была запущена игра", "A game was running";
    stayed_step: "Загрузка так и не закончила установку", "A download never finished installing";
    stayed_writing: "Hex Launcher ещё записывал файлы", "Hex Launcher was still writing files";
    stayed_refused: "Система не разрешила", "The system did not allow it";
    later_stop: "Чтобы этого не случилось, нажмите любую клавишу", "Press any key to stop it";
    later_open: "Чтобы этого не случилось, откройте Hex Launcher", "Open Hex Launcher to stop it";
    note_answer: "{store} ждёт вашего ответа", "{store} needs your answer";

    // over a running game (overlay/)
    in_fps: "{n} кадр/с", "{n} FPS";
    in_stutters: "рывки {n} %", "stutter {n}%";
    in_comma: ",", ".";
    in_smooth: "Идёт плавно", "Runs smoothly";
    in_slow: "Мало кадров", "Low frame rate";
    in_sometimes: "Иногда рывки", "Stutters at times";
    in_often: "Часто рывки", "Stutters often";
    in_open: "Открыть", "Open";
    in_to_game: "В игру", "Back to game";
    in_back: "Назад", "Back";
    in_choose: "Выбрать", "Select";
    in_chat: "Чат Steam", "Steam chat";
    in_shot: "Снять скриншот", "Take a screenshot";
    in_shot_done: "Скриншот сохранён", "Screenshot saved";
    in_shot_fail: "Не удалось снять скриншот", "Could not take the screenshot";
    in_note: "Заметка", "Note";
    in_pictures: "Скриншоты игры", "Game screenshots";
    in_sound: "Громкость", "Volume";
    in_quit: "Закрыть игру", "Quit game";
    in_mute: "Выключить звук", "Mute";
    in_unmute: "Включить звук", "Unmute";
    in_percent: "{n} %", "{n}%";
    in_quit_ask: "Закрыть игру?", "Quit the game?";
    in_quit_note: "Несохранённое пропадёт", "Anything not saved is lost";
    in_quit_stay: "Остаться в игре", "Stay in the game";
    in_join: "Присоединиться", "Join";
    in_invite: "Пригласить", "Invite";
    in_write: "Написать", "Message";
    in_wait: "Минуту…", "One moment…";
    in_silent: "Ответа нет. Попробуйте ещё раз", "No answer. Try again";
    in_invited: "Приглашение скопировано", "Invitation copied";
    in_paste: "Вставьте его в чат и отправьте", "Paste it into the chat and send it";
    in_paste_there: "Оно появится в строке чата. Отправьте клавишей Enter", "It appears in the chat line. Send it with Enter";
    in_to_chat: "Открыть чат", "Open the chat";
    in_web_head: "Google и руководства", "Google and guides";
    in_all_trophies: "Все достижения", "All achievements";
    in_needs_keys: "Нужна клавиатура", "Needs a keyboard";
    in_louder: "← → тише и громче", "← → quieter and louder";
    in_hears: "Игра тоже слышит геймпад: поставьте её на паузу", "The game hears the controller too: pause it first";
    in_paste_only: "Вставьте в чат. Открытой сессии Steam не видит", "Paste it into the chat. Steam sees no open session";
    in_copy_fail: "Не удалось скопировать приглашение", "Could not copy the invitation";
    in_join_fail: "Не удалось присоединиться", "Could not join";
    in_e_gone: "Сессия уже закрыта", "The session is over";
    in_e_steam: "Steam сейчас не отвечает", "Steam does not answer right now";
    in_e_expired: "Войдите в Steam снова", "Sign in to Steam again";
    in_m_same: "Приглашаю поиграть в {g} в {a}.", "I invite you to play {g} on {a}.";
    in_m_plain: "Приглашаю поиграть в {g}. У меня игра в {a}.", "I invite you to play {g}. I have it on {a}.";
    in_m_join: "Присоединиться ко мне: {l}", "Join me: {l}";
    in_beside: "Рядом с игрой", "Beside the game";
    in_guides: "Руководства", "Guides";
    in_steam: "Оверлей Steam", "Steam overlay";
    in_steam_does: "Покупки и приглашения", "Purchases and invitations";
    in_talks: "Сообщество", "Community";
    in_web_does: "Поиск и любые сайты", "Search and any site";
    in_web_ask: "Поиск или адрес", "Search or address";
    in_switch: "Переключить", "Switch";
    in_leave: "Отключиться", "Leave";
    in_call_mic: "Микрофон", "Microphone";
    in_call_ear: "Звук собеседников", "Sound of the others";
    in_call_leave: "Выйти из разговора", "Leave the call";
    in_call_on: "Включён", "On";
    in_call_off: "Выключен", "Off";
    in_call_talks: "Говорит", "Speaking";
    in_call_speaks: "Говорит {name}", "{name} is speaking";
    in_call_muted: "Микрофон выключен", "Microphone off";
    in_call_people: "В разговоре: {n}", "In the call: {n}";
    in_friends: "Друзья", "Friends";
    in_same_one: "{name} играет в это же", "{name} plays this too";
    in_same: "В этой же игре", "In this game";
    in_online: "В сети: {n}", "Online: {n}";
    in_call_window: "Окно Discord", "Window of Discord";
    in_trophies: "Трофеи", "Trophies";
    in_of: "{n} из {m}", "{n} of {m}";
    in_latest: "Последний: {name}", "Latest: {name}";
    in_day_0: "Сегодня", "Today";
    in_day_1: "Вчера", "Yesterday";
    in_today: "Сегодня", "Today";
    in_week: "За неделю {time}", "{time} this week";
    in_left: "Осталось {time}", "{time} left";
    in_hour_min: "{h} ч {m} мин", "{h} h {m} min";
    in_hour: "{h} ч", "{h} h";
    in_min: "{m} мин", "{m} min";

    pad_hint: "Правый стик двигает указатель, триггер нажимает", "The right stick moves the pointer, the trigger clicks";
    pad_admin: "Это окно открыто с правами администратора. Здесь нужна мышь", "This window runs as administrator. It needs a mouse";
    pad_no_keyboard: "В системе нет экранной клавиатуры", "This system has no on-screen keyboard";

    sign_title: "Hex Launcher - {store} вход на сайте: {host}", "Hex Launcher - {store} sign in at: {host}";
    sign_secure: "{host}  (HTTPS, защищённое соединение)", "{host}  (HTTPS, secure connection)";
    sign_insecure: "{host}  (НЕ защищено)", "{host}  (NOT secure)";
    sign_foreign: "Вход через сторонний сайт ({host}) здесь недоступен. Войдите по e-mail и паролю или по QR-коду на странице магазина.", "Signing in through another site ({host}) is not possible here. Use e-mail and password or the QR code on the store's page.";
    sign_google: "Google не пускает вход во встроенном окне. Войдите по e-mail и паролю.", "Google does not allow signing in inside an embedded window. Sign in with e-mail and password.";
    sign_google_or: "Google не пускает вход во встроенном окне. Войдите по e-mail и паролю или через {others}.", "Google does not allow signing in inside an embedded window. Sign in with e-mail and password or through {others}.";
    sign_done: "Готово. Вернитесь в Hex Launcher, эту вкладку можно закрыть.", "Done. Go back to Hex Launcher, you can close this tab.";

    update_ask: "Вышла новая версия Hex Launcher: {new} (у вас {old}).\n\n{notes}\n\nОбновить сейчас? Hex Launcher закроется, установит обновление и откроется снова.", "A new version of Hex Launcher is out: {new} (you have {old}).\n\n{notes}\n\nUpdate now? Hex Launcher closes, installs the update and opens again.";

    fatal: "Hex Launcher не удалось запуститься.\n\n{why}\n\nПапка данных: {dir}\nФайлы в ней не изменены. Если данные записаны более новой версией, установите её; иначе сообщите об ошибке вместе с этим текстом.", "Hex Launcher could not start.\n\n{why}\n\nData folder: {dir}\nNothing in it was changed. If the data was written by a newer version, install that version; otherwise report the problem together with this text.";
    profiles_failed: "Список профилей сейчас не прочитать ({why}). Чтобы не открыть чужую библиотеку вместо вашей, Hex Launcher не запущен. Закройте программы, которые могут держать файлы в папке данных, и запустите его ещё раз.", "The list of profiles cannot be read right now ({why}). Hex Launcher was not started, so that somebody else's library does not open instead of yours. Close programs that may be using files in the data folder and start it again.";
    profile_found: "Профиль {n}", "Profile {n}";
    undo_failed: "Восстановление из копии прервалось, и вернуть прежние данные пока не удалось ({why}). Закройте программы, которые могут держать файлы в папке данных, и запустите Hex Launcher ещё раз.", "Restoring a backup was interrupted, and the previous data could not be put back yet ({why}). Close programs that may be using files in the data folder and start Hex Launcher again.";
    web_linux: "Hex Launcher не смог открыть окно: не запустился компонент WebKitGTK.\n\n{why}\n\nЧто помогает:\n1. Установить обновления системы (пакет webkit2gtk-4.1).\n2. Запустить с переменной WEBKIT_DISABLE_COMPOSITING_MODE=1.\n\nЖурнал: {log}", "Hex Launcher could not open its window: the WebKitGTK component did not start.\n\n{why}\n\nWhat helps:\n1. Install the system updates (package webkit2gtk-4.1).\n2. Start it with the variable WEBKIT_DISABLE_COMPOSITING_MODE=1.\n\nLog: {log}";
    web_mac: "Hex Launcher не смог открыть окно.\n\n{why}\n\nПерезагрузите Mac и установите обновления macOS.\n\nЖурнал: {log}", "Hex Launcher could not open its window.\n\n{why}\n\nRestart the Mac and install the macOS updates.\n\nLog: {log}";
    mac_moved: "Перетащите Hex Launcher в папку «Программы» и открывайте его оттуда.\n\nСейчас он запущен с образа диска или прямо из загрузок. Отсюда он не сможет обновляться и запускаться вместе с системой, а ярлыки его не откроют.", "Drag Hex Launcher into the Applications folder and open it from there.\n\nIt is running from the disk image or straight from your downloads. From here it cannot update itself or start with the system, and shortcuts cannot open it.";
    web_antivirus: "Hex Launcher не смог открыть окно: антивирус «{av}» не даёт ему запустить компонент Windows WebView2 (Hex Launcher пока без цифровой подписи, поэтому антивирус ограничивает его).\n\nКак разрешить:\n{how}\n\nПрограмма: {exe}\n\nПодробности: {why}\n\nЖурнал: {log}", "Hex Launcher could not open its window: the antivirus \"{av}\" does not let it start the Windows component WebView2 (Hex Launcher has no digital signature yet, so the antivirus restricts it).\n\nHow to allow it:\n{how}\n\nProgram: {exe}\n\nDetails: {why}\n\nLog: {log}";
    web_kaspersky: "1. Откройте Kaspersky → Настройки → Безопасность (или «Параметры безопасности»).\n2. «Исключения и действия при обнаружении объектов» → «Указать доверенные программы» → «Добавить».\n3. Выберите файл программы (путь ниже) и отметьте «Не ограничивать активность программы» и «Не проверять открываемые файлы».\n4. Сохраните и запустите Hex Launcher снова.", "1. Open Kaspersky → Settings → Security settings.\n2. \"Exclusions and actions on object detection\" → \"Specify trusted applications\" → \"Add\".\n3. Choose the program file (path below), tick \"Do not restrict application activity\" and \"Do not scan opened files\".\n4. Save and start Hex Launcher again.";
    web_trust: "Добавьте файл программы (путь ниже) в доверенные программы / исключения антивируса, разрешите ему запускать другие программы, затем запустите Hex Launcher снова.", "Add the program file (path below) to the antivirus' trusted applications / exclusions, allow it to start other programs, then start Hex Launcher again.";
    web_windows: "Hex Launcher не смог открыть окно: компонент Windows «Microsoft Edge WebView2» не запустился.\n\n{why}\n\nЧто помогает:\n1. Перезагрузить ПК (часто WebView2 как раз обновлялся).\n2. Переустановить WebView2 Runtime с сайта Microsoft (кнопка «Да»).\n3. Не запускать Hex Launcher от имени администратора.\n4. Если стоит антивирус, разрешить msedgewebview2.exe.\n\nЖурнал: {log}\n\nОткрыть страницу WebView2 у Microsoft?", "Hex Launcher could not open its window: the Windows component \"Microsoft Edge WebView2\" did not start.\n\n{why}\n\nWhat helps:\n1. Restart the PC (WebView2 is often in the middle of an update).\n2. Reinstall the WebView2 Runtime from Microsoft (button \"Yes\").\n3. Do not run Hex Launcher as administrator.\n4. If an antivirus is installed, allow msedgewebview2.exe.\n\nLog: {log}\n\nOpen Microsoft's WebView2 page?";
    web_blocked: "Запуск Microsoft Edge WebView2 заблокирован в реестре Windows (так делают программы-«оптимизаторы»):\n\n{list}\n\nИз-за этого Hex Launcher не может открыть окно.\n\nСнять блокировку? Windows спросит разрешение администратора. Будут удалены только эти записи «Debugger»; Edge и WebView2 снова смогут запускаться.", "Starting Microsoft Edge WebView2 is blocked in the Windows registry (\"optimizer\" tools do this):\n\n{list}\n\nBecause of this Hex Launcher cannot open its window.\n\nRemove the block? Windows will ask for administrator permission. Only these \"Debugger\" entries are removed; Edge and WebView2 can start again.";

    web_lost_title: "Интерфейс Hex Launcher снова и снова останавливается", "The Hex Launcher interface keeps stopping";
    web_lost: "Это случилось несколько раз подряд. Обычно помогает перезапуск. Если нет, сохраните отчёт и пришлите его нам: в нём нет имён, игр и ключей.", "It happened several times in a row. A restart usually helps. If it does not, save a report and send it to us: it holds no names, games or keys.";
    web_busy_title: "Hex Launcher нужно перезапустить", "Hex Launcher needs a restart";
    web_busy: "Интерфейс остановился. Сейчас идёт игра или загрузка. Игра не закроется, но её время может перестать считаться, а загрузка прервётся.", "The interface has stopped. A game or a download is running. The game stays open, but its time may no longer be counted, and the download is interrupted.";
    web_restart: "Перезапустить Hex", "Restart Hex";
    web_report: "Сохранить отчёт", "Save a report";
    web_later: "Позже", "Later";

    wv_download: "Загрузка WebView2 от Microsoft", "Downloading WebView2 from Microsoft";
    wv_install: "Установка WebView2 от Microsoft", "Installing WebView2 from Microsoft";
    wv_connect: "Подключение к серверу Microsoft…", "Connecting to Microsoft's server…";
    wv_get: "Скачивание…", "Downloading…";
    wv_get_setup: "Скачивание установщика…", "Downloading the installer…";
    wv_unpack: "Распаковка (около минуты)…", "Unpacking (about a minute)…";
    wv_run: "Установка (1–3 минуты)…", "Installing (1–3 minutes)…";
    megabyte: "МБ", "MB";
}

/// The language of the interface: the setting, or the system's for "auto".
pub fn lang(app: &AppHandle) -> Lang {
    let set = app.state::<AppState>().store.lock().map(|st| st.settings().language).unwrap_or_default();
    Lang::choose(&set, crate::setup::system_language())
}

/// Before the settings are read (and when they cannot be): the language of the system.
pub fn system() -> Lang {
    Lang::from_tag(crate::setup::system_language()).unwrap_or_default()
}

/// A text with values in its places, in the language of the interface.
pub fn say(app: &AppHandle, key: T, values: &[(&str, &str)]) -> String {
    fill(t(lang(app), key), values)
}

/// The same in the language of the system.
pub fn say_early(key: T, values: &[(&str, &str)]) -> String {
    fill(t(system(), key), values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_keeps_the_places() {
        let places = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0.to_string()).collect();
            v.sort();
            v
        };
        for &k in T::ALL {
            for l in Lang::ALL {
                assert_eq!(places(t(l, k)), places(t(Lang::En, k)), "{l:?} {k:?}");
            }
        }
    }
}
