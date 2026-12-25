// "Управление игрой": launch options, the screen while playing, the Steam account, verify files, uninstall.
// Reached from the last row of the game menu (game page and library tile).
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, feature, isReady, backFromMenu } from '../state.js';
import { t, midSentence } from '../i18n.js';
import { sourceApp, NOT_A_STORE } from '../util.js';
import { createRows, leftRows } from '../parts/rows.js';
import { openMenu, isMenuOpen } from '../parts/menu.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { screenLine } from '../gamescreen.js';
import { createProtonRow } from '../parts/protonrow.js';
import { openGameScreen } from './gamescreen.js';
import { steamList, steamActive, canSwitchSteam, steamAccountItems } from '../steam.js';
import { verifyGame, uninstallGame, uninstallWay, canManage, canUninstall, isHexItch, hasLauncherApp, openLauncher, openFolder, patchSettings } from '../actions.js';
import { canMove, moveMenu, moveOf, shortState, openDownloads } from '../downloads.js';
import { openArtEdit } from './artedit.js';
import { openCopies, copyNames } from './copies.js';
import { openSaves } from './saves.js';
import { openMods, modsLine } from './mods.js';
import { changeGameFile, removeGame } from '../custom.js';
import { ownRows, pinRows, forgetNote } from '../usernote.js';
import { undoLast } from '../undo.js';
import { canAllowKid, allowForChild } from '../family.js';
import { gameActionRows, runGameAction, gamePanels, panelAction, panelRows } from '../addons.js';

const RARE = ['kid', 'acc', 'verify', 'folder', 'app', 'copies', 'cut', 'pinmove'];   // behind "More..."
let at = null;   // the row to stand on when the screen opens
/** `key`: a row of the screen; `inside`: the screen behind it (saves, look) at once, Back then leads to the row. */
export const openManage = (id, key = null, inside = false) => {
  at = key;
  if (inside && key === 'look') { openArtEdit(id); set({ manageId: id }); } else if (inside && key === 'saves') openSaves(id); else set({ manageId: id, overlay: 'manage' });
};

const short = (s, n = 40) => (s.length > n ? s.slice(0, n) + '…' : s);

export function mountManage(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('mg.title'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, title, sub, list);
  const rl = createRows(list);

  let opts = false, mainFi = 0;   // the second level, "Launch options", and the row it was opened from
  let resume = null;   // the row to return to from a screen opened here
  let info = null, infoFor = null, infoFailed = false;   // launch options of the game on the screen
  let cinfo = null;                                        // custom game: its file (null until loaded)
  let mods = null;   // what the game has of mods, for its row
  const proton = createProtonRow({ el: () => rl.el('proton'), rerender: () => render(), shown: (id) => state.overlay === 'manage' && state.manageId === id });
  let screen = null;   // what is set for the time it runs, for its row
  let panels = [], panelsFor = null;   // addon panels and metadata for the game on the screen (docs/addons.md, UI kit)

  async function loadPanels(g) {
    panelsFor = g.id; panels = [];
    const list = await gamePanels(g);
    if (panelsFor === g.id) { panels = list; if (state.overlay === 'manage') render(); }
  }

  async function runPanel(entry, action) {
    const next = await panelAction(entry, action);
    panels = panels.map((p) => (p === entry ? next : p));
    render();
  }
  const leave = () => { if (opts) { opts = false; rl.fi = mainFi; render(true); } else set({ overlay: null }); };
  const game = () => gameById(state.manageId);

  async function loadInfo(g) {
    info = null; infoFailed = false; infoFor = g.id; cinfo = null;
    if (g.source === 'custom') api.getCustomInfo(g.id).then((r) => { if (infoFor === g.id) { cinfo = r; if (state.overlay === 'manage') render(); } });
    if (!isReady(g)) return;
    try { const r = await api.getLaunchOptions(g.id); if (infoFor === g.id) info = r; }
    catch (e) { console.error(e); if (infoFor === g.id) infoFailed = true; }
    if (state.overlay === 'manage') render();
  }

  /** A row that needs an answer first. No row on an error: the page itself is not worth one here. */
  async function late(g, ask, show) {
    if (!isReady(g) || g.addon) return;
    let r = null;
    try { r = await ask(g.id); } catch (e) { console.error(e); }
    if (!r || state.overlay !== 'manage' || state.manageId !== g.id || !show(r)) return;
    const cur = !rl.waiting && rl.current();
    render();
    if (cur && !resume) rl.focusKey(cur.key);   // the row may come in above the focus
  }
  function loadLate(g) {
    mods = screen = null;
    proton.clear();
    if (g.source === 'steam' && !g.addon && isReady(g)) proton.load(g.id);
    late(g, api.modsInfo, (r) => modsLine(r) && (mods = r));
    late(g, api.displayInfo, (r) => (screen = screenLine(r)));
  }

  async function saveLaunch(g, next) {
    try { await api.setLaunchOptions(g.id, next.args, next.exe, next.skipLauncher); info = next; toast(t('lo.saved')); }
    catch (e) { console.error(e); toast(t('lo.fail')); }
    render();
  }
  async function editArgs(g) {
    const hint = t('lo.argsHint') + (info.exe || info.argsDirect ? '' : '  ' + t('lo.argsHintUri'));
    const v = await askText({ title: t('lo.argsTitle'), hint, placeholder: '-windowed', okLabel: t('lo.save'), maxLength: 1000, value: info.args, empty: true });   // emptied: no arguments
    if (v != null && v !== info.args) saveLaunch(g, { ...info, args: v });
  }
  /** The start with a name (GOG lists them) that is chosen: its program, with its arguments in front of the user's own. */
  function namedStart() {
    const same = (x) => x.exe.toLowerCase() === info.exe.toLowerCase() && (!x.args || (info.args + ' ').startsWith(x.args + ' '));
    return info.exe ? (info.tasks || []).filter(same).sort((a, b) => b.args.length - a.args.length)[0] : undefined;
  }
  function pickExe(g) {
    const starts = info.tasks || [], cur = namedStart(), named = starts.filter((x) => !x.primary), onName = named.includes(cur);   // the primary one is "as it is"
    if (!info.exes.length && !info.exe && !named.length) { toast(t('lo.noExes')); return; }
    const own = cur ? info.args.slice(cur.args.length).trim() : info.args;
    const withStart = (x) => (x.args ? (x.args + (' ' + own + ' ').replace(' ' + x.args + ' ', ' ')).trim() : own);
    const files = info.exes.filter((x) => !starts.some((s) => s.exe.toLowerCase() === x.toLowerCase()));
    if (info.exe && !onName && !files.includes(info.exe)) files.unshift(info.exe);   // a chosen one that is not found stays in the list
    const items = [{ label: t('lo.auto'), check: !info.exe, run: () => saveLaunch(g, { ...info, exe: null, args: own }) },
      ...named.map((x) => ({ label: x.name, desc: x.args, check: cur === x, run: () => saveLaunch(g, { ...info, exe: x.exe, args: withStart(x) }) })),
      ...files.map((x) => ({ label: x, check: !onName && info.exe === x, run: () => saveLaunch(g, { ...info, exe: x, args: own }) }))];
    openMenu(rl.el('exe'), items, { title: t('lo.exeTitle'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
  }

  const own = (g) => g.source === 'custom' || g.source === 'hydra';   // started by its own file: no other exe to pick
  const fileName = (p) => String(p || '').split(/[\\/]/).pop();
  async function changeFile(g) {
    let p = null;
    try { p = await api.pickGameFile(t('cg.pickTitle'), t('cg.pickFilter')); } catch (e) { console.error(e); }
    if (p) { await changeGameFile(g.id, p); cinfo = await api.getCustomInfo(g.id); render(); }
  }
  function removeAsk(g) {
    openMenu(rl.el('cremove'), [{ label: t('ask.cancel'), run: () => {} }, { label: t('cg.removeYes'), run: async () => { if (await removeGame(g.id)) leave(); } }], { title: t('cg.removeAsk', { title: short(g.title, 36) }), align: 'right' });
  }

  function accountMenu() {
    const items = steamAccountItems({ play: null });
    openMenu(rl.el(holder('acc')), items, { title: t('sw.title'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
  }

  async function makeShortcut(g) {
    try { toast(t('cut.made', { name: await api.shortcutMake(g.id) })); } catch (e) { console.error(e); toast(t('cut.fail')); }
  }

  const canCut = (g) => feature('shortcuts') && isReady(g) && !g.addon && !g.hidden && /^[\w:.!+{}-]{3,160}$/.test(g.id);
  const cutRow = (g) => ({ key: 'cut', kind: 'action', label: t('cut.row'), desc: t('cut.hint'), run: () => makeShortcut(g) });

  /** Another program takes its time to show; an error takes the place of the message. */
  const opening = (app) => toast(t('mg.opening', { app }));
  async function steamProps(g) {
    opening(sourceApp('steam'));
    try { await api.steamProperties(g.id); } catch (e) { console.error(e); toast(t('mg.steamPropsFail')); }
  }

  /** What Hex passes to the game when it starts it. */
  function launchRows(g) {
    const rows = [];
    if (info) {
      rows.push({ key: 'args', kind: 'action', chev: true, label: t('mg.args'), desc: t('mg.argsHint'), value: info.args ? short(info.args) : t('lo.none'), run: () => editArgs(g) });
      if (!own(g) && (feature('windowsGames') || info.exes.length || info.exe)) rows.push({ key: 'exe', kind: 'action', chev: true, label: t('mg.exe'), desc: t('mg.exeHint'), value: info.exe ? short((namedStart() || { name: info.exe }).name) : t('lo.auto'), run: () => pickExe(g) });
      // a pre-launcher that takes a "start the game at once" argument (REDprelauncher, Larian): off unless asked for
      if (info.skipArg && !info.exe) {
        rows.push({ key: 'skip', kind: 'toggle', label: t('mg.skip'), desc: t(g.source === 'steam' ? 'mg.skipSteam' : 'mg.skipHint', { arg: info.skipArg }),
          on: !!info.skipLauncher, run: () => saveLaunch(g, { ...info, skipLauncher: !info.skipLauncher }) });
      }
      if (info.galaxy) rows.push({ key: 'galaxy', kind: 'toggle', label: t('mg.galaxy'), desc: t('mg.galaxyHint'), on: !!state.settings.gogGalaxy,
        run: async () => { await patchSettings({ gogGalaxy: !state.settings.gogGalaxy }); render(); } });
      rows.push(...proton.rows());
      if (/^steam:\d+$/.test(g.id)) rows.push({ key: 'sprops', kind: 'action', mark: 'steam', label: t('mg.steamProps'), desc: t('mg.steamPropsHint'), run: () => steamProps(g) });
    } else if (infoFailed) rows.push({ key: 'fail', kind: 'info', quiet: true, label: t('lo.loadFail') }, { key: 'again', kind: 'action', label: t('cat.retry'), run: () => { loadInfo(g); render(); } });
    else rows.push({ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') });
    return rows;
  }

  const twice = (g) => !g.addon && !!g.copies;
  const toCopies = (join) => { resume = holder('copies'); openCopies(join); };
  function accountRow(g) {
    if (g.source !== 'steam' || !canSwitchSteam()) return [];
    const cur = steamActive() || steamList()[0];
    return [{ key: 'acc', kind: 'action', mark: cur, chev: true, label: t('sw.row'), desc: t('sw.rowHint'), value: cur ? cur.name : '', run: accountMenu }];
  }

  /** Rare things, and what is done once: behind one row, or a row of its own when there is only one. */
  function rareRows(g) {
    const rows = [];
    if (canAllowKid(g)) rows.push({ key: 'kid', kind: 'action', label: t('fam.allowGame'), run: () => allowForChild(g, () => rl.el(holder('kid'))) });
    if (twice(g)) rows.push(...accountRow(g));   // the versions stand in its place
    if (info ? info.canVerify : canManage(g)) rows.push({ key: 'verify', kind: 'action', label: t('menu.verify'), desc: t('mg.verifyHint', { app: sourceApp(g.source) }), run: () => verifyGame(g.id) });
    if (g.installDir && !g.away) rows.push({ key: 'folder', kind: 'action', label: t('menu.folder'), desc: short(g.installDir, 70), run: () => openFolder(g.id) });
    if (!NOT_A_STORE.includes(g.source) && hasLauncherApp(g)) rows.push({ key: 'app', kind: 'action', mark: g.source, label: t('menu.openApp', { app: sourceApp(g.source) }), run: () => { opening(sourceApp(g.source)); openLauncher(g.source); } });
    if (!g.addon && !g.copies) rows.push({ key: 'copies', kind: 'nav', label: t('cp.join'), desc: t('cp.joinHint'), run: () => toCopies(true) });
    if (own(g) && canCut(g)) rows.push(cutRow(g));   // the others have it among the launch options
    if (!g.addon) rows.push(...pinRows(g));
    // (the demo leaves rows out by their key, and knows a game with a file of its own by this one)
    return leftRows(g.source === 'custom' ? [...rows, { key: 'cfile', kind: 'action' }] : rows).filter((r) => r.key !== 'cfile');
  }
  /** The row a thing is found on: its own, or the one it is behind. */
  const holder = (key) => (rl.el(key) ? key : key === 'opts' ? 'args' : RARE.includes(key) ? 'more' : key);
  function openMore(key = null) {
    const list = game() ? rareRows(game()) : [];
    if (list.length < 2) return;
    openMenu(rl.el('more'), list.map((r) => ({ label: r.label, run: r.run })), { align: 'right', index: Math.max(0, list.findIndex((r) => r.key === key)) });
  }

  function rowsOf(g) {
    const rows = [];
    const group = (key, label, list) => { if (list.length) rows.push(...(label ? [{ key: 'h-' + key, kind: 'head', label }] : []), ...list); };

    // the game on the disk: what people come for. The first row is one that changes nothing
    const disk = [];
    if (g.source !== 'thirdparty' && !g.system) disk.push({ key: 'saves', kind: 'nav', label: t('sv.title'), run: () => { resume = 'saves'; openSaves(g.id); } });
    if (mods) disk.push({ key: 'mods', kind: 'nav', label: t('mods.title'), ...modsLine(mods), run: () => { resume = 'mods'; openMods(g.id); } });
    const going = moveOf(g.id);
    if (going) disk.push({ key: 'move', kind: 'nav', label: t('dl.move'), desc: t('dl.moveHint'), value: shortState(going), run: () => { resume = 'move'; openDownloads(going.id); } });
    else if (canMove(g)) disk.push({ key: 'move', kind: 'action', chev: true, label: t('dl.move'), desc: t('dl.moveHint'), run: () => { resume = 'move'; moveMenu(g.id, rl.el('move')); } });
    group('disk', '', disk);   // the first rows under the title need no heading

    const start = [];
    // owned in several stores: which one's version starts
    if (twice(g)) start.push({ key: 'copies', kind: 'nav', label: t('cp.row'), desc: t('cp.rowHint'), value: copyNames(g), run: () => toCopies(false) });
    if (isReady(g) && g.source !== 'xbox' && !g.system) {   // Windows starts a packaged game by its app id, an emulator gets its own arguments: nothing to set
      const few = own(g) ? launchRows(g) : [];
      if (few.length && few.length < 3) start.push(...few);   // only its arguments: not worth a page
      else start.push({ key: 'opts', kind: 'nav', label: t('mg.opts'), value: proton.own || (info && (info.args || info.exe || info.skipLauncher)) ? t('mg.optsOwn') : '', run: () => { mainFi = rl.fi; opts = true; rl.fi = 0; render(true); } });
    }
    if (g.source === 'custom') start.push({ key: 'cfile', kind: 'action', chev: true, label: t('cg.file'), desc: cinfo ? short(fileName(cinfo.file), 60) : '', run: () => changeFile(g) });
    if (screen) start.push({ key: 'disp', kind: 'nav', label: t('gs.title'), ...(screen.value.length > 34 ? { desc: screen.value } : { value: screen.value }), run: () => { resume = 'disp'; openGameScreen(g.id); } });
    if (!twice(g)) start.push(...accountRow(g));
    if (!own(g) && !start.some((r) => r.key === 'opts') && canCut(g)) start.push(cutRow(g));
    group('launch', t('mg.launch'), start);

    if (!g.addon) {
      group('game', t('cg.sec'), [
        { key: 'look', kind: 'nav', label: t('ed.title'), desc: g.originalTitle ? t('ed.was', { t: short(g.originalTitle, 60) }) : '', run: () => { resume = 'look'; openArtEdit(g.id); } },
        ...ownRows(g, rl, () => { if (state.overlay === 'manage') render(); }),
      ]);
    }
    const acts = gameActionRows();   // items add-ons put here (Settings > Add-ons)
    group('addons', t('mg.addons'), acts.map((a) => ({ key: 'ad-' + a.addon + '-' + a.id, kind: 'action', label: a.label, desc: a.addonName, run: () => runGameAction(a, g) })));
    panels.forEach((p, i) => group('pn' + i, p.title + ' · ' + p.addonName, panelRows(p, (act) => runPanel(p, act), 'pn' + i)));

    const rare = rareRows(g);
    if (rare.length === 1) rows.push(rare[0]);
    else if (rare.length) rows.push({ key: 'more', kind: 'action', chev: true, label: t('mg.more'), desc: rare.slice(0, 3).map((r, i) => (i ? midSentence(r.label) : r.label).replace(/…$/, '')).join(', '), run: () => openMore() });

    if (isReady(g) && (info ? info.canUninstall || isHexItch(g) : canUninstall(g))) {   // `info` is from before it was removed
      const setup = !!info && !!info.ownUninstaller;
      group('remove', t('mg.remove'), [{ key: 'uninstall', kind: 'action', danger: true, label: t('menu.uninstall'), desc: t({ hex: 'mg.uninstallHex', setup: 'mg.uninstallSetup', windows: 'mg.uninstallWin', page: 'mg.uninstallIn', client: 'mg.uninstallHint' }[uninstallWay(g, setup)], { app: sourceApp(g.source) }), run: () => uninstallGame(g.id, rl.el('uninstall'), setup) }]);
    }
    if (g.source === 'custom') group('remove', t('mg.remove'), [{ key: 'cremove', kind: 'action', danger: true, label: t('cg.remove'), desc: t('cg.removeHint'), run: () => removeAsk(g) }]);
    return rows;
  }

  function render(animate = false) {
    const g = game();
    if (!g) return;
    sub.textContent = g.title;
    title.textContent = t(opts ? 'mg.opts' : 'mg.title');
    rl.render(opts ? [...launchRows(g), ...(canCut(g) && !own(g) ? [cutRow(g)] : [])] : rowsOf(g), { scope: g.id + (opts ? ':opts' : ''), animate });
    if (resume) rl.focusKey(opts ? resume : holder(resume));   // also when late rows push it down
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'manage';
      root.hidden = !on;
      if (on && game()) {
        const goal = at;
        if (at) { resume = at; at = null; }
        rl.fi = 0; rl.reset();
        const was = backFromMenu(); opts = !!was && was.opts;
        forgetNote();
        loadInfo(game());
        loadPanels(game());
        loadLate(game());
        render(true);
        requestAnimationFrame(() => root.classList.add('shown'));
        // the search asked for something behind "More...": the menu opens on it once the page stands
        if (goal && holder(goal) === 'more' && rl.el('more')) setTimeout(() => { if (state.overlay === 'manage' && !isMenuOpen() && resume === goal) openMore(goal); }, 300);
      } else { root.classList.remove('shown'); if (!state.overlay) resume = null; }
    } else if (state.overlay === 'manage' && !game()) set({ overlay: null });
    else if (state.overlay === 'manage' && (keys.has('libVer') || keys.has('steamAcc') || keys.has('steamVer') || keys.has('addonVer') || keys.has('dlStores') || keys.has('downloads'))) render();
  });

  return {
    here: () => ({ opts }),
    command(cmd) {
      resume = null;
      if (rl.command(cmd)) return true;
      if (cmd === 'back') leave();
      else if (cmd === 'undo') { if (state.undo) undoLast(); }
      return true;
    },
  };
}
