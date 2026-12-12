<div align="center">

**[English](README.md) | Русский**

<img src="crates/hex-app/icons/icon.png" width="96" alt="Hex Launcher">

# Hex Launcher

**Все ваши игры на одном экране, как на консоли.**
Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft

[![Скачать для Windows](https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C-%D0%B4%D0%BB%D1%8F%20Windows-ffffff?style=for-the-badge&logo=windows&logoColor=111418&labelColor=e8e8e8&color=ffffff)](https://github.com/HexArchy/hex-launcher/releases/latest)
[![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=for-the-badge&color=2a2f3a&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/HexArchy/hex-launcher/ci.yml?branch=master&style=for-the-badge&labelColor=111418)](https://github.com/HexArchy/hex-launcher/actions/workflows/ci.yml)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0a5bd9?style=for-the-badge&labelColor=111418)

<br>

<img src="docs/media/home.png" alt="Главный экран Hex Launcher" width="100%">

</div>

<br>

Большой фон выбранной игры, одна лента обложек, время в игре и запуск одной кнопкой. Мышь, клавиатура или геймпад.
Hex Launcher сам находит игры всех лаунчеров на компьютере, а после входа в магазины показывает и купленные, но не установленные.
Всё спокойно: без рекламы и телеметрии, ничто не мешает нажать «Играть».

<table>
  <tr>
    <td width="50%"><img src="docs/media/game.png" alt="Страница игры"><br><b>Страница игры.</b> Логотип, фон, «Играть», время в игре, трофеи.</td>
    <td width="50%"><img src="docs/media/library.png" alt="Библиотека"><br><b>Библиотека.</b> Установленные, все купленные, избранное. Одна строка с фильтрами.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/trophies.png" alt="Трофеи"><br><b>Трофеи.</b> Достижения как на PS5, с редкостью.</td>
    <td width="50%"><img src="docs/media/stats.png" alt="Статистика по месяцам"><br><b>Статистика.</b> Время в играх по дням и месяцам, топ игр.</td>
  </tr>
</table>

## Видео

<a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-promo.mp4"><img src="docs/media/clips/promo.png" alt="Смотреть обзор за 70 секунд" width="100%"></a>

<p align="center"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-promo.mp4"><b>Смотреть обзор за 70 секунд</b></a></p>

<table>
  <tr>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-home.mp4"><img src="docs/media/clips/home.png" alt="Главная"></a><br><sub>Главная</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-library.mp4"><img src="docs/media/clips/library.png" alt="Библиотека"></a><br><sub>Библиотека</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-game.mp4"><img src="docs/media/clips/game.png" alt="Страница игры"></a><br><sub>Страница игры</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-trophies.mp4"><img src="docs/media/clips/trophies.png" alt="Трофеи"></a><br><sub>Трофеи</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-friends.mp4"><img src="docs/media/clips/friends.png" alt="Друзья"></a><br><sub>Друзья</sub></td>
  </tr>
  <tr>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-store.mp4"><img src="docs/media/clips/store.png" alt="Магазин"></a><br><sub>Магазин</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-stats.mp4"><img src="docs/media/clips/stats.png" alt="Статистика"></a><br><sub>Статистика</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-mcp.mp4"><img src="docs/media/clips/mcp.png" alt="MCP"></a><br><sub>MCP</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-addons.mp4"><img src="docs/media/clips/addons.png" alt="Аддоны"></a><br><sub>Аддоны</sub></td>
    <td width="20%"><a href="https://github.com/HexArchy/hex-launcher/releases/download/v0.3.0/hex-launcher-wizard.mp4"><img src="docs/media/clips/wizard.png" alt="Первый запуск"></a><br><sub>Первый запуск</sub></td>
  </tr>
</table>

## Возможности

| | |
|---|---|
| **Один экран для всех игр** | Steam, Epic Games, EA app, Riot, GOG Galaxy, Battle.net, Ubisoft Connect, а также свои игры и источники Hydra. Одинаковые игры из разных магазинов складываются в одну плитку. |
| **Купленные, но не установленные** | Вход на сайте самого магазина, пароли программа не видит. |
| **Трофеи, друзья, статистика** | Трофеи как на PS5 с редкостью, друзья из Steam и во что они играют, время в играх по месяцам. |
| **Вкладка магазина** | Цены, скидки, бесплатные игры и список желаемого с целевой ценой. |
| **Как на консоли** | Геймпад в приоритете (вибрация, DualSense), клавиатура и мышь тоже, полный экран по `F11`, режим большого экрана для стриминга через Vibepollo. |
| **Переключатель аккаунтов** | Несколько аккаунтов магазинов, переключение в один клик. |
| **Аддоны** | Ленты, экраны, темы и даже интеграции с магазинами можно добавить или заменить аддоном. Форкать не нужно. |
| **ИИ-ассистент (MCP)** | По желанию, по умолчанию выключено. Ассистент видит библиотеку; запуск игры всегда требует вашего «да». |
| **Перенос из Playnite** | Игры, время в игре и избранное подхватываются за один шаг. |
| **Автообновление** | Подписанные обновления из релизов GitHub. |
| **Приватность** | Другие лаунчеры только читаются, без телеметрии, ключи аккаунтов шифруются Windows (DPAPI). |

## Установка

1. Скачайте **`HexLauncher-Setup-x.y.z.exe`** со страницы [последнего релиза](https://github.com/HexArchy/hex-launcher/releases/latest) и запустите.
2. Права администратора не нужны: программа ставится только для вашей учётной записи.
3. При первом запуске откроется короткий мастер. Любой шаг можно пропустить и вернуться к нему в настройках.

Нужно: Windows 10 или 11 (64 бита). Microsoft Edge WebView2 программа ставит сама, если его нет.

> **Windows пишет «Windows защитила ваш компьютер» / «Неизвестный издатель»?**
> Установщик не подписан платным сертификатом разработчика, поэтому SmartScreen предупреждает о каждой новой программе небольшого автора.
> Нажмите **«Подробнее»**, затем **«Выполнить в любом случае»**. Файл можно сверить с `SHA256SUMS.txt` из релиза
> (`Get-FileHash .\HexLauncher-Setup-x.y.z.exe -Algorithm SHA256`) или проверить происхождение командой
> `gh attestation verify HexLauncher-Setup-x.y.z.exe --repo HexArchy/hex-launcher`. Обновления внутри программы проверяются ключом проекта.

## Вопросы и ответы

<details><summary><b>Это безопасно? Установщик без подписи.</b></summary>

Код открыт для чтения, релизы собирает GitHub Actions из размеченного исходника, с аттестацией сборки и контрольными суммами, а встроенное обновление принимает только файлы, подписанные ключом проекта.
Предупреждение SmartScreen значит лишь «это скачали ещё мало людей».

</details>

<details><summary><b>Меняет ли программа другие лаунчеры?</b></summary>

Нет. Она читает их файлы библиотек и запускает игры обычными ссылками. К процессам игр она не прикасается (никаких внедрений и чтения памяти), так что античит не затрагивается.

</details>

<details><summary><b>Окно не открывается.</b></summary>

Программа пробует всё по очереди: переустанавливает WebView2, при необходимости скачивает отдельную копию (около 420 МБ, один раз) и предлагает снять блокировки, оставленные «оптимизаторами».
Если не помогло, откройте issue и приложите `%USERPROFILE%\.hex-launcher\logs\startup.log`.

</details>

<details><summary><b>Где лежат данные?</b></summary>

Библиотека, время в игре, настройки и картинки: `%USERPROFILE%\.hex-launcher`. Программа: `%LOCALAPPDATA%\Hex Launcher`. Другая папка: переменная `HEX_DATA` или папка `data` рядом с `hex-launcher.exe` (переносной режим).
При удалении деинсталлятор спросит, стирать ли данные; по умолчанию они остаются.

</details>

<details><summary><b>Что программа делает в сети?</b></summary>

Картинки Steam (в адрес попадает только номер игры), серверы магазинов, в которые вы вошли (список купленных игр), проверка обновлений в релизах этого репозитория и, только по вашему выбору,
загрузка Real-ESRGAN (около 45 МБ) и WebView2. Без телеметрии и рекламы. Без интернета работает с тем, что уже есть на компьютере.

</details>

## Аддоны

Аддон — небольшой пакет: добавляет ленту на главный экран, пункт в меню игры, тему, список игр или настройку, а также может заменить интеграцию с магазином.
Аддоны работают в песочнице с явными разрешениями; делать и распространять их можно под любой лицензией, даже коммерчески ([исключение для аддонов](ADDONS-EXCEPTION.md)).
Поскольку аддон может поменять почти всё, форкать лаунчер не нужно. Начните с [`docs/addons.md`](docs/addons.md) и примеров в [`examples/addons`](examples/addons).

## Работа с ИИ-ассистентом (MCP)

В «Настройки > MCP» один переключатель (по умолчанию выключен). Когда он включён, ассистент (например Claude Desktop или Claude Code) может запустить `hex-launcher.exe --mcp` и спрашивать про библиотеку и статистику.
Сервер в основном читает, ограничен по частоте запросов и ведёт журнал; произвольный код он не запускает, а запуск игры всегда требует подтверждения в самом лаунчере. Подробности: [`docs/mcp.md`](docs/mcp.md).
Для разработчиков есть отдельный сервер (`hex-mcp-dev`, см. `.mcp.json`): кодовые агенты собирают приложение, управляют им и снимают скриншоты.

## Управление

| | Клавиатура | Геймпад |
|---|---|---|
| Играть | `Enter` | A |
| Назад | `Esc` | B |
| Меню игры | | X |
| Поиск | | Y |
| Лаунчеры | | LB / RB |
| Настройки | | Options |
| Полный экран | `F11` | |

## Платформы

| | статус |
|---|---|
| Windows 10 / 11 | поддерживается, для неё выпускаются релизы |
| Linux (в том числе Steam Deck) | в работе: слой платформы и упаковка есть, приложение там пока не собирается ([`docs/platform.md`](docs/platform.md)) |
| macOS | в работе, по тому же плану |

## Сборка из исходников

Нужны Rust (stable, MSVC в Windows) и PowerShell. Команды и правила: [`AGENTS.md`](AGENTS.md), устройство программы: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

```powershell
cargo install tauri-cli --version "^2" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

Установщик появится в `dist\`. Релизы собирает workflow `release` в GitHub при отправке тега `v*` (версия 0.3.0 собирается локально через `tools\release.ps1`).
Участие в разработке: [`CONTRIBUTING.md`](CONTRIBUTING.md). Безопасность: [`SECURITY.md`](SECURITY.md). Изменения: [`CHANGELOG.md`](CHANGELOG.md).

## Лицензия

Исходный код открыт для просмотра по лицензии [PolyForm Strict 1.0.0](LICENSE): пользоваться бесплатно можно в личных и некоммерческих целях, а копировать, изменять и распространять код или собственные сборки нельзя.
**Аддоны — исключение**: их можно делать и распространять под любой лицензией, в том числе коммерчески ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)).
Лицензии сторонних библиотек и Real-ESRGAN: [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt). Логотипы магазинов из [Simple Icons](https://simpleicons.org) (CC0).
Названия игр и магазинов, обложки и фоны на скриншотах принадлежат их правообладателям; в программе нет чужих картинок, они берутся с вашего компьютера или у магазинов.
