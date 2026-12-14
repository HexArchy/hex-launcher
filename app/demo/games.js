// The games of the public demo: open-source browser games that really run, self-hosted under /games/ (fetched and pinned by
// tools/build-site.ps1; licenses on the site's credits page). Everything a game page and a tile need, in both languages.

const H = 3600, D = 86400;

/** `pad`: how a gamepad drives the game. 'native' = the game reads the gamepad itself; otherwise a map of standard-layout
 *  buttons/axes to keys the game understands (sent into the game as key presses). `url` is relative to /games/. */
export const GAMES = [
  {
    key: 'freedoom', title: 'Freedoom', url: 'freedoom/index.html', ready: 'message', sizeMB: 14,
    hours: 12, lastDays: 0.2, favorite: true, genres: [1],
    developers: ['Freedoom contributors'], publishers: ['Freedoom project'], released: { en: 'Jan 29, 2024 (0.13.0)', ru: '29 янв. 2024 (0.13.0)' },
    engine: 'Dwasm (PrBoom+ for WebAssembly)', license: 'BSD-3-Clause (game data) · GPL-2.0 (engine)',
    pad: 'native',
    en: {
      short: 'A complete, free first-person shooter: thirty-six levels of fast run-and-gun action, with all-new free art, music and sound.',
      about: [
        'Freedoom is a free and open-source game made by a community of artists and mappers. Every level, monster, weapon and sound is original work, released under a BSD license.',
        'Here it runs on Dwasm, a WebAssembly build of the PrBoom+ engine, right inside the page: nothing to install.',
        'Controls: arrows or WASD to move, Ctrl or left click to fire, Space to open doors, 1-7 to switch weapons, Esc for the game menu. Click the game to aim with the mouse. A gamepad works too.',
      ],
    },
    ru: {
      short: 'Полноценный бесплатный шутер от первого лица: тридцать шесть уровней быстрого экшена, вся графика, музыка и звуки свои и свободные.',
      about: [
        'Freedoom — свободная игра с открытым кодом, которую делает сообщество художников и авторов карт. Все уровни, монстры, оружие и звуки — оригинальная работа под лицензией BSD.',
        'Здесь она работает на Dwasm — сборке движка PrBoom+ для WebAssembly — прямо на странице, без установки.',
        'Управление: стрелки или WASD — движение, Ctrl или левая кнопка мыши — огонь, пробел — открыть дверь, 1-7 — оружие, Esc — меню игры. Щёлкните по игре, чтобы целиться мышью. Геймпад тоже работает.',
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
    hours: 7, lastDays: 6, favorite: false, genres: [25, 23],
    developers: ['Doublespeak Games'], publishers: ['Doublespeak Games'], released: { en: '2013', ru: '2013' },
    engine: 'HTML, JavaScript', license: 'MPL-2.0',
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
];

export const HOUR = H;
export const DAY = D;
