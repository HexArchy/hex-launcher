// Open-source browser games of the public demo, self-hosted under /games/ (fetched and pinned by tools/build-site.ps1;
// licenses on the credits page). Holds what a game page and a tile need, in both languages.

const H = 3600, D = 86400;

/** `pad`: 'native' when the game reads the gamepad itself, else a map of standard-layout buttons to keys sent into the game.
 *  `aim`: the game has `hexAim` (site/games/<key>/hex.js) for the right stick. `touch`: the buttons drawn over it on a touch screen (games
 *  without it take touches themselves). `keys`: other names for keys (Ctrl with W would close the tab). `lang`: its address takes a language.
 *  `url` is relative to /games/. */
export const GAMES = [
  {
    key: 'freedoom', title: 'Freedoom', url: 'freedoom/index.html', ready: 'message', sizeMB: 14,
    hours: 12, lastDays: 0.2, favorite: true, genres: [1],
    developers: ['Freedoom contributors'], publishers: ['Freedoom project'], released: { en: 'Jan 29, 2024 (0.13.0)', ru: '29 янв. 2024 (0.13.0)' },
    engine: 'Dwasm (PrBoom+ for WebAssembly)', license: 'BSD-3-Clause (game data) · GPL-2.0 (engine)',
    pad: 'native', keys: { x: 'Control' }, touch: { move: true, buttons: [['ok', 'Enter'], ['fire', 'Control'], ['open', ' ']] },
    en: {
      short: 'A complete, free first-person shooter: thirty-six levels of fast run-and-gun action, with all-new free art, music and sound.',
      about: [
        'Freedoom is a free and open-source game made by a community of artists and mappers. Every level, monster, weapon and sound is original work, released under a BSD license.',
        'Here it runs on Dwasm, a WebAssembly build of the PrBoom+ engine, right inside the page: nothing to install.',
        'Controls: arrows or WASD to move, X or left click to fire, Space to open doors, 1-7 to switch weapons, Esc for the game menu. Click the game to aim with the mouse. A gamepad works too.',
      ],
    },
    ru: {
      short: 'Полноценный бесплатный шутер от первого лица: тридцать шесть уровней быстрого экшена, вся графика, музыка и звуки свои и свободные.',
      about: [
        'Freedoom — свободная игра с открытым кодом, которую делает сообщество художников и авторов карт. Все уровни, монстры, оружие и звуки — оригинальная работа под лицензией BSD.',
        'Здесь она работает на Dwasm — сборке движка PrBoom+ для WebAssembly — прямо на странице, без установки.',
        'Управление: стрелки или WASD — движение, X или левая кнопка мыши — огонь, пробел — открыть дверь, 1-7 — оружие, Esc — меню игры. Щёлкните по игре, чтобы целиться мышью. Геймпад тоже работает.',
      ],
    },
  },
  {
    key: 'hexgl', title: 'HexGL', url: 'hexgl/index.html', ready: 'load', sizeMB: 12,
    hours: 5, lastDays: 1.4, favorite: false, genres: [9, 1],
    developers: ['Thibaut Despoulain (BKcore)'], publishers: ['BKcore'], released: { en: '2012', ru: '2012' },
    engine: 'three.js, WebGL', license: 'MIT (code and art) · CC BY 3.0 and public domain (sounds)',
    pad: 'native',
    en: {
      short: 'A futuristic anti-gravity racer: a ship, a neon track over the city and a clock that never stops.',
      about: [
        'HexGL is a fast-paced racing game made with HTML5, JavaScript and WebGL by Thibaut Despoulain. Its code and art are open source under the MIT license.',
        'Controls: Up arrow to accelerate, Left and Right to steer, A and D for the air brakes. A gamepad works too. Pick the quality and press Start.',
      ],
    },
    ru: {
      short: 'Футуристические гонки на антигравитационном болиде: неоновая трасса над городом и время, которое не ждёт.',
      about: [
        'HexGL — быстрая гоночная игра на HTML5, JavaScript и WebGL, автор — Тибо Деспуален. Код и графика открыты под лицензией MIT.',
        'Управление: стрелка вверх — газ, влево и вправо — поворот, A и D — воздушные тормоза. Геймпад тоже работает. Выберите качество и нажмите Start.',
      ],
    },
  },
  {
    key: 'hextris', title: 'Hextris', url: 'hextris/index.html', ready: 'load', sizeMB: 1,
    hours: 3, lastDays: 2.5, favorite: true, genres: [4, 23],
    developers: ['Logan Engstrom', 'Garrett Finucane', 'Noah Moroze', 'Michael Yang'], publishers: ['Hextris'], released: { en: '2014', ru: '2014' },
    engine: 'HTML5 canvas', license: 'GPL-3.0',
    pad: { 14: 'ArrowLeft', 15: 'ArrowRight', 13: 'ArrowDown', 0: 'Enter', 9: 'p' },
    en: {
      short: 'A fast puzzle game inspired by Tetris: rotate the hexagon and match the colours before the blocks pile up.',
      about: [
        'Hextris is a free and open-source puzzle game. Blocks fall towards a hexagon in the middle; rotate it so that three or more blocks of one colour meet and clear.',
        'Controls: Left and Right arrows (or A and D) rotate, Down speeds the blocks up, P pauses. On a gamepad: the d-pad and A.',
      ],
    },
    ru: {
      short: 'Быстрая головоломка в духе тетриса: вращайте шестиугольник и собирайте цвета, пока блоки не заполнили поле.',
      about: [
        'Hextris — свободная головоломка с открытым кодом. Блоки летят к шестиугольнику в центре; поверните его так, чтобы три и больше блоков одного цвета встретились и исчезли.',
        'Управление: стрелки влево и вправо (или A и D) — поворот, вниз — ускорить блоки, P — пауза. На геймпаде: крестовина и A.',
      ],
    },
  },
  {
    key: '2048', title: '2048', url: '2048/index.html', ready: 'load', sizeMB: 1,
    hours: 4, lastDays: 4, favorite: false, genres: [4],
    developers: ['Gabriele Cirulli'], publishers: ['Gabriele Cirulli'], released: { en: 'Mar 9, 2014', ru: '9 мар. 2014' },
    engine: 'HTML, CSS, JavaScript', license: 'MIT (game) · Apache-2.0 (Clear Sans font)',
    pad: { 12: 'ArrowUp', 13: 'ArrowDown', 14: 'ArrowLeft', 15: 'ArrowRight' },
    en: {
      short: 'Slide the tiles, join the numbers, reach 2048. Easy to learn, hard to stop.',
      about: [
        '2048 is the open-source puzzle by Gabriele Cirulli, based on 1024 by Veewo Studio and conceptually similar to Threes by Asher Vollmer.',
        'Controls: arrow keys or WASD move all the tiles; two tiles with the same number merge into one. On a gamepad: the d-pad.',
      ],
    },
    ru: {
      short: 'Двигайте плитки, складывайте числа, доберитесь до 2048. Легко начать, трудно остановиться.',
      about: [
        '2048 — головоломка с открытым кодом от Габриэле Чирулли, по мотивам 1024 от Veewo Studio и в духе Threes Ашера Воллмера.',
        'Управление: стрелки или WASD сдвигают все плитки; две плитки с одинаковым числом сливаются в одну. На геймпаде: крестовина.',
      ],
    },
  },
  {
    key: 'adarkroom', title: 'A Dark Room', url: 'adarkroom/index.html', ready: 'load', sizeMB: 10,
    hours: 7, lastDays: 6, next: 1000, favorite: false, genres: [25, 23],
    developers: ['Doublespeak Games'], publishers: ['Doublespeak Games'], released: { en: '2013', ru: '2013' },
    engine: 'HTML, JavaScript', license: 'MPL-2.0', lang: 'lang',
    pad: null,
    en: {
      short: 'A minimalist text adventure. The fire is dead and the room is freezing. Light the fire, and see what comes.',
      about: [
        'A Dark Room starts with one button and grows into a world: a village to build, a wilderness to explore and a mystery to uncover.',
        'Its source is open under the Mozilla Public License 2.0. Played with the mouse; the game is in English and Russian here.',
      ],
    },
    ru: {
      short: 'Минималистичное текстовое приключение. Огонь погас, в комнате холодно. Разожгите огонь — и посмотрите, что будет.',
      about: [
        'A Dark Room начинается с одной кнопки и разрастается в целый мир: деревня, которую надо построить, пустоши, которые надо исследовать, и тайна, которую надо раскрыть.',
        'Код открыт под лицензией Mozilla Public License 2.0. Играется мышью; здесь игра на английском и русском.',
      ],
    },
  },
  {
    key: 'spacehuggers', title: 'Space Huggers', url: 'spacehuggers/index.html', ready: 'load', sizeMB: 1,
    hours: 6, lastDays: 0.5, favorite: true, genres: [1, 23],
    developers: ['Frank Force (KilledByAPixel)'], publishers: ['Frank Force'], released: { en: 'Sep 2021', ru: 'сент. 2021' },
    engine: 'LittleJS', license: 'GPL-3.0',
    pad: 'native', touch: { move: true, buttons: [['jump', 'ArrowUp'], ['fire', 'z'], ['bomb', 'c'], ['roll', 'x']] },
    en: {
      short: 'A run-and-gun where everything breaks and burns: land on a base, clear it out, go to the next one. Levels are new every time.',
      about: [
        'Space Huggers was made for js13kGames 2021, a contest for games of at most 13 kilobytes. Up to four players with gamepads can play together.',
        'Controls: arrows or WASD to move, jump and climb, Z or left click to fire, X to roll, C to throw a grenade. A gamepad works too.',
      ],
    },
    ru: {
      short: 'Беги и стреляй там, где всё ломается и горит: высадитесь на базу, зачистите её и летите к следующей. Уровни каждый раз новые.',
      about: [
        'Space Huggers сделана для js13kGames 2021 — конкурса игр не больше 13 килобайт. С геймпадами можно играть вчетвером.',
        'Управление: стрелки или WASD — движение, прыжок и лестницы, Z или левая кнопка мыши — огонь, X — кувырок, C — граната. Геймпад тоже работает.',
      ],
    },
  },
  {
    key: 'underrun', title: 'Underrun', url: 'underrun/index.html', ready: 'load', sizeMB: 1,
    hours: 3, lastDays: 2.6, favorite: false, genres: [1, 23],
    developers: ['Dominic Szablewski (PhobosLab)'], publishers: ['PhobosLab'], released: { en: 'Sep 2018', ru: 'сент. 2018' },
    engine: 'WebGL', license: 'MIT',
    pad: { 14: 'ArrowLeft', 15: 'ArrowRight', 12: 'ArrowUp', 13: 'ArrowDown', 0: 'Enter' }, aim: true, touch: { move: true, aim: true, buttons: [] },
    en: {
      short: 'A twin-stick shooter in the dark: bring the systems of a dead station back up, one terminal at a time.',
      about: [
        'Underrun is Dominic Szablewski’s entry for js13kGames 2018: a whole WebGL shooter with music in 13 kilobytes.',
        'Controls: arrows or WASD to move, the mouse to aim, left click to fire. On a gamepad the left stick moves, the right stick aims and fires.',
      ],
    },
    ru: {
      short: 'Шутер в темноте: оживите системы мёртвой станции, терминал за терминалом.',
      about: [
        'Underrun — работа Доминика Шаблевски для js13kGames 2018: целый шутер на WebGL с музыкой в 13 килобайтах.',
        'Управление: стрелки или WASD — движение, мышь — прицел, левая кнопка — огонь. На геймпаде левый стик ведёт, правый целится и стреляет.',
      ],
    },
  },
  {
    key: 'mah', title: 'Mah', url: 'mah/index.html', ready: 'load', sizeMB: 7, lang: 'lang',
    hours: 8, lastDays: 3.1, favorite: false, genres: [4],
    developers: ['ffalt'], publishers: ['ffalt'], released: { en: '2016 (2.1.3)', ru: '2016 (2.1.3)' },
    engine: 'Angular, SVG', license: 'MIT (game) · CC BY 4.0, CC BY-SA 4.0 and public domain (tiles, backgrounds)',
    pad: { 14: 'ArrowLeft', 15: 'ArrowRight', 12: 'ArrowUp', 13: 'ArrowDown', 0: 'Enter', 3: 't', 2: 'u', 9: 'n' },
    en: {
      short: 'Mahjong solitaire: take the tiles away in pairs. Eighty-four layouts, a daily puzzle, hints and undo.',
      about: [
        'Mah is a calm mahjong solitaire that has been kept up since 2016. Two equal tiles that are free on one side go away; the board is won when none is left.',
        'Controls: mouse or touch; on the keyboard the arrows and Enter pick tiles, T gives a hint, U takes a move back, N starts a new board.',
      ],
    },
    ru: {
      short: 'Маджонг-пасьянс: убирайте фишки парами. Восемьдесят четыре раскладки, задача дня, подсказки и отмена хода.',
      about: [
        'Mah — спокойный маджонг-пасьянс, который развивается с 2016 года. Две одинаковые фишки, свободные с одной стороны, убираются; доска пройдена, когда не осталось ни одной.',
        'Управление: мышь или касание; с клавиатуры стрелки и Enter выбирают фишки, T — подсказка, U — отмена хода, N — новая доска.',
      ],
    },
  },
  {
    key: 'radiusraid', title: 'Radius Raid', url: 'radiusraid/index.html', ready: 'load', sizeMB: 1,
    hours: 2, lastDays: 7.2, next: 3000, favorite: false, genres: [1, 23],
    developers: ['Jack Rugile'], publishers: ['Jack Rugile'], released: { en: '2014', ru: '2014' },
    engine: 'HTML5 canvas', license: 'MIT',
    pad: { 14: 'ArrowLeft', 15: 'ArrowRight', 12: 'ArrowUp', 13: 'ArrowDown', 0: 'Enter', 9: 'p' }, aim: true, touch: { move: true, aim: true, buttons: [['ok', 'Enter']] },
    en: {
      short: 'A space arena: waves of rings come from every side, and you have a ship that turns on the spot.',
      about: [
        'Radius Raid was made for js13kGames 2014. Thirteen kinds of enemies, five power-ups and a best score to beat.',
        'Controls: arrows or WASD to move, the mouse to aim, left click to fire, F for autofire, P to pause. On a gamepad the right stick aims and fires.',
      ],
    },
    ru: {
      short: 'Космическая арена: волны колец летят со всех сторон, а у вас корабль, который разворачивается на месте.',
      about: [
        'Radius Raid сделана для js13kGames 2014. Тринадцать видов врагов, пять усилений и рекорд, который хочется побить.',
        'Управление: стрелки или WASD — движение, мышь — прицел, левая кнопка — огонь, F — автоогонь, P — пауза. На геймпаде правый стик целится и стреляет.',
      ],
    },
  },
  {
    key: 'onoff', title: 'ONOFF', url: 'onoff/index.html', ready: 'load', sizeMB: 1,
    hours: 3, lastDays: 8.4, favorite: false, genres: [1, 23, 4],
    developers: ['Brad Dunbar', 'Daniel Marino'], publishers: ['Brad Dunbar, Daniel Marino'], released: { en: 'Sep 2018', ru: 'сент. 2018' },
    engine: 'JavaScript, SVG', license: 'MIT',
    pad: { 14: 'ArrowLeft', 15: 'ArrowRight', 12: 'ArrowUp', 13: 'ArrowDown', 0: ['Enter', 'ArrowUp'], 1: ' ', 2: ' ', 9: 'Enter' }, touch: { move: true, buttons: [['jump', ['Enter', 'ArrowUp']], ['flip', ' ']] },
    en: {
      short: 'A strict little platformer: one button switches half of the level off and the other half on.',
      about: [
        'ONOFF was made for js13kGames 2018. Twenty-five rooms, one star in each, and a lot of ways to fall.',
        'Controls: Left and Right (or A and D) to run, Up or W to jump, Space to switch the world. On a gamepad: A jumps, B switches.',
      ],
    },
    ru: {
      short: 'Строгий маленький платформер: одна кнопка выключает половину уровня и включает другую.',
      about: [
        'ONOFF сделана для js13kGames 2018. Двадцать пять комнат, в каждой звезда и много способов упасть.',
        'Управление: влево и вправо (или A и D) — бег, вверх или W — прыжок, пробел — переключить мир. На геймпаде: A — прыжок, B — переключить.',
      ],
    },
  },
];

export const HOUR = H;
export const DAY = D;
