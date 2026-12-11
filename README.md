<div align="center">

<img src="crates/hex-app/icons/icon.png" width="96" alt="Hex Launcher">

# Hex Launcher

**Все ваши игры на одном экране, как на консоли.**
Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft

[![Скачать для Windows](https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C-%D0%B4%D0%BB%D1%8F%20Windows-ffffff?style=for-the-badge&logo=windows&logoColor=111418&labelColor=e8e8e8&color=ffffff)](https://github.com/HexArchy/hex-launcher/releases/latest)
[![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=for-the-badge&color=2a2f3a&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0a5bd9?style=for-the-badge&labelColor=111418)
![Rust + Tauri](https://img.shields.io/badge/Rust%20%2B%20Tauri%202-e8343a?style=for-the-badge&labelColor=111418)

<br>

<img src="docs/screenshots/home.jpg" alt="Главный экран Hex Launcher" width="100%">

</div>

<br>

Большой фон выбранной игры, одна лента обложек, время в игре и запуск одной кнопкой. Мышь, клавиатура или геймпад.
Hex Launcher сам находит игры всех лаунчеров на компьютере, а после входа в магазины показывает и купленные, но не установленные.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/game.jpg" alt="Страница игры"><br><b>Страница игры.</b> Логотип, фон, «Играть», время в игре, размер, папка.</td>
    <td width="50%"><img src="docs/screenshots/library.jpg" alt="Библиотека"><br><b>Библиотека.</b> Установленные, все купленные, избранное. Сортировка и фильтр по лаунчеру.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/search.jpg" alt="Поиск"><br><b>Поиск.</b> Мгновенно, по всем лаунчерам сразу.</td>
    <td width="50%"><img src="docs/screenshots/wizard.jpg" alt="Мастер первого запуска"><br><b>Мастер первого запуска.</b> Лаунчеры, вход в аккаунты, перенос из Playnite, качество картинок.</td>
  </tr>
</table>

## ✨ Возможности

| | |
|---|---|
| 🎮 **Один экран для всех игр** | Steam, Epic Games, EA app, Riot, GOG Galaxy, Battle.net, Ubisoft Connect. Одинаковые игры из разных магазинов складываются в одну плитку. |
| 🛒 **Купленные, но не установленные** | Вход в Steam, Epic, GOG и EA (бета) на сайте самого магазина. Пароли программа не видит. |
| 🖼️ **Красивые картинки** | Обложки, фоны и логотипы из Steam и с вашего компьютера. По желанию фоны улучшаются нейросетью (Real-ESRGAN) на вашей видеокарте. |
| 🕹️ **Геймпад и клавиатура** | Управление как на консоли, полноэкранный режим по `F11`. |
| 📦 **Перенос из Playnite** | Игры, время в игре и избранное подхватываются за один шаг. |
| 🔄 **Автообновление** | Программа сама проверяет новые релизы на GitHub и обновляется в пару кликов. Обновления подписаны ключом проекта. |
| 🛠️ **Запускается везде** | Сама ставит и чинит Microsoft Edge WebView2, находит блокировки от «оптимизаторов» Windows и предлагает их снять. |
| 🔒 **Только чтение** | Ничего не меняет в папках лаунчеров, без статистики и рекламы. Данные аккаунтов зашифрованы Windows (DPAPI). |

## 🚀 Установка

1. Скачайте **`HexLauncher-Setup-x.y.z.exe`** со страницы [последнего релиза](https://github.com/HexArchy/hex-launcher/releases/latest) и запустите.
2. Права администратора не нужны: программа ставится только для вашей учётной записи. В конце установщик предложит ярлыки и запуск.
3. При первом запуске откроется мастер настройки. Любой шаг можно пропустить и вернуться к нему позже из настроек.

Дальше Hex Launcher обновляется сам: когда выйдет новая версия, он спросит, обновиться ли.

**Нужно:** Windows 10 или 11 (64 бита) и интернет при первой установке. Компонент Microsoft Edge WebView2 программа ставит сама, если его нет.

<details>
<summary><b>Windows пишет «Windows защитила ваш компьютер»</b></summary>

<br>

Установщик пока без цифровой подписи (сертификат разработчика платный), поэтому SmartScreen может показать «Неизвестный издатель».
Нажмите «Подробнее», затем «Выполнить в любом случае». Отключать защиту Windows не нужно.

Проверить, что файл не подменён, можно по контрольной сумме из `SHA256SUMS.txt` в релизе:

```powershell
Get-FileHash .\HexLauncher-Setup-0.2.0.exe -Algorithm SHA256
```

</details>

<details>
<summary><b>Окно не открывается</b></summary>

<br>

Hex Launcher сам пробует всё по очереди: переустанавливает WebView2 с сервера Microsoft, при необходимости скачивает отдельную копию WebView2 (около 420 МБ, один раз)
и снимает блокировки, которые оставляют программы-«оптимизаторы» (с вашего согласия и запросом прав администратора).
Если окно всё равно не открылось, откройте issue и приложите журнал `%USERPROFILE%\.hex-launcher\logs\startup.log`.

</details>

## ⌨️ Управление

| | Клавиатура | Геймпад |
|---|---|---|
| Играть | `Enter` | A |
| Назад | `Esc` | B |
| Меню игры | | X |
| Поиск | | Y |
| Лаунчеры | | LB / RB |
| Настройки | | Options |
| Полный экран | `F11` | |

## 🌐 Что программа делает в сети

* **Картинки Steam:** `store.steampowered.com` и `*.steamstatic.com`, в адрес попадает только номер игры. Отключается в настройках.
* **Аккаунты, если вы вошли:** только серверы этого магазина, за списком купленных игр. «Выйти» удаляет ключ доступа.
* **Обновления:** раз в несколько часов файл `latest.json` из релизов этого репозитория на GitHub.
* **Только по вашему выбору:** Real-ESRGAN с GitHub (около 45 МБ, проверка по контрольной сумме) и WebView2 с серверов Microsoft, если его нет или он сломан.

Больше никуда: ни статистики, ни рекламы. Без интернета программа работает с тем, что уже есть на компьютере.

## 📁 Где лежат данные

| Что | Где |
|---|---|
| Программа | `%LOCALAPPDATA%\Hex Launcher` |
| Библиотека, время в игре, настройки, картинки | `%USERPROFILE%\.hex-launcher` |
| Автозапуск (если включён) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, значение `Hex Launcher` |

Другая папка для данных: переменная окружения `HEX_DATA` или папка `data` рядом с `hex-launcher.exe` (переносной режим).
При удалении деинсталлятор спросит, стирать ли данные. По умолчанию они остаются.

## 🧑‍💻 Сборка из исходников

Нужны Rust (stable, MSVC) и PowerShell.

```powershell
cargo install tauri-cli --version "^2" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

Установщик появится в `dist\`. Устройство программы описано в [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

**Релиз с автообновлением** (нужны `gh` и ключ подписи обновлений, который хранится вне репозитория):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Notes "Что нового"
```

Скрипт собирает установщик, подписывает обновление, пишет `latest.json` и публикует релиз `vX.Y.Z`. Перед этим поднимите версию в `Cargo.toml` и `crates/hex-app/tauri.conf.json`.

| Крейт | Что делает |
|---|---|
| `hex-core` | Общие типы: игра, источник, состояние |
| `hex-sources` | Чтение лаунчеров: Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft, Playnite |
| `hex-store` | Библиотека, слияние слоёв, картинки, компоненты |
| `hex-accounts` | Вход в магазины и списки купленных игр |
| `hex-app` | Приложение Tauri и интерфейс (HTML/CSS/JS без сборщика) |

## 📜 Лицензия

Код распространяется по лицензии [MIT](LICENSE). Лицензии сторонних библиотек и Real-ESRGAN перечислены в [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt),
логотипы магазинов взяты из [Simple Icons](https://simpleicons.org) (CC0).
Названия игр и магазинов, обложки и фоны на скриншотах принадлежат их правообладателям. В программе нет чужих картинок: они берутся с вашего компьютера или у магазинов.

<div align="center"><sub>Сделано с ❤️ для тех, у кого игры разбросаны по пяти лаунчерам.</sub></div>
