// Hex Launcher public site: starts the live demo (the launcher's own interface in app/), picks the right download for this
// computer from the latest GitHub release, translates the page into Russian for Russian-speaking browsers.
(function () {
  'use strict';
  var REPO = 'HexArchy/hex-launcher';
  var LATEST = 'https://github.com/' + REPO + '/releases/latest';
  var doc = document.documentElement;
  doc.classList.add('js');
  var $ = function (id) { return document.getElementById(id); };

  // ---------------------------------------------------------------- language (the demo follows the browser the same way)
  var langs = navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || 'en'];
  var RU = /^ru\b/i.test(langs[0] || '');   // as the demo's launcher (its system language is Russian only for ru)
  var T = {
    'skip': 'Пропустить демо',
    'doc.title': 'Hex Launcher: все ваши игры на одном спокойном экране',
    'doc.desc': 'Бесплатный лаунчер с открытым кодом в стиле консоли для игр из всех ваших лаунчеров: Steam, Epic, EA, Riot, GOG, Battle.net, Ubisoft и других в одной библиотеке. Мышь, клавиатура или геймпад. Windows, macOS и Linux. Живое демо прямо в браузере.',
    'intro.pause': 'Остановить видео', 'intro.play': 'Запустить видео',
    'h1': 'Hex Launcher: живое демо', 'app.title': 'Живое демо Hex Launcher', 'gh': 'Исходный код на GitHub', 'stores': 'Какие лаунчеры он читает', 'features': 'Возможности', 'links': 'Ссылки',
    'intro.title': 'Все ваши игры на одном спокойном экране',
    'intro.text': 'Hex Launcher — приложение для Windows, macOS и Linux. Для живого демо нужен экран побольше и клавиатура, мышь или геймпад.',
    'intro.demo': 'Всё равно открыть демо',
    'dl.get': 'Скачать', 'dl.other': 'Другие системы',
    'dock.note': 'Живое демо: настоящее приложение прямо в браузере. Выберите игру и нажмите «Играть».',
    'dock.more': 'О программе',
    'about.title': 'Все ваши игры на одном спокойном экране.',
    'about.lede': 'Большой фон выбранной игры, один ряд обложек, время в игре и одна кнопка «Играть». Hex Launcher находит игры всех лаунчеров на компьютере и собирает их в одну библиотеку, которой удобно управлять мышью, клавиатурой или геймпадом.',
    'f1.t': 'Как на консоли', 'f1.p': 'Для дивана: в первую очередь геймпад, вибрация, полноэкранный режим «большого экрана» и экран запуска, который уступает место игре, когда она готова.',
    'f2.t': 'Windows, macOS, Linux', 'f2.p': 'Установщик для Windows 10 и 11, приложение для Mac на Apple silicon и Intel (с бутылками CrossOver), AppImage, deb и rpm для Linux. Обновляется само.',
    'f3.t': 'Приватно', 'f3.p': 'Без рекламы, без телеметрии, без нашего аккаунта. Другие лаунчеры только читаются и никогда не меняются, а входы в магазины остаются на вашем компьютере.',
    'f4.t': 'Свободный и открытый', 'f4.p': 'Свободная программа с открытым кодом (GPL-3.0) на Rust и Tauri 2. Трофеи, друзья, статистика, вкладка магазина со скидками, дополнения и MCP-сервер для ИИ-ассистентов.',
    'get.title': 'Скачать Hex Launcher', 'get.lede': 'Бесплатно, для любой системы.',
    'get.win': 'Windows 10 и 11, 64-бит', 'get.installer': 'Установщик (.exe)', 'get.mac': 'macOS 11 и новее',
    'get.macArm': 'Apple silicon (.dmg)', 'get.macIntel': 'Intel (.dmg)', 'get.linux': 'x86-64; AppImage обновляется сам',
    'get.all': 'Все файлы и контрольные суммы', 'get.changes': 'Что нового', 'get.readme': 'Описание',
    'foot.license': 'Лицензия: GPL-3.0', 'foot.tm': 'Товарные знаки', 'foot.credits': 'Игры демо и лицензии',
    'foot.note': 'Сайт не ставит cookie и не собирает статистику. Чтобы предложить нужный файл, он спрашивает у GitHub последний выпуск, а магазин в демо показывает картинки игр с серверов Steam (цены в нём для примера); демо и его игры хранят время в играх и сохранения только в вашем браузере. «Hex Launcher» и его логотип — товарные знаки проекта. Hex Launcher не связан с Valve, Epic Games, Electronic Arts, Riot Games, GOG, Blizzard и Ubisoft; их названия — товарные знаки их владельцев.',
  };
  var EN = {};
  function tr(key, en) { return RU && T[key] ? T[key] : (EN[key] || en); }
  if (RU) {
    doc.lang = 'ru';
    document.title = T['doc.title'];
    var md = document.querySelector('meta[name=description]'); if (md) md.setAttribute('content', T['doc.desc']);
    document.querySelectorAll('[data-i18n]').forEach(function (el) { var k = el.getAttribute('data-i18n'); EN[k] = el.textContent; if (T[k]) el.textContent = T[k]; });
    document.querySelectorAll('[data-i18n-label]').forEach(function (el) { var k = el.getAttribute('data-i18n-label'); if (T[k]) el.setAttribute('aria-label', T[k]); });
    document.querySelectorAll('[data-i18n-title]').forEach(function (el) { var k = el.getAttribute('data-i18n-title'); if (T[k]) el.setAttribute('title', T[k]); });
  }

  // ---------------------------------------------------------------- the demo
  var big = window.matchMedia('(min-width: 900px) and (min-height: 520px) and (any-pointer: fine)');
  var app = $('app'), veil = $('veil'), intro = $('intro');
  var started = false;
  function startDemo() {
    if (started) return;
    started = true;
    intro.hidden = true;
    var v = $('introVideo'); if (v) { try { v.pause(); } catch (e) { /* none */ } }
    app.addEventListener('load', function () {
      var w = app.contentWindow, tries = 0;
      (function wait() {
        var ok;
        try { ok = !!w.__hexIsReady; } catch (e) { ok = true; }
        if (!ok && tries++ < 150) { setTimeout(wait, 60); return; }
        // the launcher's first frame is up: the black lifts, the keyboard and the gamepad go to it
        requestAnimationFrame(function () {
          veil.classList.add('gone');
          // only when nothing has the focus yet (a keyboard user who tabbed to the skip link or the dock keeps it)
          if (window.scrollY < 40 && (!document.activeElement || document.activeElement === document.body)) { try { app.focus(); w.focus(); } catch (e) { /* none */ } }
        });
      }());
    }, { once: true });
    app.src = 'app/index.html';
  }
  if (big.matches || /[?&]demo\b/.test(location.search)) startDemo();
  else {
    intro.hidden = false;
    veil.classList.add('gone');
    // a short film of the demo behind the text (only the still picture when motion is turned down)
    var film = $('introVideo');
    if (film && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      film.preload = 'auto';
      var p = film.play(); if (p && p.catch) p.catch(function () { /* autoplay refused: the poster stays */ });
      // it plays once; it can be stopped (and started again)
      var pb = $('introPause');
      var sync = function () { pb.textContent = film.paused ? tr('intro.play', 'Play the film') : tr('intro.pause', 'Pause the film'); };
      pb.hidden = false; sync();
      pb.addEventListener('click', function () { if (film.paused) { if (film.ended) film.currentTime = 0; film.play().catch(function () { /* refused */ }); } else film.pause(); });
      film.addEventListener('play', sync); film.addEventListener('pause', sync); film.addEventListener('ended', sync);
    }
  }
  $('openDemo').addEventListener('click', function () { veil.classList.remove('gone'); startDemo(); });

  // ---------------------------------------------------------------- downloads
  function detectOs() {
    var ua = navigator.userAgent || '', p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
    if (/iPhone|iPad|iPod|Android/i.test(ua) || (/Mac/.test(p) && navigator.maxTouchPoints > 1)) return 'mobile';
    if (/Win/i.test(p) || /Windows/i.test(ua)) return 'windows';
    if (/Mac/i.test(p) || /Mac OS X/.test(ua)) return 'mac';
    if (/Linux|X11|CrOS/i.test(p + ua)) return 'linux';
    return 'other';
  }
  // Apple silicon or Intel: the browser says so (Chromium), else the graphics chip does (Safari, Firefox); unsure = Apple silicon
  function macArch() {
    return new Promise(function (done) {
      var uad = navigator.userAgentData;
      if (uad && uad.getHighEntropyValues) {
        uad.getHighEntropyValues(['architecture']).then(function (v) { done(v.architecture === 'x86' ? 'intel' : 'arm'); }, function () { done(gpuArch()); });
      } else done(gpuArch());
    });
  }
  function gpuArch() {
    try {
      var gl = document.createElement('canvas').getContext('webgl');
      var ext = gl && gl.getExtension('WEBGL_debug_renderer_info');
      var r = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : (gl ? gl.getParameter(gl.RENDERER) : '');
      if (/Intel|AMD|Radeon|NVIDIA/i.test(r)) return 'intel';
      if (/Apple M\d/i.test(r)) return 'arm';
    } catch (e) { /* no WebGL */ }
    return null;   // Safari says only "Apple GPU" on any Mac: both .dmg buttons, none picked
  }
  var PICK = {
    win: function (n) { return /Setup.*\.exe$/i.test(n); },
    'mac-arm': function (n) { return /darwin-aarch64(-unsigned)?\.dmg$/i.test(n); },
    'mac-intel': function (n) { return /darwin-x86_64\.dmg$/i.test(n); },
    appimage: function (n) { return /\.AppImage$/i.test(n); },
    deb: function (n) { return /\.deb$/i.test(n); },
    rpm: function (n) { return /\.rpm$/i.test(n); },
  };
  var NAMES = {
    win: ['Windows', '.exe'], 'mac-arm': ['macOS · Apple silicon', '.dmg'], 'mac-intel': ['macOS · Intel', '.dmg'],
    appimage: ['Linux · AppImage', ''], deb: ['Linux · Debian, Ubuntu', '.deb'], rpm: ['Linux · Fedora, openSUSE', '.rpm'],
  };
  var urls = {};
  Object.keys(PICK).forEach(function (k) { urls[k] = LATEST; });
  var mb = function (b) { return b ? (b / 1048576).toFixed(b > 104857600 ? 0 : 1) + ' MB' : ''; };
  var sizes = {};

  function release() {
    var KEY = 'hexsite.release.v1';
    try { var c = JSON.parse(sessionStorage.getItem(KEY) || 'null'); if (c && Date.now() - c.at < 3600e3) return Promise.resolve(c.r); } catch (e) { /* private mode */ }
    return fetch('https://api.github.com/repos/' + REPO + '/releases/latest', { headers: { Accept: 'application/vnd.github+json' } })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
      .then(function (j) {
        var r = { tag: j.tag_name, date: j.published_at, assets: (j.assets || []).map(function (a) { return { name: a.name, url: a.browser_download_url, size: a.size }; }) };
        try { sessionStorage.setItem(KEY, JSON.stringify({ at: Date.now(), r: r })); } catch (e) { /* private mode */ }
        return r;
      });
  }

  var os = detectOs(), primary = null;
  var main = $('dlMain'), label = $('dlLabel'), more = $('dlMore'), menu = $('dlMenu');
  var forOs = { windows: 'Windows', mac: 'macOS', linux: 'Linux' };
  function paint() {
    if (primary) {
      main.href = urls[primary];
      label.textContent = (RU ? 'Скачать для ' : 'Download for ') + forOs[os];
      main.title = NAMES[primary][0] + (sizes[primary] ? ' · ' + sizes[primary] : '');
    } else {
      main.href = '#download';
      label.textContent = tr('dl.get', 'Download');
    }
    document.querySelectorAll('[data-asset]').forEach(function (a) { a.href = urls[a.getAttribute('data-asset')] || LATEST; });
    var mine = os === 'mac' ? 'mac' : os;
    document.querySelectorAll('.plat').forEach(function (el) { el.classList.toggle('mine', el.getAttribute('data-os') === mine); });
    // rebuilt when the release answers: a menu item in focus keeps it
    var had = [].slice.call(menu.querySelectorAll('a')).indexOf(document.activeElement);
    menu.textContent = '';
    ['win', 'mac-arm', 'mac-intel', 'appimage', 'deb', 'rpm'].forEach(function (k) {
      var a = document.createElement('a');
      a.href = urls[k]; a.setAttribute('role', 'menuitem');
      var s = document.createElement('span'); s.textContent = NAMES[k][0];
      var m = document.createElement('small'); m.textContent = [NAMES[k][1], sizes[k]].filter(Boolean).join(' · ');
      a.append(s, m);
      menu.append(a);
    });
    var sep = document.createElement('hr'); sep.setAttribute('role', 'separator'); menu.append(sep);
    var all = document.createElement('a'); all.href = LATEST; all.setAttribute('role', 'menuitem');
    var s2 = document.createElement('span'); s2.textContent = tr('get.all', 'All files and checksums'); all.append(s2);
    menu.append(all);
    if (had >= 0) { var back = menu.querySelectorAll('a')[had]; if (back) back.focus(); }
  }
  (os === 'mac' ? macArch() : Promise.resolve(null)).then(function (arch) {
    primary = os === 'windows' ? 'win' : os === 'mac' ? (arch ? 'mac-' + arch : null) : os === 'linux' ? 'appimage' : null;
    if (os === 'mac') { var pa = document.querySelector('[data-asset="mac-arm"]'), pi = document.querySelector('[data-asset="mac-intel"]'); if (arch === 'intel' && pa && pi) { pa.className = 'btn btn-ghost'; pi.className = 'btn btn-primary'; pi.parentNode.insertBefore(pi, pa); } else if (!arch && pa && pi) pa.className = pi.className = 'btn btn-ghost'; }
    paint();
    return release();
  }).then(function (r) {
    Object.keys(PICK).forEach(function (k) {
      var a = r.assets.filter(function (x) { return PICK[k](x.name); })[0];
      if (a) { urls[k] = a.url; sizes[k] = mb(a.size); }
    });
    var v = $('ver');
    if (v && r.tag) {
      var d = r.date ? new Date(r.date) : null;
      v.textContent = (RU ? 'Версия ' : 'Version ') + r.tag.replace(/^v/, '') + (d ? ' · ' + d.toLocaleDateString(RU ? 'ru-RU' : 'en-US', { year: 'numeric', month: 'long', day: 'numeric' }) : '');
    }
    paint();
  }).catch(function () { paint(); });   // offline or rate-limited: every button opens the latest release page

  function openMenu(on) {
    menu.hidden = !on;
    more.setAttribute('aria-expanded', String(on));
    if (on) { var f = menu.querySelector('a'); if (f) f.focus({ preventScroll: true }); }
  }
  more.addEventListener('click', function (e) { e.stopPropagation(); openMenu(menu.hidden); });
  document.addEventListener('click', function (e) { if (!menu.hidden && !menu.contains(e.target)) openMenu(false); });
  menu.addEventListener('keydown', function (e) {
    var items = [].slice.call(menu.querySelectorAll('a')), i = items.indexOf(document.activeElement);
    if (e.key === 'Escape') { openMenu(false); more.focus(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); items[(i + 1) % items.length].focus(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); }
  });
  window.addEventListener('blur', function () { if (!menu.hidden) openMenu(false); });

  // ---------------------------------------------------------------- sections come in as they reach the screen
  var rise = document.querySelectorAll('.about .wrap > *, .card, .get .wrap > :not(.platforms), .plat');
  if ('IntersectionObserver' in window && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } });
    }, { rootMargin: '0px 0px -8% 0px' });
    rise.forEach(function (el, i) { el.classList.add('rise'); el.style.transitionDelay = (i % 4) * 70 + 'ms'; io.observe(el); });
  }
}());
