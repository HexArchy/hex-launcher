<div align="center">

**[English](README.md) | Русский**

<img src="docs/media/readme/hero.png" alt="Hex Launcher: все ваши игры на одном спокойном экране" width="100%">

<br>

### Все ваши игры на одном спокойном экране. Windows, macOS и Linux.

**Steam · Epic Games · EA · Riot · GOG · Battle.net · Ubisoft · CrossOver · Heroic · Lutris**<br>
одна библиотека, один большой экран, одна кнопка «Играть».

<br>

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-5bd6ff?style=for-the-badge&logo=windows&logoColor=white&labelColor=111418)](#-windows)
[![macOS](https://img.shields.io/badge/macOS-11%2B%20·%20Apple%20Silicon%20%26%20Intel-c45bff?style=for-the-badge&logo=apple&logoColor=white&labelColor=111418)](#-macos)
[![Linux](https://img.shields.io/badge/Linux-AppImage%20·%20deb%20·%20rpm-ff6b9d?style=for-the-badge&logo=linux&logoColor=white&labelColor=111418)](#-linux)

[![Release](https://img.shields.io/github/v/release/HexArchy/hex-launcher?style=flat-square&label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F&color=5b8cff&labelColor=111418&cacheSeconds=600)](https://github.com/HexArchy/hex-launcher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/HexArchy/hex-launcher/total?style=flat-square&label=%D1%81%D0%BA%D0%B0%D1%87%D0%B8%D0%B2%D0%B0%D0%BD%D0%B8%D0%B9&color=5b8cff&labelColor=111418&cacheSeconds=3600)](https://github.com/HexArchy/hex-launcher/releases)
[![License](https://img.shields.io/badge/license-PolyForm%20Strict-ff6b9d?style=flat-square&labelColor=111418)](LICENSE)
[![Rust + Tauri 2](https://img.shields.io/badge/Rust%20%2B%20Tauri%202-7b5bff?style=flat-square&logo=rust&logoColor=white&labelColor=111418)](docs/ARCHITECTURE.md)

<br>

<a href="https://github.com/HexArchy/hex-launcher/releases/latest"><img src="https://img.shields.io/badge/⬇%20%20%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C-%D0%BF%D0%BE%D1%81%D0%BB%D0%B5%D0%B4%D0%BD%D1%8E%D1%8E%20%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8E-c45bff?style=for-the-badge&labelColor=5b8cff" alt="Скачать последнюю версию" height="44"></a>

</div>

<br>

Большой фон выбранной игры, одна лента обложек, время в игре и запуск одной кнопкой. Мышь, клавиатура или геймпад.
Hex Launcher сам находит игры всех лаунчеров на компьютере, а после входа в магазины показывает и купленные, но не установленные.
Без рекламы и телеметрии, ничто не мешает нажать «Играть».

<table>
  <tr>
    <td align="center" width="25%">🎮<br><b>Одна библиотека</b><br><sub>все магазины в одной ленте, дубликаты в одной плитке</sub></td>
    <td align="center" width="25%">🛋️<br><b>Как на консоли</b><br><sub>геймпад в приоритете, вибрация, полный экран по <kbd>F11</kbd></sub></td>
    <td align="center" width="25%">💻<br><b>Три системы</b><br><sub>Windows, macOS и Linux, подписанные автообновления</sub></td>
    <td align="center" width="25%">🔒<br><b>Приватность</b><br><sub>без рекламы и телеметрии, другие лаунчеры только читаются</sub></td>
  </tr>
</table>

## ✨ Что нового в 0.4.2

- **Вышли версии для macOS и Linux.** Нотаризованный `.dmg` для Apple Silicon и Intel, `AppImage` / `deb` / `rpm` для Linux; обновляются сами, как и версия для Windows (в Linux — AppImage).
- **Windows-игры на Mac.** Бутылки CrossOver и Whisky находятся сами, их игры попадают в библиотеку и запускаются одной кнопкой.
- **Метка «На Mac»** у каждой игры: нативно, через CrossOver, с проблемами или не пойдёт — по данным Steam и ProtonDB.
- **Магазин грузится примерно вдвое быстрее**, фоны сменяются спокойнее, у всех магазинов качественные обложки.

Полный список: [CHANGELOG.md](CHANGELOG.md).

## 📸 Скриншоты

<table>
  <tr>
    <td width="50%"><img src="docs/media/home.png" alt="Главная"><br><b>Главная.</b> Выбранная игра на весь экран, одна лента обложек, «Играть», время в игре.</td>
    <td width="50%"><img src="docs/media/game.png" alt="Страница игры"><br><b>Страница игры.</b> Логотип, фон, «Играть», время в игре, трофеи.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/library.png" alt="Библиотека"><br><b>Библиотека.</b> Установленные, все купленные, избранное. Фильтры одной строкой.</td>
    <td width="50%"><img src="docs/media/store.png" alt="Магазин"><br><b>Магазин.</b> Скидки, бесплатные игры и список желаемого с целевой ценой.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/trophies.png" alt="Трофеи"><br><b>Трофеи.</b> Достижения как на консоли, с редкостью.</td>
    <td width="50%"><img src="docs/media/friends.png" alt="Друзья"><br><b>Друзья.</b> Кто в сети и во что играет.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/stats.png" alt="Статистика"><br><b>Статистика.</b> Время в игре по дням и месяцам, топ игр.</td>
    <td width="50%"><img src="docs/media/gamepad.png" alt="Подсказки геймпада"><br><b>Геймпад.</b> Подсказки под ваш геймпад; любой экран работает без мыши.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/media/addons.png" alt="Аддоны"><br><b>Аддоны.</b> Ряды, темы и интеграции включаются одним переключателем.</td>
    <td width="50%"><img src="docs/media/mcp.png" alt="MCP"><br><b>ИИ-ассистент (MCP).</b> Один переключатель, по умолчанию выключен, с журналом.</td>
  </tr>
</table>

## 🧩 Возможности

| | |
|---|---|
| **Все игры на одном экране** | Все лаунчеры на компьютере в одной библиотеке (таблица ниже) и ваши собственные игры. Одна и та же игра из разных магазинов — одна плитка. |
| **Купленные, но не установленные** | Вход на сайте самого магазина; лаунчер никогда не видит ваш пароль. |
| **Трофеи, друзья, статистика** | Трофеи с редкостью, друзья Steam и во что они играют, время в игре по дням и месяцам. |
| **Вкладка «Магазин»** | Цены по регионам и в магазинах ключей, скидки, бесплатные игры, список желаемого с целевой ценой. |
| **Красиво сразу** | Качественные обложки для всех магазинов, плавная смена лучших фонов игры, по желанию — улучшение мелких обложек через Real-ESRGAN. |
| **Как на консоли** | Геймпад в приоритете: вибрация и подсветка DualSense на поддерживаемых геймпадах, подсказки кнопок PlayStation, Xbox и Switch; клавиатура и мышь тоже; полный экран по `F11`. |
| **Windows-игры на Mac** | Бутылки CrossOver / Whisky — отдельный ряд в библиотеке с запуском одной кнопкой; у каждой игры видно, пойдёт ли она на вашем Mac. |
| **Смена аккаунтов** | Несколько аккаунтов магазина, переключение в один клик. |
| **Аддоны** | Ряды, экраны, темы и даже интеграции магазинов добавляются или заменяются аддонами. Форк не нужен. |
| **ИИ-ассистент (MCP)** | По желанию, по умолчанию выключен. Ассистент может смотреть библиотеку; запуск игры всегда требует вашего «да». |
| **Импорт из Playnite** | Игры, время и избранное переносятся за один шаг (Windows). |
| **Автообновление** | Подписанные обновления из релизов GitHub на всех трёх системах. |
| **Приватность по умолчанию** | Другие лаунчеры только читаются, телеметрии нет; ключи аккаунтов — в Windows DPAPI, связке ключей macOS или Secret Service в Linux. |

### Что находит на каждой системе

| | 🪟 Windows | 🍎 macOS | 🐧 Linux |
|---|:---:|:---:|:---:|
| Steam | ✅ | ✅ | ✅ обычный, Flatpak, Snap |
| Epic Games | ✅ | ✅ | ✅ через Heroic |
| GOG Galaxy | ✅ | ✅ | ✅ через Heroic |
| Battle.net | ✅ | ✅ | |
| EA app · Riot · Ubisoft Connect | ✅ | | |
| Hydra, лаунчеры Minecraft (Prism, TLauncher, CurseForge, Modrinth …) | ✅ | | |
| Heroic | | ✅ | ✅ |
| Lutris | | | ✅ |
| Бутылки CrossOver / Whisky | | ✅ | |
| Свои игры | ✅ | ✅ | ✅ |

## ⬇️ Установка

Всё лежит на странице [последнего релиза](https://github.com/HexArchy/hex-launcher/releases/latest). Выберите свою систему:

| | файл | требования |
|---|---|---|
| 🪟 **Windows** | `HexLauncher-Setup-x.y.z.exe` | Windows 10 / 11, 64-бит |
| 🍎 **macOS**, Apple Silicon (M1 и новее) | `HexLauncher-x.y.z-darwin-aarch64.dmg` | macOS 11 Big Sur и новее |
| 🍎 **macOS**, Intel | `HexLauncher-x.y.z-darwin-x86_64.dmg` | macOS 11 Big Sur и новее |
| 🐧 **Linux**, любой дистрибутив | `HexLauncher-x.y.z-x86_64.AppImage` | x86-64, WebKitGTK 4.1 |
| 🐧 **Linux**, Debian / Ubuntu / Mint | `HexLauncher-x.y.z-amd64.deb` | Ubuntu 22.04+ или похожий |
| 🐧 **Linux**, Fedora / openSUSE | `HexLauncher-x.y.z-x86_64.rpm` | Fedora 38+ или похожий |

При первом запуске на любой системе открывается короткий мастер. Любой шаг можно пропустить и найти потом в настройках.

### 📦 Менеджеры пакетов

```sh
# Windows (на проверке в winget-pkgs, пока недоступно)
winget install HexArchy.HexLauncher

# macOS
brew install --cask hexarchy/tap/hex-launcher
```

Пакет winget ждёт проверки ([microsoft/winget-pkgs#506310](https://github.com/microsoft/winget-pkgs/pull/506310)); пока его не приняли, берите установщик со страницы релиза. Hex Launcher обновляется сам, поэтому `winget upgrade` и `brew upgrade` не нужны.

### 🪟 Windows

1. Запустите **`HexLauncher-Setup-x.y.z.exe`**. Права администратора не нужны: ставится только для вашей учётной записи.
2. Microsoft Edge WebView2 установится сам, если его нет.

> **«Система Windows защитила ваш компьютер» / «Неизвестный издатель»?**
> Установщик не подписан платным сертификатом, поэтому SmartScreen предупреждает о любой новой программе небольшого автора.
> Нажмите **Подробнее**, затем **Выполнить в любом случае**. Файл можно сверить с `SHA256SUMS.txt` из релиза:
> `Get-FileHash .\HexLauncher-Setup-x.y.z.exe -Algorithm SHA256`. Обновления внутри программы проверяются ключом проекта.

### 🍎 macOS

1. Откройте `.dmg` для своего Mac (меню Apple > Об этом Mac: «Apple M…» — это Apple Silicon) и перетащите **Hex Launcher** в **Программы**.
2. Запускайте из Launchpad или «Программ». Приложение подписано Apple Developer ID и нотаризовано Apple, поэтому открывается без предупреждений.

**Windows-игры на Mac.** Установите [CrossOver](https://www.codeweavers.com/crossover) или [Whisky](https://getwhisky.app), поставьте игру (или Steam для Windows) в бутылку — и Hex Launcher покажет её в библиотеке с запуском одной кнопкой.
У каждой игры есть метка **«На Mac»**: *нативно*, *через CrossOver*, *с проблемами* или *не пойдёт* — по данным Steam и ProtonDB. Если CrossOver установлен, на главной появляются и Windows-игры, которые хорошо в нём работают.
Главная на Mac показывает игры, которые на нём запустятся; остальные остаются в библиотеке.

### 🐧 Linux

- **AppImage:** `chmod +x HexLauncher-*.AppImage`, затем запустите. Обновляется сам.
- **deb:** `sudo apt install ./HexLauncher-x.y.z-amd64.deb`
- **rpm:** `sudo dnf install ./HexLauncher-x.y.z-x86_64.rpm`

Работает на обычных дистрибутивах и в режиме рабочего стола Steam Deck; игры Proton сопоставляются с их Windows-сборками. Версия для Linux новая: если что-то не так, [напишите issue](https://github.com/HexArchy/hex-launcher/issues).

## 🔒 Приватность

Без рекламы и телеметрии. Лаунчер только читает файлы библиотек других лаунчеров, никогда не трогает процессы игр, а ключи аккаунтов хранит в системном хранилище секретов (DPAPI, связка ключей, Secret Service).
В сеть ходит только за обложками, данными об играх (Steam, ProtonDB), в магазины, куда вы вошли, и за проверкой обновлений (подробности в вопросах ниже).

## ❓ Вопросы

<details><summary><b>Это безопасно? Установщик для Windows не подписан.</b></summary>

Код открыт для чтения, в каждом релизе есть SHA-256 всех файлов, а встроенный апдейтер принимает только файлы, подписанные ключом проекта (на всех трёх системах).
Приложение для macOS подписано Apple Developer ID и нотаризовано Apple. Предупреждение SmartScreen в Windows означает только «эту программу пока скачивали немногие».

</details>

<details><summary><b>Он что-то меняет в других лаунчерах?</b></summary>

Нет. Он читает файлы их библиотек и запускает игры их обычными ссылками. Процессы игр никогда не трогаются (никаких инъекций и доступа к памяти), поэтому античиты не затрагиваются.

</details>

<details><summary><b>Пойдёт ли Windows-игра на моём Mac?</b></summary>

Смотрите строку «На Mac» в карточке игры. *Нативно* — у игры в Steam есть версия для macOS. *Через CrossOver* — игра уже в бутылке или, по ProtonDB, хорошо работает под Wine (platinum / gold).
*С проблемами* (silver / bronze) обычно запускается, но может потребовать настройки; *не пойдёт* — известно, что не работает (часто из-за античита). Игры с античитом уровня ядра (Valorant, многие шутеры) под Wine не запускаются вовсе.

</details>

<details><summary><b>Окно не открывается (Windows).</b></summary>

Лаунчер пробует цепочку починок: переустанавливает WebView2, при необходимости скачивает отдельную копию (около 420 МБ, один раз) и предлагает убрать блокировки, оставленные «оптимизаторами».
Если не помогло, создайте issue и приложите `%USERPROFILE%\.hex-launcher\logs\startup.log`.

</details>

<details><summary><b>Где мои данные?</b></summary>

| | данные | программа |
|---|---|---|
| Windows | `%USERPROFILE%\.hex-launcher` | `%LOCALAPPDATA%\Hex Launcher` |
| macOS | `~/Library/Application Support/Hex Launcher` (кэш и журналы в `~/Library/Caches`, `~/Library/Logs`) | `/Applications/Hex Launcher.app` |
| Linux | `~/.local/share/hex-launcher` (кэш в `~/.cache`, журналы в `~/.local/state`) | куда поставил пакет |

Другая папка: задайте `HEX_DATA` или положите папку `data` рядом с программой (портативный режим). Деинсталлятор в Windows спрашивает, удалять ли данные; по умолчанию они остаются.

</details>

<details><summary><b>Что он отправляет в сеть?</b></summary>

Обложки и данные Steam (только номер игры), сводки ProtonDB на macOS (только номер игры), запросы в магазины, куда вы вошли (чтобы показать купленное), проверку обновлений в релизах этого репозитория
и, только если вы сами выберете, загрузку Real-ESRGAN (около 45 МБ) и WebView2. Телеметрии и рекламы нет. Без сети работает с тем, что уже есть на компьютере.

</details>

## 🧱 Аддоны

Аддон — небольшой пакет, который добавляет ряд на главную, пункт в меню игры, тему, список игр или настройку и может заменить интеграцию магазина.
Аддоны работают в песочнице с явными разрешениями, и их можно писать и распространять под любой лицензией, даже коммерчески ([исключение для аддонов](ADDONS-EXCEPTION.md)).
Раз аддоны меняют почти всё, форкать лаунчер не нужно. Начните с [`docs/addons.md`](docs/addons.md) и примеров в [`examples/addons`](examples/addons).

## 🤖 ИИ-ассистент (MCP)

В «Настройки > MCP» один переключатель (по умолчанию выключен). Если включить, ассистент вроде Claude Desktop или Claude Code может запустить лаунчер с `--mcp` и спрашивать про библиотеку и статистику.
Доступ в основном на чтение, с ограничением частоты и журналом; произвольный код не выполняется, а запуск игры всегда требует подтверждения в самом лаунчере. Подробно: [`docs/mcp.md`](docs/mcp.md).
Для разработчиков есть отдельный сервер (`hex-mcp-dev`, см. `.mcp.json`): через него агенты собирают, водят и снимают скриншоты приложения.

## 🎛️ Управление

| | Клавиатура | Xbox | PlayStation |
|---|---|:---:|:---:|
| Играть / выбрать | `Enter` | A | ✕ |
| Назад | `Esc` | B | ◯ |
| Меню игры | `Menu` | X | ▢ |
| Поиск | `Ctrl F` | Y | △ |
| Игры ↔ Магазин | `Ctrl ←` `Ctrl →` | LB / RB | L1 / R1 |
| Страница влево / вправо | | LT / RT | L2 / R2 |
| Фильтры | | View | Create |
| Настройки | | Menu | Options |
| Полный экран | `F11` | | |

Поиск начинается, если просто начать печатать. Подсказки кнопок внизу экрана подстраиваются под геймпад (PlayStation, Xbox или Switch).

## 🛠️ Сборка из исходников

Нужны Rust (stable; MSVC в Windows, Xcode Command Line Tools в macOS, dev-пакеты WebKitGTK 4.1 в Linux) и `tauri-cli` 2.
Команды и правила — в [`AGENTS.md`](AGENTS.md), устройство — в [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), слой macOS / Linux — в [`docs/platform.md`](docs/platform.md).

```powershell
# Windows: установщик в dist\
cargo install tauri-cli --version "^2" --locked --root target\tools
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

```bash
# macOS / Linux: пакеты в target/release/bundle/
cargo install tauri-cli --version "^2" --locked
tools/stage-ui.sh '{"build":{"frontendDist":"../../target/ui-dist"},"bundle":{"createUpdaterArtifacts":false}}'
cd crates/hex-app && cargo tauri build --config ../../target/ci-config.json   # --bundles app,dmg  или  appimage,deb,rpm
```

Как помочь: [`CONTRIBUTING.md`](CONTRIBUTING.md). Безопасность: [`SECURITY.md`](SECURITY.md). Изменения: [`CHANGELOG.md`](CHANGELOG.md).

## 💬 Участие

Issues и идеи приветствуются. Сначала прочитайте [`CONTRIBUTING.md`](CONTRIBUTING.md) (интерфейс остаётся спокойным, каждый экран работает с мышью, клавиатурой и геймпадом, каждая строка есть на русском и английском). Сообщения об уязвимостях: [`SECURITY.md`](SECURITY.md).

## 📜 Лицензия

Исходный код открыт по лицензии [PolyForm Strict 1.0.0](LICENSE): бесплатно для личного и некоммерческого использования; копировать, изменять и распространять код или свои сборки нельзя.
**Исключение — аддоны**: их можно делать и распространять под любой лицензией, в том числе коммерчески ([ADDONS-EXCEPTION.md](ADDONS-EXCEPTION.md)).
Сторонние лицензии и Real-ESRGAN: [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt). Логотипы магазинов — [Simple Icons](https://simpleicons.org) (CC0).
Названия игр и магазинов, обложки и фоны на скриншотах принадлежат их владельцам; программа их не содержит, они берутся с вашего компьютера или из магазинов.
CrossOver — товарный знак CodeWeavers; Hex Launcher не связан с ним, с Whisky, Valve или каким-либо магазином.

<div align="center">
<br>
<sub>Сделано для друзей, которые просто хотят нажать «Играть».</sub>
</div>
