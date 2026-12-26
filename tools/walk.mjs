// Can a gamepad walk every list there and back? Opens routes of the mock UI in headless Edge with a fake pad, goes down every row,
// presses A on each and B again, and reports: a row that does nothing, a Back that does not return to the row it left, a focus that is
// gone, console errors, raw text keys and holes in texts ("undefined", "{n}"), Russian in the English UI. About a minute.
//   node tools/walk.mjs                               all routes, ru + en
//   node tools/walk.mjs --routes=settings,downloads --langs=ru --jobs=2 --verbose
//   node tools/walk.mjs --os=mac                      as on macOS; linux and deck too (system.mjs)
// Node 22+. The browser profile goes to TEMP. It does not start games: rows named in SKIP are only passed over.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';
import { MORE } from './routes.mjs';
import { system } from './system.mjs';
import os from 'node:os';

/** Browsers to run at once: a headless one takes about 1 GB, and other work needs room too. */
const spare = (most) => Math.max(1, Math.min(most, Math.floor(os.freemem() / 2 ** 30 / 2)));

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const list = (k, d) => String(arg(k, d)).split(',').filter(Boolean);
const VERBOSE = !!arg('verbose', false);

const PAGES = ['root', 'stores', 'system', 'region', 'pictures', 'mcp', 'addons', 'addons&aupd&acat', 'notifications', 'devices', 'start', 'screen', 'gamepad', 'library', 'backups', 'profiles', 'net', 'sync', 'sync&syncon', 'phone&phon', 'stream&novp', 'stream&sm&vpgames&syncon', 'stream&smsteam&vpown', 'streamgames&vpgames'];
const ROUTES = ['settings', 'settings/system&updcheck=newest', 'settings/system&updcheck=none', 'settings/root&child', 'settings/system&child', 'settings/screen&screens', 'friends&nofriends', 'settings/gamepad&nopad', 'settings/stream', 'settings/stream&novp', 'settings/mcplog&mcpon', 'profile/default&pinned', 'profile/p1&pinned', 'profile/p2&kidparent', 'profile/p2&kidparent&playlate', 'profile/p2&kidparent&freeday&clockahead&playcut', 'settings/phone&phon&kids', 'settings&child', 'settings/profiles&child', 'kidgames&kidparent', 'kidgames&kidparent&agesfail', 'library/all&child', 'search/zzzz&child', 'search/zzzz&offline&fail=shop_search', ...PAGES.map((p) => 'settings/' + p), 'home/0&manage', 'home/7&manage', 'page/steam:1091500&copies', 'home/0&artedit', 'home/0&saves', 'home/0&saves&syncon', 'page/gog:1207658924&saves&syncon', 'home/0&play=gog:1207658924&svask', 'home/0&play=gog:1207658924&svwait', 'home/0&manage&hasmods', 'library/all&lfgood=pad&sheet', 'home/0&gamescreen', 'home/0&gamescreen&gsset', 'home/0&gamescreen&gsaway', 'home/0&gamescreen&gsothers', 'home/0&gamescreen&gsfail', 'home/0&gamescreen&nodisplay', 'home/0&mods', 'home/0&mods=mo2', 'home/0&mods=warn', 'home/0&mods=gone', 'home/0&mods=long&keys=Enter', 'home/0&mods=modsnone', 'home/0&mods=modsfail', 'home/0&mods=modswait', 'settings/store-emulators&emus&emuwait', 'library/all&emus&sheet', 'folders/review&fsemu', 'storage&emus', 'page/emulators:ps2.lantern-road&emus&emuaway', 'downloads', 'downloads&dlnone', 'storage', 'storage&dskfail',
  'page/1&colls&keys=ContextMenu.ArrowDown.ArrowDown.ArrowDown.Enter', 'page/1&tropins', 'page/1&tmock&trolist', 'page/4&tmock&trolist', 'page/1&tmock&trolist&notrophy', 'trophies&trogone', 'settings/stores&acc=out', 'settings/stores&acc=busy', 'settings/stores&nolauncher=epic', 'settings/stores&emus', 'settings/store-steam&steam', 'settings/store-steam&nosteam&acc=out', 'settings/store-gog', 'settings/store-epic&acc=err', 'settings/store-ea&acc=busy', 'settings/store-epic&nolauncher=epic', 'settings/store-riot', 'settings/store-minecraft', 'settings/store-steam&steam&keys=End.ArrowUp.Enter', 'settings/store-emulators&emus', 'settings/store-emulators&emus&ranokey', 'page/1&help', 'page/1&help&helpnone', 'page/1&help&helpfail', 'page/1&help&helppart', 'page/1&help&phonehere', 'page/1&phnote',
  'library/all/31&gfn&lowram&keys=Enter.ArrowDown', 'settings/gamepad&keys=ArrowDown.Enter.Enter', 'stats', 'stats&month=2026-11', 'stats&year=2026', 'stats&year=2026&yp=8', 'stats&year=2026&yp=0&yrbefore', 'stats&fail=year_', 'stats&year=2026&hang=year_&wait=1', 'trophies&tmock', 'friends&fmock', 'friends&fmock&social&nowait&keys=ArrowDown.Enter.ArrowDown.Enter.ArrowDown.Enter', 'media&medianone', 'media&favs&phon', 'media&child', 'media&kbd&trimfull&keys=ArrowDown.Enter.ContextMenu.Enter.ArrowRight', 'media&kbd&nohdr&keys=ArrowDown.ArrowRight.Enter', 'page/1&artedit',  'arrange&colls&pins', 'padtest', 'edges', 'settings/screen&screens', 'settings/screen&edges=50', 'folders/review', 'library/all&sheet', 'library/hidden', 'library/all&few=0', 'store/wishlist', 'store/free', 'store/deals', 'page/7', 'page/7&room', 'page/7&info', 'page/7&detfail&info', 'page/1&away&info', 'page/1&news=2&ago=90', 'page/1&news', 'store/wishlist&wishsoon',
  // commands that fail (mock.js: &fail=<start of the name>): there must be a text and a way on
  'home/0&offline', 'page/4&offline', 'page/4&info&offline&fail=get_game_details', 'whatplay', 'whatplay&offline', 'whatplay&offline&wpnone', 'library/all&lfgood=offline&offline', 'friends&fmock&offline',
  'stats&keys=ArrowDown', 'stats&month=2026-03&keys=ArrowDown.Enter', 'stats&lastplay=95', 'stats&histp&lastplay=425', 'stats&histp', 'stats&histp&child', 'stats&fail=get_stats.play_history', 'trophies&fail=trophies_', 'media&fail=media_', 'friends&fail=friends_', 'store/deals&fail=shop_', 'storepage/steam:1145350&fail=shop_page', 'settings/backups&fail=backup_', 'storage&fail=cache_', 'whatplay&fail=suggest_', 'page/0&away',
  'settings/stores&fail=get_accounts', 'settings/store-epic&fail=get_accounts', 'settings/net&fail=friends_get_config.get_extras', 'settings/net&fmock', 'settings/system&child', 'settings/region&child', 'settings/store-steam&fail=get_extras', 'settings/profiles&fail=profiles_', 'settings/addons&fail=addons_list', 'settings/notifications&fail=notes_list', 'home/0&manage&fail=get_launch',
  'settings/sync&syncon&fail=sync_status', 'settings/signins&sgon&fail=signin_share_status', 'downloads&fail=downloads_view', 'settings/stores&fail=third_', 'settings/pictures&fail=addons_themes.list_wall.get_components', 'settings/backups&fail=saves_.backup_list', 'store/catalog&fail=shop_front',
  // commands that never answer (&wait: seconds until js/patience.js gives up)
  'settings/stores&hang=get_accounts&wait=1', 'stats&hang=get_stats&wait=1', 'media&hang=media_&wait=1', 'page/7&hang=get_game_details&wait=1&info'];
/** Rows that start a game or leave the page for good; the pictures of "What to play?" start one too (`starts`). */
const SKIP = /^(Переключиться|Switch to it|История$|History$|Вернуться в игру|Back to game|Проверить обновления|Check for updates|Обновить до|Update to|Играть|Play|Заблокировать|Lock|Выйти|Quit|Exit|Перезагруз|Restart|Русский|English|Как в |Same as|System|Deutsch|Français|Español|Português|Wie in|Comme|Igual|Sperren|Verrouiller|Bloquear|Spielen|Jouer|Jugar|Jogar|Spiel beenden|Quitter|Salir|Sair|Neu starten|Redémarrer|Reiniciar|Graj|Zablokuj|Zakończ|Uruchom ponownie|Polski|Jak w |Oyna|Kilitle|Çık|Oyundan çık|Yeniden başlat|Türkçe|Windows ile aynı|Грати|Заблокувати|Вийти|Перезапустити|Перезавантажити|Українська|Як у |Hex Launcher'dan çık|Zamknij Hex)/;
/** Rows with nothing to see here: they act outside of Hex, change only a glyph (the heart of a picture, play and pause), or answer with what is already on the screen. */
const OUTSIDE = /^(Показать окно|Show the window|Show window|Спящий режим|Sleep|Выключить|Shut down|Импортировать|Import|Найти тег|Find a tag|Ветка, язык и DLC|Branch, language and DLC|Версия Proton|Proton version|Начало|Start|Конец|End|В избранное|Add to fav|Убрать из избр|Remove from fav|Перемотка|Seek|Пауза|Pause|Показать в папке|Show in folder|Написать в|Message on|Профиль в|Profile on|Скопировать|Copy|Повторить|Try again|Retry|Обновить|Refresh|Обзор|Overview|По месяцам|By month|Открыть|Open|Указать|Choose|Проверить виб|Test vib|Карты|Maps|Как получить|How to get|Через Hex|Via Hex|Рекомендует|Не рекомендует|Recommended|Not recommended|Сохранения|Save files|Początek|Koniec|Başlangıç|Bitiş|Початок|Кінець|Poleca|Nie poleca|Tavsiye e|Рекомендує|Не рекомендує|Otwórz|Відкрити|.*(Could not load|Не удалось загрузить)|.* (Открыть|Open)$|.*(вход\sне\sнужен|no sign-in needed)|.* (Открыть|Open) .*Launcher$)/;
/** Rows that go to another part of Hex on purpose: Back leads from there to Home. */
const MOVES = /^(Назад$|Back$|Открыть библиотеку|Open the library|Запустить игру|Start the game|Сохранить как|Save as|Готово|Done|Начать|Get started|Zaczynamy|Gotowe|Başla$|Bitti|Почати)/;
/** The same three in Chinese, Japanese and Korean, where the verb often stands at the end. */
const CJK = { skip: /^(开始游戏|立即锁定|退出|重新启动|与 .*相同|プレイ|今すぐロック|.*を終了$|再起動|.*と同じ|플레이|지금 잠그기|.*종료$|다시 시작|.*동일|简体中文|日本語|한국어)/,
  outside: /^(开头|结尾|加入收藏|取消收藏|快进|复制|重试|刷新|概览|按月|打开|在.*(打开|发消息)|.*上的个人资料|选择|测试振动|地图|如何|通过 Hex|推荐|不推荐|存档|无法加载|開始|終了|お気に入り|再生位置|.*(コピー|開く|を送る|のプロフィール|を選択)( |$)|もう一度試す|更新|概要|月別|振動を|マップ|トロフィーの獲得|Hex Launcher経由|おすすめ|セーブデータ|.*読み込めません|시작|끝|즐겨찾기|탐색|.*(복사|열기|보내기|프로필|선택)( |$)|다시 시도|새로 고침|개요|월별|진동|지도|트로피 획득|Hex Launcher 사용|추천|비추천|저장 파일|.*불러올 수 없)/,
  moves: /^(启动游戏|保存为|完成|开始使用|ゲームを起動|コレクションとして保存|完了|はじめる|게임 시작|모음집으로 저장|완료|시작하기)/ };
/** Errors a route asks for. */
const EXPECTED = /mock: failed|no answer in time|network error|could not be read|Clipboard|launcher is not installed|damaged|mock failure/;
const MAX_ROWS = 45;

// ---- runs in the page
/* eslint-disable no-undef -- browser globals */
function inPage() {
  const bs = Array.from({ length: 17 }, () => ({ pressed: false, value: 0 }));
  navigator.getGamepads = () => [{ id: 'walk (STANDARD GAMEPAD)', index: 0, connected: true, mapping: 'standard', axes: [0, 0, 0, 0], buttons: bs, timestamp: 0 }];
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const seen = (e) => e.isConnected && !e.closest('[inert],[hidden],.no-games .row') && e.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  const words = (e) => (e.getAttribute('aria-label') || e.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 60);
  const MOCK_NAMES = /Аня|Рыцарь|Маша|Артём|Дима|Кооператив|Найт-Сити|На вечер|Русский|Українська|Космические/;   // names the mock's people and collections have
  const LAYERS = ['stage', 'couch', 'osk', 'ask', 'fsheet', 'menu'];
  const el = (id) => { const e = document.getElementById(id) || document.querySelector('.' + id + '.shown'); return e && !e.hidden && seen(e) ? e : null; };
  function look() {
    const app = document.getElementById('app').dataset, open = LAYERS.filter(el);
    const top = open.length ? el(open[0]) : app.overlay ? document.getElementById(app.overlay) : document.querySelector('.screen.active');
    const marks = top ? [...top.querySelectorAll('.is-focus, .focus, .on, .menu-item.on')].filter((e) => e instanceof HTMLElement && seen(e) && !e.matches('.sw, input')) : [];
    const ae = document.activeElement, dom = ae && ae !== document.body && ae.tagName !== 'BODY' && seen(ae) ? ae : null;
    const f = dom && dom !== top && !dom.contains(top) && !dom.matches('[role=dialog], .screen') ? dom : marks[0] || null;   // a layer that holds the focus itself has nothing to press
    const all = f && top ? [...top.querySelectorAll('button, input, textarea')] : [];
    const title = ['settings', 'manage'].includes(app.overlay) ? '#' + document.getElementById(app.overlay).querySelector('.st-title')?.textContent : '';   // their pages are places too
    return { starts: !!f && f.matches('.wp-art, .nx-art'), place: app.screen + (app.overlay ? '>' + app.overlay + title : '') + (document.querySelector('.yr.shown') ? '>year' : '') + (document.querySelector('.pview:not([hidden])') ? '>pictures' : ''), layers: open.join('+'), focus: f ? words(f) : null, nr: f ? all.indexOf(f) : -1, twin: marks.length > 1 ? marks.map(words) : null, state: f ? f.getAttribute('aria-checked') ?? f.getAttribute('aria-pressed') : null, fact: !!f && f.matches('[data-kind=item], .pfact, .phx'),
      text: (top ? top.innerText + [...top.querySelectorAll('.on, .active, .sel, [aria-checked=true], [style]')].length : '') + (document.getElementById('hints')?.innerText || ''), toast: el('toast')?.classList.contains('show') ? el('toast').innerText : '', controls: top ? [...top.querySelectorAll('button:not(.st-back)')].filter(seen).length : 0 };
  }
  async function settle() { let a = look(), same = 0; for (let i = 0; i < 24 && same < 3; i++) { await wait(60); const b = look(); same = JSON.stringify(a) === JSON.stringify(b) ? same + 1 : 0; a = b; if (i > 20 && a.focus === null && a.controls > 1 && !a.waited) { await wait(900); a = look(); a.waited = 1; } } return a; }
  const BTN = { A: 0, B: 1, X: 2, S: 9, L3: 10, R3: 11, U: 12, D: 13 };
  window.__walk = {
    look,
    settle,
    async press(b) { bs[BTN[b]].pressed = true; await wait(45); bs[BTN[b]].pressed = false; await wait(35); return settle(); },
    /** Holes in what is on the screen now. */
    holes(lang) {
      const bad = [];
      const it = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n = it.nextNode(); n; n = it.nextNode()) {
        const s = n.textContent.trim(), p = n.parentElement;
        if (!s || !p || p.closest('script, style, .sr-only') || !seen(p)) continue;
        if (/^[a-z]{1,8}(\.[a-zA-Z0-9]+){1,3}$/.test(s) && !/\.(io|gg|ru|exe|net|com|json|md|js|shortcuts)$/.test(s) || /\bundefined\b|\bNaN\b|\[object |\{[a-z]{1,4}\}/.test(s)) bad.push('hole in the text: ' + s.slice(0, 60));
        else if (lang !== 'ru' && (lang === 'uk' ? /[ыэёъ]/i : /[а-яё]{3}/i).test(s) && !MOCK_NAMES.test(s) && p.closest('.st-l, .st-d, .st-v, .st-head, .st-title, .menu-item, .menu-title, #hints, #toast, .cbtn, .play')) bad.push('Russian in English: ' + s.slice(0, 60));
      }
      // a menu shows its rows: it scrolls only when it is longer than most of the window
      const menu = document.querySelector('#menu .menu-list'), room = innerHeight * .5;
      if (menu && menu.clientHeight < Math.min(room, menu.scrollHeight - 2)) bad.push(`a menu is cut to ${menu.clientHeight} of ${menu.scrollHeight} px`);
      return bad;
    },
  };
}
/* eslint-enable no-undef */

async function walk(b, open, route, lang, put) {
  let s;
  // a press may open a screen for the first time: its module is waited for, else the next look sees half of it
  const press = async (k) => {
    let n = b.loads(), r = await b.js(`__walk.press('${k}')`);
    while (n !== b.loads()) { n = b.loads(); await b.idle(); r = await b.js('__walk.settle()'); }
    return r;
  };
  const holes = async () => { for (const h of await b.js(`__walk.holes('${lang}')`)) put(h); };
  await open();
  await b.js('document.documentElement.classList.add("kbd"); 0');
  s = await b.js('__walk.look()');
  const done = new Set(), inSheet = s.layers;
  await holes();
  if (/>padtest/.test(s.place)) {   // there every button of the pad only lights, except "yes" and "back"
    for (const k of ['R3', 'L3', 'X', 'D']) { const r = await press(k); if (r.place !== s.place || r.layers !== s.layers) put(`${k} leaves the test page`); }
    await press('A');
    if ((await press('B')).place === s.place) put('Back does nothing');
    return 1;
  }
  // (a row of the kind "item" is text to read: it takes the focus so that a gamepad can scroll to it)
  // the system menu opens over everything and leaves everything as it was, only the menu of a thing goes; undo with nothing to undo does nothing
  const asks = /night|smsleep/.test(route);   // a question that comes by itself, whenever it likes
  const sys = asks || /couch/.test(inSheet) ? s : await press('R3');   // it may be what the route opens
  if (asks) { /* nothing to compare with */ } else if (!/couch/.test(sys.layers)) put('R3 does not open the system menu');
  else if (/couch/.test(inSheet)) { /* walked below */ } else if (/menu/.test(inSheet)) { await press('B'); await open(); await b.js('document.documentElement.classList.add("kbd"); 0'); s = await b.js('__walk.look()'); } else { const r = await press('B'); if (r.place !== s.place || r.layers !== s.layers || s.focus && r.focus !== s.focus && r.nr !== s.nr) put(`the system menu leaves ${r.place} ${r.layers} "${r.focus}" instead of "${s.focus}"`); s = r; }
  // (a card of a friend is what L3 marks; a running update takes every button, and so does a picture in full)
  const alone = !asks && await b.js(`!document.querySelector('.joincard, .mv:not([hidden])') && !document.querySelector('.upd:not([hidden]), .upd-full:not([hidden])')`);
  const undo = alone ? await press('L3') : s;
  if (undo.place !== s.place || undo.layers !== s.layers || undo.focus !== s.focus) put('L3 changes something with nothing to undo');
  // Start opens the menu over every screen, and Back leads to the row it was pressed on; in the settings and on the steps of NO_MENU it has its own meaning
  if (alone && !s.layers && s.focus && !/>(settings|wizard|edges|padtest|kidgames|year|pictures)/.test(s.place)) {
    let d = await press('D');
    if (!d.focus && !/>patchnotes/.test(d.place)) { await b.sleep(1500); d = await b.js('__walk.look()'); }   // the second screen of a game, or a list that is read
    const menu = await press('S');
    if (!/>settings/.test(menu.place)) put('Start does not open the menu');
    else {
      let r = await press('B');
      if (r.place === d.place && r.focus !== d.focus) { await b.sleep(900); r = await b.js('__walk.look()'); }   // a list that is read again
      if (r.place !== d.place || r.layers !== d.layers || r.focus !== d.focus) put(`Start, then Back: "${r.focus}" on ${r.place} ${r.layers} instead of "${d.focus}" on ${d.place}`);
      let n = 0;
      for (let x = r; n < 7 && x.place.includes('>'); n++) x = await press('B');
      if (n > 6) put('Start, then Back: there is no end to Back');
    }
    await open(); await b.js('document.documentElement.classList.add("kbd"); 0'); s = await b.js('__walk.look()');
  }
  // (a picture seen in full is what is marked there)
  // a page with nothing to press: Back is known by what it shows, for a settings page and the settings root are the same place
  if (!s.focus) { if (s.controls && !/>patchnotes/.test(s.place) && !await b.js(`!!document.querySelector('.mv:not([hidden])')`)) put('nothing has the focus'); const x = await press('B'); if (x.place === s.place && x.layers === s.layers && x.text === s.text) put('Back does nothing'); return 1; }
  for (let i = 0; i < MAX_ROWS; i++) {
    const key = s.nr + '|' + s.focus;
    if (done.has(key)) break;
    done.add(key);
    const at = `"${s.focus.slice(0, 44)}"`;
    if (!SKIP.test(s.focus) && !CJK.skip.test(s.focus) && !s.starts) {
      // the message of the row before may say the same: it goes first, or this row would look dead
      s.toast = await b.js('document.getElementById("toast")?.classList.remove("show", "act"); ""');
      let a = await press('A');
      const still = () => a.place === s.place && a.layers === s.layers && a.text === s.text && a.state === s.state && a.toast === s.toast;
      if (still()) { await b.sleep(500); a = await b.js('__walk.look()'); }   // a switch that asks the backend first
      await holes();
      if (VERBOSE) console.log(`   ${route} ${at} -> ${a.place} ${a.layers} "${(a.focus || '').slice(0, 40)}" ${a.toast}`);
      if (inSheet && !a.layers) break;   // the sheet was closed on purpose
      if (a.layers === 'stage') {   // the tile started its game: the launch screen has no focus, and it goes by itself
        a = await b.js("new Promise((ok) => { const t = setInterval(() => { const x = __walk.look(); if (x.layers !== 'stage') { clearInterval(t); setTimeout(() => ok(__walk.look()), 300); } }, 200); })");
        if (a.focus !== s.focus) put(`${at}: after the launch screen the focus is on "${a.focus}"`);
      } else if (a.place !== s.place || a.layers !== inSheet) {
        if (!a.focus && a.controls > 1 && !/osk|stage/.test(a.layers) && !/>media$/.test(a.place)) put(`${at} opens ${a.place} ${a.layers} without a focus`);
        let r = a, n = 0;
        const max = /osk|ask/.test(a.layers) ? 2 : 1;   // the on-screen keyboard first, then its question
        const home = () => r.place === s.place && r.layers === inSheet;
        const screen = (x) => x.place.split('>')[0];
        while (n < 5 && !home()) { r = await press('B'); n++; if (screen(r) !== screen(s) && screen(a) === screen(s)) break; }
        if (home() && /osk/.test(a.layers) && r.focus !== s.focus) r = await press(/>search/.test(s.place) ? 'U' : 'B');   // a list of its own with the keyboard over it: two steps; the search goes on to its first result, the field is above it
        if (!home()) { if (!MOVES.test(s.focus) && !CJK.moves.test(s.focus)) put(`${at}: Back never returns (now ${r.place} ${r.layers})`); await open(); for (let k = 0; k < i; k++) await press('D'); } else {
          if (n > max) put(`${at}: ${n} times Back`);
          if (!r.focus) put(`${at}: the focus is lost after Back`);
          else if (r.focus !== s.focus && r.nr !== s.nr) { put(`${at}: after Back the focus is on "${r.focus.slice(0, 40)}"`); }
        }
      } else if (a.text === s.text && a.state === s.state && a.toast === s.toast) { if (!OUTSIDE.test(s.focus) && !CJK.outside.test(s.focus) && s.state !== 'true' && !s.fact) put(`${at} does nothing`); } else {
        if (!a.focus && !/>media$/.test(a.place) && !(await b.js('new Promise((r) => setTimeout(() => r(__walk.look().focus), 1500))'))) put(`${at}: pressing it loses the focus`);
        if (a.state != null && a.state !== s.state && (await press('A')).layers !== inSheet) await press('B');   // put a switch back (it may ask for a PIN)
      }
    }
    s = await press('D');
    if (!s.focus) s = await b.js('new Promise((r) => setTimeout(() => r(__walk.look()), 1500))');   // the second screen of a game is still loading
    if (!s.focus) { put(`Down after ${at}: the focus is gone`); break; }
  }
  return done.size;
}

/** Runs in the page: what may close a question and what may not. It stays when the window loses the focus (a new screen mode takes it), the menu of a thing goes. */
const BLUR = `(async () => {
  const m = await import('/js/parts/menu.js'), blur = () => dispatchEvent(new Event('blur')), bad = [];
  let said = 0;
  m.openMenu(null, [{ label: 'yes', run: () => { said++; } }], { title: 'question', onclose: () => { said++; } }); blur();
  if (!m.isMenuOpen() || said) bad.push('losing the focus answers a question');
  m.closeMenu(); m.openMenu(null, [{ label: 'x', run() {} }]); blur();
  if (m.isMenuOpen()) bad.push('losing the focus leaves the menu of a thing open');
  // the sleep timer runs out over a game: it neither takes the place of another question nor answers itself when it asks twice
  const { showNight } = await import('/js/parts/goodnight.js'), wait = () => new Promise((r) => setTimeout(r, 50)), title = () => document.querySelector('.menu-title')?.textContent;
  said = 0; m.openMenu(null, [{ label: 'yes', run() {} }], { title: 'question', onclose: () => { said++; } });
  showNight({ action: 'sleep', ask: true }); await wait();
  if (said || title() !== 'question') bad.push('the sleep timer takes the place of another question');
  m.closeMenu(); window.__couch = [];
  showNight({ action: 'sleep', ask: true }); showNight({ action: 'sleep', ask: true }); await wait();
  if (!m.isMenuOpen() || window.__couch.length) bad.push('the sleep timer asks twice and answers itself');
  showNight(null); await wait();
  if (m.isMenuOpen() || window.__couch.length) bad.push('the question of the sleep timer outlives the game');
  // the game ends while the system menu shows its rows
  const s = await import('/js/state.js'), c = await import('/js/parts/couch.js'), id = s.state.games.find((g) => g.installed).id, name = () => document.querySelector('.cm-title, .cm-clock')?.className;
  s.set({ running: { [id]: 'running' } }); await wait(); c.openCouch(); await wait(); c.couchCommand('menu');
  if (name() !== 'cm-title') bad.push('the system menu does not open the rows of the running game');
  s.set({ running: {} }); await wait();
  if (name() !== 'cm-clock') bad.push('the system menu keeps the rows of a game that has ended');
  // the update asks by itself: not over the system menu, and the press that was on its way is not its "yes"
  const u = await import('/js/parts/update.js'), { api } = await import('/js/ipc.js'), long = (ms) => new Promise((r) => setTimeout(r, ms));
  api.updateAnswer('again'); await long(850);
  if (u.isUpdateOpen()) bad.push('the update asks over the system menu');
  c.closeCouch(); for (let i = 0; i < 100 && !u.isUpdateOpen(); i++) await long(20);
  u.updateCommand('accept'); await wait();
  if (u.updateHints().length !== 2) bad.push('a press on its way starts the update');
  u.updateCommand('back'); await wait();
  return bad;
})()`;

async function main() {
  const routes = list('routes', [...new Set([...ROUTES, ...MORE])].join(',')), langs = list('langs', 'ru,en'), jobs = +arg('jobs', spare(6)), at = +arg('port', 0), sys = system(arg('os')), t0 = Date.now();
  const srv = await serve(arg('ui', path.join(ROOT, 'crates/hex-app/ui')), { port: at, base: '/' }), port = srv.address().port;
  // Russian and English share the logic, so each route is walked in one of them unless --langs asks for less
  const both = langs.length > 1, todo = routes.filter((r) => !r.includes('fakepad')).map((route, i) => ({ route, lang: both ? langs[i % 2] : langs[0] }));
  const report = new Map();
  let nr = 0, rows = 0;
  const worker = async (n) => {
    const b = await launch({ port: at && at + 1 + n, browser: 'edge', width: 1920, height: 1080, args: sys.args });
    try {
      await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });
      await b.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${inPage})()` });
      if (!n) { await b.boot(`http://127.0.0.1:${port}/#home/0`, 300); const gaps = await b.js(`import('/js/i18n.js').then((m) => m.i18nGaps())`); const miss = [...gaps.missingInEn, ...gaps.missingInRu]; if (miss.length) report.set('i18n: missing in one language: ' + miss.join(', '), 1); for (const m of await b.js(BLUR)) report.set(m, 1); }
      for (let job = todo.shift(); job; job = todo.shift()) {
        const { route, lang } = job, put = (m) => report.set(`${route} [${lang}]: ${m}`, 1);
        b.logs.length = 0;
        const open = () => b.boot(`http://127.0.0.1:${port}/?n=${++nr}#${route}${sys.flags}&static&lang=${lang}`, /night|smsleep|keys=.*\.|manage|gamescreen|saves|mods|help|trolist|artedit|copies|keys|sheet|fmock|info|wait=|svask|svwait/.test(route) ? 1900 + 250 * route.split('keys=')[1]?.split('.').length || 1900 : 900);
        try { const n1 = await walk(b, open, route, lang, put); rows += n1; } catch (e) { put('walk stopped: ' + String(e.message || e).slice(0, 200)); }
        for (const l of b.logs) if (/^\[(exception|error)\]/.test(l) && !EXPECTED.test(l)) put('console ' + l.slice(0, 200));
      }
    } finally { b.close(); }
  };
  await Promise.all(Array.from({ length: Math.min(jobs, todo.length) }, (_, i) => worker(i)));
  for (const m of report.keys()) console.log(m);
  console.log(`\n${rows} rows on ${routes.length} screens in ${Math.round((Date.now() - t0) / 1000)} s, ${report.size} findings`);
  srv.close();
  setTimeout(() => process.exit(report.size ? 1 : 0), 1700);   // the profiles are removed after the browsers are gone
}
main();
