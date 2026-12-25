// Public site: starts the live demo (the launcher's own interface in app/), picks the download for this computer
// from the latest GitHub release, and translates the page to Russian for Russian browsers.
(function () {
  'use strict';
  var REPO = 'HexArchy/hex-launcher';
  var LATEST = 'https://github.com/' + REPO + '/releases/latest';
  var doc = document.documentElement;
  doc.classList.add('js');
  var $ = function (id) { return document.getElementById(id); };

  // ---------------------------------------------------------------- language (the demo follows the browser the same way)
  var langs = navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || 'en'];
  var RU = /^ru\b/i.test(langs[0] || '');   // same rule as the demo's launcher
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
    'dock.note': 'Живое демо: настоящее приложение в браузере. Десять игр с открытым кодом запускаются прямо здесь, остальные показывают, как выглядит библиотека.',
    'dock.more': 'О программе',
    'about.title': 'Все ваши игры на одном спокойном экране.',
    'about.lede': 'Большой фон выбранной игры, один ряд обложек, время в игре и одна кнопка «Играть». Hex Launcher находит игры лаунчеров на вашем компьютере и собирает их в одну библиотеку, которой удобно управлять мышью, клавиатурой или геймпадом.',
    'v.library.t': 'Все лаунчеры — одна библиотека', 'v.library.p': 'Hex находит игры лаунчеров, которые у вас уже есть, и показывает их вместе. Игра, купленная в двух магазинах, — одна плитка.',
    'v.library.a': 'Библиотека: обложки тринадцати игр в два ряда',
    'v.sofa.t': 'Сделан для дивана', 'v.sofa.p': 'Геймпадом можно всё, мышью и клавиатурой тоже. Нажмите «Играть», и Hex уступит место игре, пока вы не вернётесь.',
    'v.sofa.a': 'Главный экран: гоночная игра во весь экран, её обложка, часы и кнопка «Играть»',
    'v.next.t': 'Понятно, во что играть дальше', 'v.next.p': 'Поставьте в очередь до десяти игр. А если выбрать трудно, скажите, сколько есть времени, и Hex предложит три.',
    'v.next.a': 'На очереди: три обложки в ряд, выбрана вторая',
    'v.year.t': 'Ваш год в играх', 'v.year.p': 'Часы, самый долгий вечер, новая находка: страница за страницей, каждый декабрь. Можно сохранить картинкой. Всё остаётся на вашем компьютере.',
    'v.year.a': 'Год в играх: «В 2026 году вы играли 59 часов» на фоне игры',
    'v.child.t': 'Детям — свой экран', 'v.child.p': 'Вы выбираете игры и минуты в день. Без магазина и друзей, а на выходе — ваш PIN.',
    'v.child.a': 'Главный экран ребёнка: несколько обложек, яркая головоломка и кнопка «Играть»',
    'v.idle.t': 'Красиво, даже когда никто не играет', 'v.idle.p': 'Оставьте Hex на несколько минут, и экран заполнят ваши игры и скриншоты. Любая кнопка вернёт всё на место.',
    'v.idle.a': 'Картинка из игры на весь экран и маленькие часы в углу',
    'more.title': 'А ещё в Hex',
    'm1.t': 'Копии сохранений', 'm1.p': 'Hex находит сохранения игры, хранит копии и возвращает старую.',
    'm2.t': 'Загрузки и место на диске', 'm2.p': 'Установки, обновления и переносы из магазинов одним списком, и чем заняты диски.',
    'm3.t': 'Пойдёт ли здесь?', 'm3.p': 'До покупки и установки: требования игры рядом с тем, что есть в компьютере.',
    'm4.t': 'Цены и скидки', 'm4.p': 'Список желаемого, цены и скидки нескольких магазинов в одной вкладке.',
    'm5.t': 'Гайды и карты', 'm5.p': 'Гайды игроков, вики и карты — прямо из меню игры.',
    'm6.t': 'Что изменилось', 'm6.p': 'Заметки к последним обновлениям игры, которые видно с дивана.',
    'm7.t': 'Скриншоты и клипы', 'm7.p': 'Все ваши игры в одной галерее.',
    'm8.t': 'Трофеи, друзья, статистика', 'm8.p': 'Что вы получили, кто в сети и сколько вы играли по дням и играм.',
    'm9.t': 'Удобно читать', 'm9.p': 'Крупный текст, высокий контраст, меньше движения, подписи для экранных дикторов.',
    'm10.t': 'Дополнения и ИИ-ассистенты', 'm10.p': 'Темы и магазины от других авторов, а в Windows ещё и MCP-сервер. Всё только с вашего разрешения.',
    'early.title': 'Новое, ещё не обкатанное', 'early.p': 'Наши проверки это проходит, но настоящих устройств видело пока немного. Расскажите, как работает у вас.',
    'e1.t': 'Телефон как пульт', 'e1.p': 'Страница в домашней сети, без приложения.',
    'e2.t': 'Игра с другого ПК', 'e2.p': 'Через Moonlight и Sunshine.',
    'e3.t': 'Моды', 'e3.p': 'Видно, что стоит, и игру можно запустить с ними или без.',
    'e4.t': 'Эмуляторы', 'e4.p': 'Их игры рядом со всеми остальными.',
    'e5.t': 'Экран и звук для каждой игры', 'e5.p': 'HDR, разрешение и вывод звука: включаются перед игрой и возвращаются после.',
    'e6.t': 'Библиотека на каждом компьютере', 'e6.p': 'Через папку, которую вы уже синхронизируете: OneDrive, iCloud Drive, Nextcloud, Syncthing.',
    'facts': 'Полезно знать',
    'f1.t': 'Прежде всего Windows', 'f1.p': 'Hex делают и каждый день используют на Windows. Приложения для macOS и Linux собраны из того же кода и умеют то, что позволяет система.',
    'f2.t': 'Приватно', 'f2.p': 'Без рекламы, без телеметрии, без нашего аккаунта. Входы в магазины остаются на вашем компьютере.',
    'f3.t': 'Свободно и открыто', 'f3.p': 'GPL-3.0, написан на Rust и Tauri 2. Можно прочитать, собрать и изменить.',
    'get.title': 'Скачать Hex Launcher', 'get.lede': 'Бесплатно, для любой системы, на двенадцати языках.',
    'get.win': 'Windows 10 и 11, 64-бит', 'get.installer': 'Установщик (.exe)', 'get.mac': 'macOS 11 и новее',
    'get.macArm': 'Apple silicon (.dmg)', 'get.macIntel': 'Intel (.dmg)', 'get.linux': 'x86-64; AppImage обновляется сам',
    'get.all': 'Все файлы и контрольные суммы', 'get.changes': 'Что нового', 'get.readme': 'Описание',
    'foot.license': 'Лицензия: GPL-3.0', 'foot.tm': 'Товарные знаки', 'foot.credits': 'Игры демо и лицензии',
    'foot.note': 'Сайт не ставит cookie и не собирает статистику. Чтобы предложить нужный файл, он спрашивает у GitHub последний выпуск, а демо показывает картинки известных игр с серверов Steam (цены, часы и размеры в нём для примера); демо и его игры хранят время в играх и сохранения только в вашем браузере. «Hex Launcher» и его логотип — товарные знаки проекта. Hex Launcher — независимый проект: он не связан ни с одним из названных или показанных здесь магазинов, лаунчеров и издателей и не одобрен ими; их названия и картинки принадлежат их владельцам.',
  };
  var EN = {};
  function tr(key, en) { return RU && T[key] ? T[key] : (EN[key] || en); }
  if (RU) {
    doc.lang = 'ru';
    document.title = T['doc.title'];
    var md = document.querySelector('meta[name=description]'); if (md) md.setAttribute('content', T['doc.desc']);
    document.querySelectorAll('[data-i18n]').forEach(function (el) { var k = el.getAttribute('data-i18n'); EN[k] = el.textContent; if (T[k]) el.textContent = T[k]; });
    document.querySelectorAll('[data-i18n-label]').forEach(function (el) { var k = el.getAttribute('data-i18n-label'); if (T[k]) el.setAttribute('aria-label', T[k]); });
    document.querySelectorAll('[data-i18n-alt]').forEach(function (el) { var k = el.getAttribute('data-i18n-alt'); if (T[k]) el.alt = T[k]; });
    document.querySelectorAll('img[data-view]').forEach(function (el) { el.srcset = el.srcset.replace(/-en-/g, '-ru-'); el.src = el.src.replace('-en-', '-ru-'); });
    document.querySelectorAll('[data-i18n-title]').forEach(function (el) { var k = el.getAttribute('data-i18n-title'); if (T[k]) el.setAttribute('title', T[k]); });
  }

  // ---------------------------------------------------------------- the demo
  var big = window.matchMedia('(min-width: 900px) and (min-height: 520px) and (any-pointer: fine)');
  var app = $('app'), veil = $('veil'), intro = $('intro');
  var started = false;
  function startDemo() {
    if (started) return;
    started = true;
    $('demo').classList.add('started');
    intro.hidden = true;
    var v = $('introVideo'); if (v) { try { v.pause(); } catch (e) { /* none */ } }
    app.addEventListener('load', function () {
      var w = app.contentWindow, tries = 0;
      (function wait() {
        var ok;
        try { ok = !!w.__hexIsReady; } catch (e) { ok = true; }
        if (!ok && tries++ < 150) { setTimeout(wait, 60); return; }
        // first frame is up: lift the veil and hand over the keyboard and gamepad
        requestAnimationFrame(function () {
          veil.classList.add('gone');
          // only if nothing has focus yet, so a keyboard user on the skip link or the dock keeps it
          if (window.scrollY < 40 && (!document.activeElement || document.activeElement === document.body)) { try { app.focus(); w.focus(); } catch (e) { /* none */ } }
        });
      }());
    }, { once: true });
    app.removeAttribute('tabindex');
    app.src = 'app/index.html';
  }
  if (big.matches || /[?&]demo\b/.test(location.search)) startDemo();
  else {
    intro.hidden = false;
    app.tabIndex = -1;   // an empty frame is no stop for the Tab key
    veil.classList.add('gone');
    // a short film behind the text: it loads when the visitor asks for it, until then there is one picture
    var film = $('introVideo');
    if (film) {
      film.poster = 'assets/hero-poster.webp';   // set here: in the page it would load for everybody who gets the demo instead
      var pb = $('introPause');
      var sync = function () { pb.textContent = film.paused ? tr('intro.play', 'Play the film') : tr('intro.pause', 'Pause the film'); };
      pb.hidden = false; sync();
      pb.addEventListener('click', function () { if (film.paused) { if (film.ended) film.currentTime = 0; film.play().catch(function () { /* refused */ }); } else film.pause(); });
      film.addEventListener('play', sync); film.addEventListener('pause', sync); film.addEventListener('ended', sync);
    }
  }
  $('openDemo').addEventListener('click', function () { veil.classList.remove('gone'); startDemo(); });

  // "Get Hex Launcher" in the demo (site/demo/demo/say.js) leads to the downloads of this page
  window.addEventListener('message', function (e) {
    if (e.origin !== location.origin || e.source !== app.contentWindow || !e.data || e.data.hex !== 'download') return;
    var get = $('download');
    get.scrollIntoView();
    var a = get.querySelector('.plat.mine a') || get.querySelector('a'); if (a) a.focus({ preventScroll: true });
  });

  // ---------------------------------------------------------------- downloads
  function detectOs() {
    var ua = navigator.userAgent || '', p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
    if (/iPhone|iPad|iPod|Android/i.test(ua) || (/Mac/.test(p) && navigator.maxTouchPoints > 1)) return 'mobile';
    if (/Win/i.test(p) || /Windows/i.test(ua)) return 'windows';
    if (/Mac/i.test(p) || /Mac OS X/.test(ua)) return 'mac';
    if (/Linux|X11|CrOS/i.test(p + ua)) return 'linux';
    return 'other';
  }
  // Chromium reports the CPU; Safari and Firefox are guessed from the GPU name. Unsure means Apple silicon.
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
    return null;   // Safari says only "Apple GPU" on any Mac: show both .dmg buttons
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
    var mine = document.querySelector('.plat[data-os="' + os + '"]');
    if (mine && !mine.classList.contains('mine')) { mine.classList.add('mine'); mine.parentNode.prepend(mine); }   // this computer's system first
    // rebuilt when the release answers; keep the focused item
    var had = [].slice.call(menu.querySelectorAll('a')).indexOf(document.activeElement);
    menu.textContent = '';
    (os === 'mac' ? ['mac-arm', 'mac-intel', 'win', 'appimage', 'deb', 'rpm'] : os === 'linux' ? ['appimage', 'deb', 'rpm', 'win', 'mac-arm', 'mac-intel'] : ['win', 'mac-arm', 'mac-intel', 'appimage', 'deb', 'rpm']).forEach(function (k) {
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
  }).catch(function () { paint(); });   // offline or rate-limited: buttons open the release page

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
  menu.addEventListener('focusout', function (e) { if (!menu.hidden && e.relatedTarget && e.relatedTarget !== more && !menu.contains(e.relatedTarget)) openMenu(false); });   // Tab went on
  window.addEventListener('blur', function () { if (!menu.hidden) openMenu(false); });

  // ---------------------------------------------------------------- sections come in as they reach the screen
  var rise = document.querySelectorAll('.about .wrap > *, .view-text, .view-pic, .lines > li, .facts > li, .get .wrap > :not(.platforms), .plat');
  if ('IntersectionObserver' in window && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) { if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); } });
    }, { rootMargin: '0px 0px -8% 0px' });
    rise.forEach(function (el, i) { el.classList.add('rise'); el.style.transitionDelay = (i % 4) * 70 + 'ms'; io.observe(el); });
  }
}());
