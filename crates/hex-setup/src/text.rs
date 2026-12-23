//! Every sentence of the setup, in both languages. No exclamation marks, no promises.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

macro_rules! texts {
    ($($name:ident: $ru:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(non_camel_case_types)]
        pub enum T { $($name),* }
        impl T {
            pub const ALL: &'static [T] = &[$(T::$name),*];
        }
        pub fn t(lang: Lang, key: T) -> &'static str {
            match (key, lang) { $((T::$name, Lang::Ru) => $ru, (T::$name, Lang::En) => $en),* }
        }
    };
}

texts! {
    name: "Hex Launcher", "Hex Launcher";
    pitch: "Игры из всех ваших лаунчеров\nв одном месте.", "The games of all your launchers\nin one place.";
    install: "Установить", "Install";
    options: "Параметры", "Options";
    ask_once: "Windows один раз спросит разрешение на установку.", "Windows will ask for your permission once.";

    update_title: "Обновить Hex", "Update Hex";
    update_line: "У вас версия {old}, поставим {new}.\nБиблиотека и настройки останутся.", "You have {old}, this is {new}.\nYour library and settings stay.";
    update: "Обновить", "Update";
    repair_title: "Hex уже установлен", "Hex is already here";
    repair_line: "Это версия {new}. Если она работает с ошибками,\nеё файлы можно восстановить.\nБиблиотека и настройки останутся.", "Version {new} is installed. Its files can be repaired,\nyour library and settings stay.";
    repair: "Восстановить", "Repair";
    newer_title: "У вас Hex новее", "Hex is newer than this file";
    newer_line: "Установлена версия {old}, а здесь {new}.\nСкорее всего, менять ничего не нужно.", "You have version {old}, this file is {new}.\nMost likely there is nothing to change.";
    older_anyway: "Поставить {new}", "Install {new}";
    open_hex: "Открыть Hex", "Start Hex";

    opt_folder: "Папка", "Folder";
    opt_change: "Изменить", "Change";
    opt_folder_kept: "Там, где Hex уже стоит", "Where Hex already is";
    opt_desktop: "Ярлык на рабочем столе", "Desktop shortcut";
    opt_autostart: "Запускать вместе с Windows", "Start with Windows";
    opt_sound: "Звуки при установке", "Sound of this setup";
    done: "Готово", "Done";
    on: "включено", "on";
    off: "выключено", "off";

    working: "Устанавливаем Hex", "Installing Hex";
    working_update: "Обновляем Hex", "Updating Hex";
    working_repair: "Восстанавливаем Hex", "Repairing Hex";
    st_unpack: "Проверяем файл установки", "Checking the setup file";
    st_permission: "Разрешите установку в окне Windows", "Please allow it in the Windows prompt";
    st_files: "Копируем файлы", "Writing files";
    st_files_n: "Копируем файлы: {a} из {b} МБ", "Writing files: {a} of {b} MB";
    st_finish: "Добавляем Hex в меню «Пуск»", "Adding Hex to the Start menu";
    st_webview: "Проверяем Microsoft WebView2,\nэто может занять минуту", "Checking Microsoft WebView2,\nthis can take a minute";
    st_webview_get: "Скачиваем Microsoft WebView2,\nэто может занять пару минут", "Downloading Microsoft WebView2,\nthis can take a few minutes";
    tell_1: "Игры из Steam, Epic, GOG и других лаунчеров\nсобираются в одной библиотеке.", "Steam, Epic, GOG and the other launchers\ncome together in one library.";
    tell_2: "Управлять можно геймпадом, клавиатурой и мышью.", "Everything works with a gamepad, a keyboard and a mouse.";
    tell_3: "Библиотека хранится на вашем компьютере.\nРегистрироваться не нужно.", "Your library stays on this computer.\nThere is no Hex account.";

    finish: "Hex готов", "Hex is ready";
    finish_line: "Осталось выбрать язык и лаунчеры.", "What is left: your language and launchers.";
    finish_update: "Hex обновлён", "Hex is up to date";
    finish_update_line: "Версия {new}. Библиотека и настройки на месте.", "Version {new}. Everything of yours is in its place.";
    finish_repair: "Hex восстановлен", "Hex is repaired";
    finish_webview: "Microsoft WebView2 обновить не получилось. Если он понадобится, Hex скажет.", "WebView2 could not be updated. If it is needed, Hex will say so.";
    close: "Закрыть", "Close";

    running_title: "Hex сейчас открыт", "Hex is open right now";
    running_line: "Чтобы заменить файлы, Hex нужно закрыть.\nПосле установки его можно открыть снова.", "It has to close before its files can be replaced.\nYou can start it again afterwards.";
    running_other: "Он открыт у другого пользователя этого компьютера.\nЕсли продолжить, он закроется и там.\nСохранения и библиотека не пострадают.", "It is open for another user of this computer.\nIf you continue, it closes there too.\nSaves and the library stay safe.";
    running_go: "Закрыть Hex и продолжить", "Close Hex and continue";
    back: "Назад", "Back";

    denied_title: "Нужно ваше разрешение", "It needs your permission";
    denied_line: "Hex ставится для всех на этом компьютере,\nпоэтому Windows спрашивает разрешение.\nПока ничего не изменилось.", "Hex is installed for everyone on this computer,\nthat is why Windows asks. Nothing has changed so far.";
    again: "Попробовать ещё раз", "Try again";

    space_title: "Не хватает места", "Not enough room";
    space_line: "Нужно {need} МБ на диске {disk}, свободно {free} МБ.", "Hex needs {need} MB on drive {disk}, {free} MB are free.";
    space_folder: "Другая папка", "Another folder";

    net_title: "Нужен интернет", "This part needs the internet";
    net_line: "На этом компьютере нет Microsoft WebView2,\nа скачать его не получилось. Подключитесь к сети\nи попробуйте ещё раз.", "Microsoft WebView2 is missing on this computer\nand could not be downloaded. Connect to the internet\nand try again.";

    damaged_title: "Файл установки повреждён", "The setup file is damaged";
    damaged_line: "Он скачался не до конца или был изменён.\nСкачайте его ещё раз с сайта Hex.", "It did not download completely or was changed.\nPlease download it again from the Hex site.";

    failed_title: "Установить не получилось", "Hex could not be installed";
    failed_log: "Журнал: {log}", "Log: {log}";
    show_log: "Показать журнал", "Show the log";
    why_abort: "Программа установки остановилась (код {code}).", "The installer stopped (code {code}).";
    why_locked: "Файлы Hex заняты другой программой.\nЗакройте её и попробуйте ещё раз.", "Another program is using Hex's files.\nClose it and try again.";
    why_start: "Windows не дала запустить установку: {why}", "Windows did not let the installer start: {why}";
    why_unpack: "Не получилось подготовить файлы: {why}", "The files could not be prepared: {why}";
    why_full: "На диске кончилось место.\nОсвободите немного и попробуйте ещё раз.", "The disk is full.\nFree some space and try again.";
    why_webview: "Не получилось установить Microsoft WebView2.", "Microsoft WebView2 could not be installed.";

    leave_title: "Закрыть окно?", "Close this window?";
    leave_line: "Установка уже идёт и закончится сама,\nпрервать её на середине нельзя.", "The installation is running and will finish by itself,\nit cannot be stopped halfway.";
    leave_stay: "Остаться", "Stay";
    leave_go: "Закрыть окно", "Close the window";

    updating: "Обновляем Hex", "Updating Hex";
    updating_line: "Версия {new}. Hex откроется сам.", "Version {new}. Hex opens by itself.";
    updating_start: "Открываем Hex", "Starting Hex";

    version: "Версия {new}", "Version {new}";
    preview: "Предпросмотр: ничего не устанавливается. Цифры 1–9 и 0 показывают другие экраны, U показывает обновление.", "Preview: nothing gets installed. Keys 1 to 9 and 0 show other screens, U shows an update.";
    sound_on: "Звук включён", "Sound is on";
    sound_off: "Звук выключен", "Sound is off";
    pick_folder: "Папка для Hex Launcher", "Folder for Hex Launcher";
}

/// Puts values into `{name}` places.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(text.to_string(), |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_have_the_same_places() {
        let places = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).map(|p| p.split('}').next().unwrap().to_string()).collect();
            v.sort();
            v
        };
        for &k in T::ALL {
            let (ru, en) = (t(Lang::Ru, k), t(Lang::En, k));
            assert_eq!(places(ru), places(en), "{k:?}");
            assert!(!ru.is_empty() && !en.is_empty() && !ru.contains('!') && !en.contains('!'), "{k:?}");
        }
    }
}
