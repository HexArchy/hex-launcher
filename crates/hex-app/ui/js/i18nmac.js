// macOS: what the texts must say there. `ru` / `en` replace whole strings; `fix` then renames what is left in any string, also in
// ones written later for Windows: the computer and the keys.
export const ru = {
  'launch.why.denied': 'macOS не разрешила запуск',
  'exit.toTray': 'Скрыть в строку меню', 'set.w.tray': 'Значок в строке меню', 'set.w.trayHint': 'Закрытое окно остаётся в строке меню; выйти можно из меню значка',
  'set.w.miniHint': 'Окно не появится при старте (останется в строке меню или в Dock)', 'set.w.bigPadHint': 'Окно откроется на весь экран, даже если оно скрыто',
  'dl.restartNote': '{app} на несколько секунд закроется и снова откроется в фоне.',
  'cg.dropRejected': 'Перетащите приложение (.app) или ссылку на игру', 'cg.pickFilter': 'Приложения и ссылки',
  'home.moving': 'Двигайте влево и вправо, ⏎ или A — готово', 'set.h.moving': 'Стрелки двигают, ⏎ или B — готово',
  'wz.r.doneText': 'Управление: стрелки и ⏎, Esc назад, ⌃⌘F полный экран. Просто начните печатать, чтобы найти игру. Геймпад: A играть, B назад, LB и RB переключают «Игры» и «Магазин».',
  'fs.err.file': 'Этот файл не подходит: нужно приложение игры (.app)', 'addon.dev.linkHint': 'Папка, где лежит hexaddon.json. В Finder выделите её и нажмите ⌥⌘C.',
  'addon.askHint': 'Путь к файлу .hexaddon или к папке. В Finder выделите файл и нажмите ⌥⌘C.', 'addon.askPh': '/Users/.../дополнение.hexaddon',
  'addon.exe.addPh': '/Users/.../Games',
  'set.cat.mediaHint': 'Ваши снимки и записи, сделанные в Steam',
  'md.emptyHint': 'Снимки и записи Steam появятся здесь сами. Снимки экрана macOS Hex не читает: среди них бывает личное',
  'sync.rowHint': 'Hex одинаковый на всех ваших ПК, через вашу папку: iCloud Drive, OneDrive, Syncthing, сетевой диск',
  'dl.pauseNote': 'На паузе {app} закрыт. Он откроется в фоне, когда вы продолжите загрузку.',
  'set.w.miniHintBar': 'Окно не появится при старте, только значок в Dock',
  'pr.h.admin': 'Решаете только вы, в окне macOS. Оно открыто поверх остальных.',
  'md.reveal': 'Показать в Finder',
};
export const en = {
  'launch.why.denied': 'macOS did not allow the start',
  'exit.toTray': 'Hide to the menu bar', 'set.w.tray': 'Icon in the menu bar', 'set.w.trayHint': 'A closed window stays in the menu bar; quit from the icon menu',
  'set.w.miniHint': 'No window at start (it stays in the menu bar or the Dock)', 'set.w.bigPadHint': 'The window opens full screen, even when it is hidden',
  'dl.restartNote': '{app} will close for a few seconds and open again in the background.',
  'cg.dropRejected': 'Drop an application (.app) or a game link', 'cg.pickFilter': 'Applications and links',
  'home.moving': 'Move left and right, ⏎ or A when done', 'set.h.moving': 'Arrows move it, ⏎ or B when done',
  'wz.r.doneText': 'Controls: arrows and ⏎, Esc to go back, ⌃⌘F for full screen. Just start typing to find a game. Gamepad: A play, B back, LB and RB switch between Games and Store.',
  'fs.err.file': 'This file does not fit: pick the application of the game (.app)', 'addon.dev.linkHint': 'The folder with hexaddon.json. In the Finder select it and press ⌥⌘C.',
  'addon.askHint': 'The path to a .hexaddon file or a folder. In the Finder select it and press ⌥⌘C.', 'addon.askPh': '/Users/.../addon.hexaddon',
  'addon.exe.addPh': '/Users/.../Games',
  'set.cat.mediaHint': 'Your own captures made with Steam',
  'md.emptyHint': 'Captures made with Steam show up here by themselves. Hex does not read macOS screenshots: some of them are private',
  'sync.rowHint': 'The same Hex on all your PCs, through your own folder: iCloud Drive, OneDrive, Syncthing, a network drive',
  'dl.pauseNote': '{app} stays closed while paused. It opens in the background when you resume.',
  'set.w.miniHintBar': 'No window at start, only the icon in the Dock',
  'pr.h.admin': 'Only you decide, in the window of macOS. It is above all the others.',
  'md.reveal': 'Show in Finder',
};
// this computer is a Mac, another one may be anything
const FIX = [
  [/((?:^|[^А-Яа-яЁё])(?:[Ээ]тот|[Ээ]том|[Ээ]того|одном|на|моём) )ПК(?![А-Яа-яЁё])/g, '$1Mac'], [/\b([Tt]his|[Mm]y|one|the) PC\b/g, '$1 Mac'],
  [/ПК с этой/g, 'Компьютеры с этой'], [/между ПК/g, 'между компьютерами'], [/ругой ПК/g, 'ругой компьютер'], [/ругого ПК/g, 'ругого компьютера'], [/(ругом|втором) ПК/g, '$1 компьютере'],
  [/ругих ПК/g, 'ругих компьютеров'], [/ругие ПК/g, 'ругие компьютеры'], [/всех ваших ПК/g, 'всех ваших компьютерах'], [/ваших ПК/g, 'ваших компьютеров'],
  [/^PCs\b/g, 'Computers'], [/\bPCs\b/g, 'computers'], [/\bPC\b/g, 'computer'],
];
const KEYS = [
  [/\bF11\b/g, '⌃⌘F'], [/\bF2\b/g, '⌥⌘F'], [/\bF10\b/g, '⇧⌘M'], [/\bCtrl ?\+ ?/g, '⌘'],
];
const run = (dict, list) => { for (const k of Object.keys(dict)) for (const [re, to] of list) dict[k] = dict[k].replace(re, to); };
export const fix = (dict) => run(dict, [...FIX, ...KEYS]);
/** For the languages in lang/: the keys, and that language's own words for the computer. */
export const fixKeys = (dict, words = []) => run(dict, [...words, ...KEYS]);
