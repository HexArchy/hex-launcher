// Strings of GeForce NOW in a game's menu (js/stream.js), of connecting a game pad (js/parts/padpair.js) and of the interface sounds
// (js/sounds.js); i18n.js adds them to its two dictionaries.
export const ru = {
  'gfn.any': 'Играть не на этом ПК', 'gfn.play': 'Играть через GeForce NOW', 'gfn.open': 'Открыть GeForce NOW', 'gfn.playHint': 'По вашему ярлыку. Время игры Hex не увидит', 'gfn.openHint': 'Игру выберете там. Время игры Hex не увидит',
  'gfn.starting': 'Запускаю в GeForce NOW', 'gfn.opened': 'Найдите игру в GeForce NOW', 'gfn.openedTip': 'Найдите игру в GeForce NOW. Если создать там её ярлык, Hex будет запускать её сразу',
  'gfn.gone': 'GeForce NOW на этом компьютере не найден', 'gfn.fail': 'Не удалось открыть GeForce NOW', 'gfn.fit': '{fit}. Возможно, она есть в GeForce NOW', 'gfn.fitHas': '{fit}. Можно играть через GeForce NOW',
  'pp.row': 'Подключить геймпад', 'pp.rowHint': 'Без провода, по Bluetooth', 'pp.which': 'Какой у вас геймпад?', 'pp.8bitdo': '8BitDo и похожие',
  'pp.how.dualsense': 'Держите PS и Create слева от сенсорной панели, пока подсветка не начнёт часто мигать.', 'pp.how.dualshock4': 'Держите PS и SHARE слева от сенсорной панели, пока подсветка не начнёт часто мигать.',
  'pp.how.xbox': 'Включите геймпад кнопкой Xbox. Затем держите кнопку сопряжения на верхнем торце, пока кнопка Xbox не замигает часто.',
  'pp.how.switch': 'Держите маленькую кнопку сверху, рядом с разъёмом, пока огоньки не побегут.',
  'pp.how.8bitdo': 'Включите геймпад и держите кнопку сопряжения три секунды, пока огоньки не замигают часто. Если есть переключатель режимов, поставьте X.', 'pp.how.8bitdoMac': 'Включите геймпад и держите кнопку сопряжения три секунды, пока огоньки не замигают часто. Если есть переключатель режимов, поставьте A.',
  'pp.then': 'Потом выберите геймпад в списке Bluetooth, вернитесь в Hex и нажмите на нём любую кнопку.', 'pp.open': 'Открыть Bluetooth', 'pp.fail': 'Не удалось открыть настройки Bluetooth', 'pp.came': 'Геймпад подключён: {name}', 'pp.cameAny': 'Геймпад подключён',
  'snd.row': 'Звуки интерфейса', 'snd.hint': 'Тихие, только в меню Hex. Во время игры молчат',
};
export const en = {
  'gfn.any': 'Play from elsewhere', 'gfn.play': 'Play through GeForce NOW', 'gfn.open': 'Open GeForce NOW', 'gfn.playHint': 'With your shortcut. Hex cannot count the play time', 'gfn.openHint': 'You choose the game there. Hex cannot count the play time',
  'gfn.starting': 'Starting in GeForce NOW', 'gfn.opened': 'Find the game in GeForce NOW', 'gfn.openedTip': 'Find the game in GeForce NOW. Create a shortcut to it there, and Hex will start it directly',
  'gfn.gone': 'GeForce NOW was not found on this computer', 'gfn.fail': 'Could not open GeForce NOW', 'gfn.fit': '{fit}. GeForce NOW may have it', 'gfn.fitHas': '{fit}. You can play it through GeForce NOW',
  'pp.row': 'Connect a controller', 'pp.rowHint': 'Without a cable, over Bluetooth', 'pp.which': 'Which controller do you have?', 'pp.8bitdo': '8BitDo and similar',
  'pp.how.dualsense': 'Hold PS and Create, left of the touchpad, until the light flashes quickly.', 'pp.how.dualshock4': 'Hold PS and SHARE, left of the touchpad, until the light flashes quickly.',
  'pp.how.xbox': 'Turn the controller on with the Xbox button. Then hold the pair button on its top edge until the Xbox button flashes quickly.',
  'pp.how.switch': 'Hold the small button on the top, next to the port, until the lights run back and forth.',
  'pp.how.8bitdo': 'Turn the controller on and hold the pair button for three seconds until the lights flash quickly. If it has a mode switch, set it to X.', 'pp.how.8bitdoMac': 'Turn the controller on and hold the pair button for three seconds until the lights flash quickly. If it has a mode switch, set it to A.',
  'pp.then': 'Then choose it in the Bluetooth list, come back to Hex and press any button on it.', 'pp.open': 'Open Bluetooth', 'pp.fail': 'Could not open the Bluetooth settings', 'pp.came': 'Controller connected: {name}', 'pp.cameAny': 'Controller connected',
  'snd.row': 'Interface sounds', 'snd.hint': 'Quiet, only in the menus of Hex. Silent during a game',
};
