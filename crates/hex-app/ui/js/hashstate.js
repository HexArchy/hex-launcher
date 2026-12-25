// Design-time only (mock backend): #page/<index>&manage[=<key of a row, as the search opens it>] (the "Управление игрой" screen; also on #library/...), &saves (its "Сохранения" screen, flags in mocksaves.js), #trophies, #page/<index>&tmock (trophies line and details), #home/<index>, #page/<index>, #stats, #arrange, #friends[/off]&fmock (friends panel from the mock), #wizard[/friends], #folders[/review] (flags in mockfolders.js), #settings/extras, #library/<segment>, #store/<wishlist[/ask]|free|deals|catalog[/grid|/sheet]>, #storepage/<steam:appid>, #search/<text>, #settings[/<page>], #storage.
// #wizard&opening[=<ms>]: the opening before the first screen, playing or held at that moment. &upd[=<phase>]: the program's own update (mockupdate.js)
// #settings/signins&sgon, #wizard/bring&otherhex: the sign-in transfer (flags in mocksignin.js)
// #settings/profiles&kidparent, #home/0&child, #home/0&locked, #library/all&hidlock, #kidgames&kidparent: PINs and child profiles (flags in mockfamily.js)
// #settings/phone&phon: Hex on the phone (flags in mockphone.js)
// #stats&year=2026[-11][&yp=<page>]: "Your year in games" (flags in mockyear.js).
// #storepage/<key>, #page/<id of a game that is not installed>&info: "will it run here" with &lowram, lowdisk, lowgpu, newgpu, oddgpu, crossover, proton, deck, steammachine, steamos, nosecureboot, notpm, nohw, anticheat (with proton or deck; anticheatall) (mockshop.js)
// #settings/start&os=macos&autoblocked: macOS does not let Hex start by itself
// #page/<index>&manage&ptn: a Windows game on Linux with its Proton version (ptnhost: Game Mode, ptnnone: no saves found, ptnfail: they cannot be copied, ptngone: the chosen version is gone; mockgoodfor.js)
// #stats&histp opens the history page of the statistics (mockplay.js).
// Flags after &: system[=output|sleep|restart|shutdown] (the system menu over any screen; gamerun: with a game running), rows[=<row id>] (Home: the list of rows), pad / kbd (input device), near, keys=Escape.ArrowDown (replayed key presses), scale=125 (interface size), text=large / largest (text size), hc=on (higher contrast), static, lang=en, srcstore (Epic/GOG game facts from their own store instead of Steam).
import { state, set, setLibrary, homeGames, homeRowConfig, libraryGames, SPECIAL_LIB, subscribe } from './state.js';
import { cat, openGrid, loadFront } from './catalog.js';
import { unitPx } from './scale.js';
import { tileRowU } from './views/vgrid.js';
import { openFilters } from './parts/filtersheet.js';
import { openLibraryFilters } from './libfilter.js';
import { loadGenres, loadGoodFor } from './libdata.js';
import { openStats } from './views/stats.js';
import { openMedia } from './media.js';
import { openWhatPlay } from './views/whatplay.js';
import { openArrange } from './views/arrange.js';
import { openStorage } from './views/storage.js';
import { openPadTest } from './views/padtest.js';
import { openEdges } from './views/edges.js';

export function applyHash() {
  const h0 = location.hash;
  if (h0.includes('&pad') || h0.includes('&kbd')) { set({ input: h0.includes('&pad') ? 'pad' : 'kbd' }); document.documentElement.classList.add('kbd'); }
  const flag = (k) => { const m = new RegExp('[&#]' + k + '(?:=([^&]*))?(?=&|$)').exec(decodeURIComponent(location.hash)); return m ? m[1] || '' : null; };   // bare flags (&sheet) give ''
  if (flag('rows') != null) {   // &rows[=favorites]: a row id, col:<name> for a collection. Every row is on for this session, nothing is saved
    set({ settings: { ...state.settings, homeRows: homeRowConfig().map((r) => ({ ...r, on: true })) }, homeJump: 'rows:' + flag('rows') });
  }
  if (flag('fakepad') != null) {   // &fakepad[=ps|xbox|switch]: a pad with a few buttons pressed and its sticks pushed
    const id = { xbox: 'Xbox 360 Controller (XInput STANDARD GAMEPAD)', switch: 'Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)' }[flag('fakepad')] || 'Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)';
    const buttons = Array.from({ length: 17 }, (_, i) => ({ pressed: i === 3 || i === 7, value: i === 3 ? 1 : i === 7 ? 0.6 : 0 }));
    const pad = { id, index: 0, connected: true, mapping: 'standard', axes: [-0.5, -0.6, 0.08, 0.02], buttons };
    navigator.getGamepads = () => [pad];
  }
  if (flag('gamerun') != null) { const g = homeGames()[1]; if (g) set({ running: { [g.id]: 'running' } }); }
  if (flag('system') != null) setTimeout(() => import('./parts/couch.js').then((m) => m.openCouch(flag('system'))), 900);   // over any screen
  if (flag('bug') != null) setTimeout(() => import('./actions.js').then((m) => m.reportBug(flag('bug'))), 900);   // &bug=<text>: what a bug report with this text would send
  if (/&(?:sm(two|steam)?|gfn(gone)?)(?=&|$)/.test(location.hash)) import('./stream.js').then((m) => m.loadStream());   // &sm: the other PC is known at once, for a game's menu
  if (flag('smrun') != null) setTimeout(() => Promise.all([import('./stream.js'), import('./parts/streamplay.js')]).then(async ([s, p]) => {   // &smrun: play the game in focus from the first PC that offers it (mockstream.js)
    await s.loadStream(); const g = homeGames().find((x) => x.id === state.focusId) || homeGames()[0], o = s.offersOf(g)[0];
    if (o) p.playFrom(g, o.pc, o.how);
  }), 900);
  if (flag('play') != null) setTimeout(() => import('./actions.js').then((m) => m.play(flag('play'))), 900);   // &play=<game id> (mock: &licence, &prelaunch=<kind>)
  if (flag('idle') != null) setTimeout(() => import('./parts/idle.js').then((m) => m.start(true)), 900);   // &idle: the idle screen now (mock: &idleshots, &lowbattery)
  const [view, a, b] = decodeURIComponent(location.hash.slice(1)).split('&')[0].split('/');
  if (!view) return;
  if (view === 'home' || view === 'page') {
    const list = homeGames();
    const n = b !== undefined ? b : a;   // #home/<n> or #home/<tab>/<n>, the tab is ignored
    const i = n === 'lib' ? -1 : +n || 0;
    const g = i < 0 ? null : state.games.find((x) => x.id === n) || list[Math.min(i, list.length - 1)];   // #page/<game id>: also a game that is not installed
    set(g ? { focusId: g.id, lastGameId: g.id } : { focusId: SPECIAL_LIB, lastGameId: list[0] ? list[0].id : null });
    if (!list.length && i > 0) {   // the library is still loading: apply the index once the games arrive
      const off = subscribe((keys) => {
        if (!keys.has('libVer')) return;
        const l = homeGames();
        if (!l.length) return;
        off();
        const x = l[Math.min(i, l.length - 1)];
        set({ focusId: x.id, lastGameId: x.id });
      });
    }
    if (view === 'page' && g) set({ pageId: g.id, pageFrom: 'home', screen: 'page', pageInfo: flag('info') != null });   // &info: its second screen
    if (flag('manage') != null && g) setTimeout(() => import('./views/manage.js').then((m) => m.openManage(g.id, /^[a-z]+$/.test(flag('manage')) ? flag('manage') : null)), 1100);   // &manage, add &keys=... to walk it
    if (flag('news') != null && g) setTimeout(() => import('./views/patchnotes.js').then((m) => m.openFor(g.id, +flag('news') || 0)), 250);   // &news[=<n>]: the update notes, the n-th post (mocknews.js)
    if (flag('artedit') != null && g) setTimeout(() => { set({ manageId: g.id }); import('./views/artedit.js').then((m) => m.openArtEdit(g.id)); }, 1100);   // &artedit
    if (flag('saves') != null && g) setTimeout(() => import('./views/saves.js').then((m) => m.openSaves(g.id)), 1100);   // &saves
    if (flag('mods') != null && g) setTimeout(() => import('./views/mods.js').then((m) => m.openMods(g.id)), 1100);   // &mods[=<what>] (mockmods.js)
    if (flag('gamescreen') != null && g) setTimeout(() => import('./views/gamescreen.js').then((m) => m.openGameScreen(g.id)), 1100);   // &gamescreen (flags in mockscreen.js)
    if (flag('help') != null && g) setTimeout(() => import('./views/gamehelp.js').then((m) => m.openGameHelp(g.id)), 1100);   // &help (mockgamehelp.js)
    if (flag('trolist') != null && g) setTimeout(() => import('./views/gametro.js').then((m) => m.openGameTrophies(g.id)), 1100);   // &trolist: the game's trophies
    if (flag('copies') != null && g) setTimeout(() => { set({ manageId: g.id }); import('./views/copies.js').then((m) => m.openCopies(flag('copies') === 'join')); }, 1100);   // &copies[=join], in #page/<index>
  } else if (view === 'store') {
    set({ storeTab: ['wishlist', 'free', 'deals', 'catalog'].includes(a) ? a : 'wishlist', screen: 'store' });
    if (a === 'catalog') { if (b === 'grid' || b === 'sheet') openGrid(flag('catmany') != null ? { tags: [122, 9], maxPrice: 200000, minRating: 70, ru: 'voice', deck: 'playable', controller: true } : { tags: [19] }); else loadFront(); }
    if (a === 'catalog' && b === 'sheet') setTimeout(() => openFilters(JSON.parse(JSON.stringify(cat.query)), cat.meta, () => {}), 900);
    if (a === 'wishlist' && b === 'ask') setTimeout(() => import('./shop.js').then((m) => m.importProfileLink()), 900);
  } else if (view === 'storepage') {
    set({ storePageKey: a || 'steam:1245620', storePageTitle: null, storeFrom: 'store', screen: 'storepage' });
  } else if (view === 'library') {
    if (a) set({ segment: a });
    const list = libraryGames();
    const g = list[+b || 0];
    set({ screen: 'library', libFocusId: g && b ? g.id : null });   // no index: the library picks the first tile itself
    const lf = { goodFor: flag('lfgood') || null, system: flag('lfp') || null, genre: flag('lfg') != null ? +flag('lfg') : null, status: flag('lfs'), collection: flag('lfc'), text: flag('lft') || '' };
    if (flag('lfsmart') != null) loadGenres().then(() => { const s = state.smart[+flag('lfsmart') || 0]; if (s) set({ libFilter: { ...state.libFilter, smart: s.id }, libFocusId: null }); });   // &lfsmart=<n>: the n-th smart collection
    if (lf.goodFor || lf.system || lf.genre != null || lf.status || lf.collection || lf.text) loadGenres().then(() => set({ libFilter: { ...state.libFilter, ...lf }, libFocusId: null })).then(() => loadGoodFor());   // &lfgood=pad|sofa|online|offline|lang
    if (flag('pick') != null) setTimeout(() => set({ sel: new Set(libraryGames().slice(0, +flag('pick') || 0).map((x) => x.id)) }), 600);   // &pick=3: choosing games, the first three marked
    if (flag('sheet') != null) loadGenres().then(() => setTimeout(openLibraryFilters, 700));   // &sheet
    if (flag('manage') != null && g) setTimeout(() => import('./views/manage.js').then((m) => m.openManage(g.id, /^[a-z]+$/.test(flag('manage')) ? flag('manage') : null)), 1100);   // &manage
    if (flag('artedit') != null && g) setTimeout(() => { set({ manageId: g.id }); import('./views/artedit.js').then((m) => m.openArtEdit(g.id)); }, 1100);   // &artedit (flags in mockedit.js)
    if (flag('artpick') != null && g) setTimeout(() => import('./views/artpick.js').then((m) => m.openArtPick(g.id)), 1100);   // &artpick
    if (flag('addgame') != null) setTimeout(() => import('./custom.js').then((m) => m.addGameFlow()), 900);   // &addgame (mock: &apmulti for the pick screen)
    if (flag('scrollrow') != null) setTimeout(() => { const s = document.querySelector('.lib-scroll'); s.scrollTop = +flag('scrollrow') * tileRowU() * unitPx(); }, 900);
  } else if (view === 'search') set({ overlay: 'search' });
  else if (view === 'settings') set({ overlay: 'settings', settingsPage: a || null });   // #settings/<page>, or add &keys=ArrowDown.Enter
  else if (view === 'arrange') openArrange();   // #arrange (mock flags: pins, colls)
  else if (view === 'edges') openEdges();   // #edges, &edges=50 anywhere: the largest free border
  else if (view === 'padtest') openPadTest();   // #padtest
  else if (view === 'stats') openStats(a === 'settings' ? 'settings' : null);   // #stats[/settings], &month=2026-11, &keys=ArrowRight for the months page
  else if (view === 'whatplay') { if (a) import('./ipc.js').then((m) => m.api.suggestGames({ minutes: +a || null, mode: b || 'any' }, 'english')).then(openWhatPlay); else openWhatPlay(); }   // #whatplay[/<minutes>[/continue|new]]
  else if (view === 'trophies') set({ overlay: 'trophies' });   // #trophies (flags: notroacct, troempty, tscan, notrophy)
  else if (view === 'downloads') set({ overlay: 'downloads' });   // #downloads (flags: dlnone, dlquiet, dlclosed)
  else if (view === 'media') openMedia({ game: a ? homeGames()[+a].id : null, pick: flag('pick') != null });   // #media[/<index of a game>[&pick]] (flags: media10k, medianone, mediafail, mediascan)
  else if (view === 'kidgames') import('./views/kidgames.js').then((m) => m.openKidGames({ profile: 'p2', name: 'Маша', rules: state.family.children.p2.rules }));   // #kidgames&kidparent
  else if (view === 'profile') setTimeout(() => { set({ overlay: 'settings', settingsPage: 'profiles' }); setTimeout(() => { const b = document.querySelector(`#settings .st-row[data-key="pf-${a || 'default'}"]`); b && b.click(); }, 500); }, 300);   // #profile/p2&kidparent: the page of one profile
  else if (view === 'storage') openStorage();   // #storage (mock flags: dskempty, dskfail, dskpaused; &room on game pages)
  else if (view === 'wizard') set({ overlay: 'wizard', wizardStart: a || null, wizardMore: flag('more') != null });   // #wizard/<step>, &more: the steps offered later (add &done, or it is a first start), &offer on #settings
  else if (view === 'folders') setTimeout(() => import('./views/folderscan.js').then((m) => m.openFolderScan(a ? 'D:\\Games' : null)), 300);   // #folders, #folders/review
  else if (view === 'friends') { friendsDesign(a); }   // #friends&fmock, #friends/off
  return view === 'search' ? a || '' : null;
}

/** #...&keys=ArrowRight.ArrowRight.Enter replays real keydown events. */
export function replayKeys() {
  const m = /keys=([^/&]+)/.exec(decodeURIComponent(location.hash));
  if (!m) return;
  const seq = m[1].split('.');
  let t = /&(manage|gamescreen|saves|mods|help|trolist|artedit|copies|sm\w*(?=&|$))/.test(location.hash) ? 1500 : 400;   // the manage screen opens at 1.1 s
  for (const k of seq) {
    setTimeout(() => window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true })), t);
    setTimeout(() => window.dispatchEvent(new KeyboardEvent('keyup', { key: k, bubbles: true, cancelable: true })), t + 60);
    t += 220;
  }
}

/** #...&near shows the window buttons, which normally fade in near the top edge. */
export const forceNear = () => { if (location.hash.includes('&near')) document.documentElement.classList.add('near-top'); };

/** #friends&fmock: loads some library games from the mock, then opens the friends panel. #friends/off also opens the collapsed group. */
async function friendsDesign(a) {
  if (location.hash.includes('fmock')) {
    const m = await import('../mock.js');
    setLibrary(await m.mockInvoke('get_library'));
  }
  set({ overlay: 'friends' });
  if (a === 'off') setTimeout(() => { const b = document.querySelector('.fr-toggle'); b && b.click(); }, 1400);
}
