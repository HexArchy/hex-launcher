// Game page: small tile and title on top, logo, Play, details. Down from the buttons opens the second screen
// (description, trailers, screenshots, reviews); Up returns.
import { h, ico, enter } from '../dom.js';
import { state, set, subscribe, gameById, leavePage, isChild, isAway, feature } from '../state.js';
import { play, quitGame, stopWaiting, isQuitting, isStarting } from '../actions.js';
import { api, onMediaChanged, onBackendEvent } from '../ipc.js';
import { fillLine } from '../parts/framesline.js';
import { originName, playtimeInfo, fmtLast, fmtSizeOrApprox } from '../util.js';
import { t, locale, plural } from '../i18n.js';
import { fillFace } from '../parts/art.js';
import { createGameBlock } from '../parts/gameblock.js';
import { openMenu, gameMenuItems, calm } from '../parts/menu.js';
import { createDetails, prefetchDetails, storeLang } from './details.js';
import { askFit, updateFact, downloadOf, failedInstall, describe, openDownloads } from '../downloads.js';
import { fitWarning } from '../parts/willrun.js';
import { dateText } from '../parts/priceline.js';
import { trophiesOf, pinsOf, pinnedOf, cup, lineText } from '../trophies.js';
import { openGameTrophies, openStorage } from '../open.js';
import { ownedGameFor } from '../friends.js';
import { createNoteLine } from '../parts/noteline.js';
import { checkRoom, shortageText } from '../room.js';
import { ownerOf, forgetOwners, steamList, loadSteamAccounts, canSwitchSteam } from '../steam.js';
import { isOutside } from '../copies.js';
import { onNetworkBack } from '../offline.js';

export function mountPage(root) {
  const app = document.getElementById('app');
  const tile = h('div', { class: 'ptile' });
  const title = h('h1', { class: 'ptitle' });
  const block = createGameBlock({
    onPlay: (id) => play(id),
    onMore: (g, anchor) => openMenu(anchor, gameMenuItems(g, { onPage: true })),
  });
  // a game that is only starting cannot be quit yet: the same button stops the waiting
  const quit = h('button', { class: 'quit ringable', type: 'button', onclick: () => state.pageId && !turned() && (isStarting(state.pageId) ? stopWaiting : quitGame)(state.pageId) });
  let turned = calm(false);   // the game came while the thumb was on its way to "Stop waiting": that press does not quit it
  quit.hidden = true;
  block.actions.append(quit);
  const v = { time: h('b'), last: h('b'), size: h('b'), hltb: h('b'), launcher: h('b') };
  const col = (label, b, cls = '') => h('div', { class: 'k ' + cls }, h('span', null, label), b);
  const colTime = col(t('info.time'), v.time);
  const colLast = col(t('info.last'), v.last);
  const updNote = h('em', { class: 'kn', hidden: true });
  colLast.append(updNote);
  const colHltb = col(t('info.hltb'), v.hltb);
  colHltb.hidden = true;
  const colSize = col(t('info.size'), v.size), colFrom = col(t('info.launcher'), v.launcher);
  const ownNote = h('em', { class: 'kn', hidden: true });   // the account stands with its launcher
  colFrom.append(ownNote);
  const ownAvatar = (src) => { const im = h('img', { class: 'oav', src, alt: '', draggable: 'false' }); im.addEventListener('error', () => im.remove()); return im; };
  const sec = h('div', { class: 'psec', role: 'group', 'aria-label': t('info.details') },
    h('div', { class: 'cols' },
      colTime, colLast, colSize, colFrom,
      colHltb));   // what comes last stands last: nothing is pushed aside
  // one compact trophy line: cup, "23/50 · 46%" and a thin bar; hidden when the account has no trophies for the game
  const tline = h('button', { class: 'ptro ringable', type: 'button', hidden: true, title: t('hint.trophies'), onclick: () => state.pageId && openGameTrophies(state.pageId) });
  // friends in this game right now, from the friends list the app already has; a click opens the one friend, or the list on the first who can be joined
  const fline = h('button', { class: 'ptro pfr ringable', type: 'button', hidden: true, onclick: () => toFriends() });
  // the gravest thing that stands in the way, before the button is pressed; without a way on it is plain text
  let onWarn = null;
  const rtext = h('b'), otext = h('b');
  const rline = h('button', { class: 'ptro pwarn ringable', type: 'button', hidden: true, onclick: () => onWarn && onWarn() }, rtext);
  const oline = h('p', { class: 'ptro pwarn', hidden: true }, otext);
  const note = createNoteLine((l, on) => showLine(l, on)), nline = note.el;
  // how it ran the last time (src/frames.rs); a click shows the numbers behind it
  let ran = null;
  const sline = h('button', { class: 'ptro ringable', type: 'button', hidden: true, onclick: () => { openDetails(); det.show('ran', ran); } });
  const under = [rline, oline, tline, sline, fline, nline];   // what is graver comes first
  sec.append(...under);
  const ptop = h('div', { class: 'ptop' }, tile, title);
  const peek = h('button', { class: 'peek', type: 'button', tabindex: '-1', 'aria-label': t('det.hint'), onclick: () => openDetails() }, ico('chevron'));
  // opened straight on the info (Down on Home): Up from its top goes back to Home, not to the buttons
  let direct = false;
  const det = createDetails({ onUp: () => { if (direct) leavePage(); else closeDetails(); }, onNote: (g) => note.fill(g) });
  // a mouse needs a visible way back too
  const back = h('button', { class: 'st-back pback ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => self.command('back') }, ico('back'));
  root.append(ptop, block.el, sec, peek, det.el, back);

  let inDetails = false;
  let fi = 0;   // 0 play, 1 more, 2 quit or stop waiting (only while the game runs or starts)
  const btns = () => (quit.hidden ? block.buttons : [...block.buttons, quit]);
  const lines = [rline, tline, sline, fline];   // the note is not a stop on the way down: View / F2 or a click opens it
  let line = null;   // the line under the facts that has the focus instead of a button
  const paintFocus = () => { [...block.buttons, quit].forEach((b, j) => b.classList.toggle('is-focus', !inDetails && !line && !b.hidden && j === fi)); lines.forEach((l) => l.classList.toggle('is-focus', !inDetails && l === line)); };
  const setFocus = (i) => { fi = i; line = null; paintFocus(); };
  const setLine = (l) => { line = l; paintFocus(); };
  /** The line above or below; null past either end. */
  const seen = (l) => !l.hidden && !l.classList.contains('over');
  const nextLine = (d) => { const on = lines.filter(seen); return on[(line ? on.indexOf(line) : -1) + d] || null; };
  /** Shows or hides a line. There is room for two: the others wait (`over`), and View / F2 still opens the note. The one with the focus keeps its place. */
  function showLine(l, on) {
    l.hidden = !on;
    const all = under.filter((x) => !x.hidden), two = line && all.indexOf(line) > 1 ? [all[0], line] : all.slice(0, 2);
    all.forEach((x) => x.classList.toggle('over', !two.includes(x)));
    if (line && !seen(line)) setFocus(fi);
  }
  lines.forEach((l) => l.addEventListener('pointerenter', () => !inDetails && setLine(l)));
  block.buttons.forEach((b, j) => b.addEventListener('pointerenter', () => !inDetails && setFocus(j)));
  quit.addEventListener('pointerenter', () => !inDetails && setFocus(2));

  const setDirect = (on) => { direct = on; root.classList.toggle('direct', on); };
  function openDetails() {
    const g = gameById(state.pageId);
    if (!g || inDetails || state.screen !== 'page') return;
    inDetails = true;
    root.classList.add('det');
    app.dataset.details = '1';
    [...block.buttons, quit].forEach((b) => b.classList.remove('is-focus'));
    paintFocus();
    det.open(g);
  }
  function closeDetails() {
    if (!inDetails) return;
    inDetails = false;
    root.classList.remove('det');
    delete app.dataset.details;
    det.reset();
    if (line) paintFocus(); else setFocus(Math.min(fi, btns().length - 1));
  }

  // a game that is not installed shows the store's size from its system requirements, marked approximate
  const storeSize = new Map();   // id -> bytes | null
  const fitOf = new Map();   // id -> what is known about the game on this computer
  let lack = null, roomFor = null;
  /** [text, what a press opens], or null when all is well: the failed install, no room, no internet, a PC that is too weak. */
  function warning(g) {
    const failed = !isChild() && failedInstall(g), waits = !g.installed && !isChild() && !downloadOf(g);
    if (failed) return [describe(failed), () => (failed.issue === 'noSpace' ? openStorage(null, null, { drive: failed.drive }) : openDownloads(failed.id))];
    if (lack && roomFor === g.id && waits) return [shortageText(lack), () => openStorage()];
    // known to be played over the internet alone, or still to be downloaded
    if (state.offline && ((state.goodFor[g.id] || {}).offline === false || (waits && !g.system && !g.addon && !isAway(g)))) return [t('off.needs'), null];
    const weak = waits && fitOf.has(g.id) && fitWarning(fitOf.get(g.id));
    return weak ? [weak, () => { openDetails(); det.show('fit', fitOf.get(g.id)); }] : null;
  }
  function fillWarn(g) {
    const [text, run] = warning(g) || [''];
    onWarn = run;
    (run ? rtext : otext).textContent = text;
    showLine(rline, !!text && !!run);
    showLine(oline, !!text && !run);
  }
  function fillRoom(g) {
    if (roomFor !== g.id) lack = null;
    roomFor = g.id;
    checkRoom(g, storeSize.get(g.id)).then((l) => { if (roomFor === g.id) { lack = l; fillWarn(gameById(g.id) || g); } });
  }
  const learnFit = (g) => askFit(g.id).then((f) => { fitOf.set(g.id, f); const cur = gameById(state.pageId); if (cur && cur.id === g.id) fillWarn(cur); }).catch(() => {});
  function paintSize(g) {
    const upd = updateFact(g);
    colSize.firstChild.textContent = upd ? upd.label : t('info.size');
    v.size.textContent = upd ? upd.value : fmtSizeOrApprox(g, storeSize.get(g.id)) || '—';
  }
  function fillSize(g) {
    fillRoom(g);
    fillWarn(g);
    paintSize(g);
    if (g.installed || g.system || isChild()) return;
    if (g.sizeBytes != null) learnFit(g);
    if (g.sizeBytes != null || storeSize.has(g.id)) return;
    storeSize.set(g.id, null);
    api.getStoreSize(g.id, storeLang()).then((b) => {
      storeSize.set(g.id, b || null);
      learnFit(g);   // from the same page of the store, now on disk
      const cur = gameById(state.pageId);
      if (cur && cur.id === g.id) fillSize(cur);
    }).catch(() => storeSize.delete(g.id));
  }

  // an installed Steam game that was updated since it was last played: one quiet line under that date, from Steam's own file
  // or what was captured the last time it was played, until it is looked at
  // what was learned about a game the last time its page was open: there at once, and put right when the answers come
  const known = new Map();   // id -> { upd, ran, tro, hltb }
  const kept = (id) => known.get(id) || {};
  const learn = (id, what) => { const now = { ...kept(id), ...what }; known.delete(id); known.set(id, now); if (known.size > 60) known.delete(known.keys().next().value); };

  let updFor = null;
  async function newShots(g) {
    if (!g.lastPlayed || Date.now() / 1000 - g.lastPlayed > 14 * 86400) return 0;
    try { return (await api.mediaGame(g.id)).fresh || 0; } catch { return 0; }
  }
  function paintUpdated({ n = 0, at = null } = {}) {
    updNote.textContent = n ? t('md.new', { n, w: plural('md.newW', n) }) : at ? t('news.updated', { date: dateText(at) }) : '';
    updNote.hidden = !n && !at;
  }
  async function fillUpdated(g) {
    if (updFor !== g.id) paintUpdated(kept(g.id).upd);
    updFor = g.id;
    const n = await newShots(g);
    const at = !n && g.source === 'steam' && g.installed && g.lastPlayed ? await api.updatedSincePlayed(g.id).catch(() => null) : null;
    learn(g.id, { upd: { n, at } });
    if (updFor === g.id) paintUpdated({ n, at });
  }

  let ranFor = null;
  function paintRan(r) {
    ran = r;
    if (r) fillLine(sline, r);
    showLine(sline, !!r);
  }
  function fillRan(g) {
    const on = feature('frames') && !isChild();
    if (ranFor !== g.id || !on) paintRan(on && kept(g.id).ran || null);
    ranFor = g.id;
    if (!on) return undefined;
    return api.framesLast(g.id).then((r) => { learn(g.id, { ran: r }); if (ranFor === g.id) paintRan(r); }).catch((e) => { console.error(e); if (ranFor === g.id) showLine(sline, false); });
  }

  let troFor = null;
  function fillTro(g) {
    const paint = (r, pins = []) => {
      tline.replaceChildren();
      showLine(tline, !!r && !!r.total);
      if (tline.hidden) return;
      tline.append(cup(r.platinum ? 'platinum' : 'none', 'big'), h('b', null, lineText(r)),
        h('span', { class: 'tbar' }, h('i', { style: `width:${Math.max(r.unlocked ? 3 : 0, r.percent)}%` })), ...(r.platinum ? [h('em', null, t('tro.platinum'))] : []));
      const next = pinnedOf(r, pins).find((x) => x.name);   // a secret one is not named
      if (next) tline.append(h('span', { class: 'ptro-next' }, t('tro.next', { n: next.name })));
    };
    if (troFor !== g.id) paint(...(kept(g.id).tro || []));
    troFor = g.id;
    return Promise.all([trophiesOf(g.id), pinsOf(g.id)]).then((got) => { learn(g.id, { tro: got }); if (troFor === g.id) paint(...got); });
  }

  // HowLongToBeat, story to completionist ("12–40 h"); hidden while unknown
  let hltbFor = null;
  function fillHltb(g) {
    const on = !g.addon && !isChild(), paint = (r) => {
      colHltb.hidden = true;
      if (!r) return;
      const nf = (n) => new Intl.NumberFormat(locale()).format(n);
      const lo = r.main || r.plus || r.full, hi = r.full || r.plus;
      if (!lo) return;
      v.hltb.textContent = t('hltb.hours', { h: hi && hi > lo ? `${nf(lo)}–${nf(hi)}` : nf(lo) });
      v.hltb.title = [['hltb.main', r.main], ['hltb.plus', r.plus], ['hltb.full', r.full]].filter(([, x]) => x).map(([k, x]) => `${t(k)}: ${t('hltb.hours', { h: nf(x) })}`).join('\n');
      colHltb.hidden = false;
    };
    if (hltbFor !== g.id || !on) paint(on && kept(g.id).hltb);
    hltbFor = g.id;
    if (!on) return undefined;
    return api.getHltb(g.id, g.title).then((r) => { learn(g.id, { hltb: r }); if (hltbFor === g.id) paint(r); }).catch(() => {});
  }

  let frFor = null, inGame = [];
  const noFriends = () => { inGame = []; showLine(fline, false); };
  function toFriends() {
    const p = inGame.find((x) => x.join) || inGame[0];
    set({ overlayAt: !p ? null : inGame.length === 1 ? { friend: p.key, top: true } : { on: 'f-' + p.key }, friendsFrom: null, overlay: 'friends' });
  }
  function fillFriends(g) {
    if (frFor !== g.id) noFriends();
    frFor = g.id;
    if (!state.friends || !state.friends.enabled || !state.friends.inGame) { noFriends(); return undefined; }
    return api.friendsGet(false).then((view) => {
      if (frFor !== g.id) return;
      const here = (view && view.people || []).filter((p) => p.game && (ownedGameFor(p.game) || {}).id === g.id);
      inGame = here;
      showLine(fline, here.length > 0);
      if (!here.length) return;
      const names = here.slice(0, 3).map((p) => p.name).join(', ') + (here.length > 3 ? ' ' + t('tro.more', { n: here.length - 3 }) : '');
      const avs = here.slice(0, 3).map((p) => {
        const a = h('span', { class: 'pfr-av' }, (String(p.name).match(/[\p{L}\p{N}]/u) || ['?'])[0].toUpperCase());
        if (p.avatar) { const im = h('img', { alt: '', src: p.avatar, referrerpolicy: 'no-referrer', draggable: 'false' }); im.addEventListener('error', () => im.remove()); a.append(im); }
        return a;
      });
      fline.replaceChildren(h('span', { class: 'pfr-avs' }, avs), h('b', null, t('page.friendsIn', { names })));
    }).catch(() => { if (frFor === g.id) noFriends(); });
  }

  // who owns an installed Steam game; only with two or more Steam accounts on this PC
  let ownFor = null;
  function fillOwner(g) {
    const plain = () => { v.launcher.textContent = originName(g); ownNote.hidden = true; };
    if (ownFor !== g.id) plain();
    ownFor = g.id;
    if (g.source !== 'steam' || !g.installed || isChild()) { plain(); return; }
    (steamList().length ? Promise.resolve() : loadSteamAccounts()).then(() => (steamList().length > 1 ? ownerOf(g.id) : null)).then((o) => {
      if (ownFor !== g.id) return;
      const acc = o ? steamList().find((a) => a.steamId === o.steamId) : null;
      if (!acc) { plain(); return; }
      v.launcher.replaceChildren(originName(g) + ' · ', ...(acc.avatar ? [ownAvatar(acc.avatar)] : []), acc.name);
      // where Steam cannot be restarted there is no question either (steamPlayGate)
      const asks = !acc.active && canSwitchSteam();
      ownNote.textContent = asks ? t('sw.ownerAway') : '';
      ownNote.hidden = !asks;
    });
  }

  /** What goes with a start and an end of the game: the buttons, and nothing that has to be asked for. */
  function paintRun(g) {
    quit.hidden = !isStarting(g.id) && (!state.running[g.id] || state.running[g.id] === 'closing' || isQuitting(g.id) || isOutside(g.id));
    const does = quit.hidden ? '' : t(isStarting(g.id) ? 'launch.stopWaiting' : 'play.quit');
    if (does && quit.textContent && quit.textContent !== does && shown === g.id) turned = calm();
    quit.textContent = does;
    if (quit.hidden && fi > 1) setFocus(0);
  }

  // the store's words are asked for while the first screen is looked at, so the second one has them; not for a page one only passes
  let soon = 0;
  function askAhead(id) {
    clearTimeout(soon);
    if (!isChild()) soon = setTimeout(() => { if (state.screen === 'page' && state.pageId === id && !inDetails) prefetchDetails(id).catch(() => {}); }, 300);
  }

  let shown = null, opening = 0;
  function fill() {
    const g = gameById(state.pageId);
    // the game left the library while its page was open (source switched off, add-on removed): go back
    if (!g) { if (shown && state.screen === 'page') { shown = null; set({ screen: state.pageFrom || 'home' }); } return; }
    const animate = g.id !== shown && state.screen === 'page';
    if (g.id !== shown) { closeDetails(); quit.textContent = ''; }
    shown = g.id;
    title.textContent = g.title;
    tile.textContent = '';
    tile.append(fillFace(h('span', { class: 'pface' }), g, { square: true }));
    block.update(g, { animate });
    paintRun(g);
    const pt = playtimeInfo(g);
    colTime.firstChild.textContent = pt.label;
    v.time.textContent = pt.text;
    colTime.hidden = !pt.text;
    v.last.textContent = state.running[g.id] === 'running' ? t('dl.now') : fmtLast(g);
    colLast.hidden = !v.last.textContent || (!g.lastPlayed && state.running[g.id] !== 'running' && pt.text === t('fmt.never'));   // "not played" is said once
    fillSize(g);
    colFrom.firstChild.textContent = t(g.system ? 'emu.system' : 'info.launcher');
    colSize.hidden = !!g.system && g.sizeBytes == null;   // the files belong to the emulator's own folders
    fillOwner(g);
    const asked = [note.fill(g), fillUpdated(g), fillTro(g), fillRan(g), fillHltb(g), fillFriends(g)];
    if (!animate) return;
    // what is known within a moment comes in together with the rest, not after it
    const my = ++opening;
    sec.classList.add('wait');
    Promise.race([Promise.allSettled(asked), new Promise((r) => { setTimeout(r, 100); })]).then(() => { if (my === opening) { sec.classList.remove('wait'); enter([sec], 0); } });
  }
  subscribe((keys) => {
    if (keys.has('pageId') && !keys.has('screen')) setDirect(false);
    // a page that opens is filled below, once; one that nobody sees is filled when it opens
    if (state.screen === 'page' && !keys.has('screen')) {
      if (keys.has('pageId') || keys.has('libVer')) fill();
      else if (keys.has('running')) { const cg = gameById(state.pageId); if (cg) { block.update(cg); paintRun(cg); } }
      if (keys.has('pageId')) askAhead(state.pageId);
    }
    if ((keys.has('downloads') || keys.has('addonDownloads') || keys.has('launcherSetup')) && state.screen === 'page') { const cg = gameById(state.pageId); if (cg) { block.update(cg); paintSize(cg); fillWarn(cg); } }
    if (keys.has('overlay') && !state.overlay && state.screen === 'page') { const cg = gameById(state.pageId); if (cg) { note.fill(cg); fillUpdated(cg); } }   // back from "Manage game", where the note can change, or from its pictures
    if (keys.has('steamVer') || keys.has('steamAcc')) { forgetOwners(); const cg = gameById(state.pageId); if (cg) fillOwner(cg); }
    if (keys.has('offline') || keys.has('goodFor')) { const cg = gameById(state.pageId); if (cg) fillWarn(cg); }
    if (keys.has('trophyVer')) { const cg = gameById(state.pageId); if (cg) fillTro(cg); }
    if (keys.has('friends') && state.screen === 'page') { const cg = gameById(state.pageId); if (cg) fillFriends(cg); }
    if (keys.has('screen')) {
      direct = false;
      if (state.screen === 'page') {
        setDirect(!!state.pageInfo);   // the class stays while the page fades out again
        closeDetails(); setFocus(0); fill(); askAhead(state.pageId);
        if (direct) openDetails();
      } else { closeDetails(); if (state.screen !== 'storepage' && !(state.pageOver && state.pageOver.on === state.screen)) state.pageOver = null; }
      if (state.pageInfo) set({ pageInfo: false });
    }
  });
  onNetworkBack(() => { storeSize.forEach((b, id) => { if (!b) storeSize.delete(id); }); const cg = state.screen === 'page' && gameById(state.pageId); if (cg) { fillSize(cg); fillHltb(cg); } });
  onBackendEvent('frames-changed', () => { const cg = state.screen === 'page' && gameById(state.pageId); if (cg) fillRan(cg); });
  onMediaChanged(() => { const cg = state.screen === 'page' && gameById(state.pageId); if (cg) fillUpdated(cg); });
  fill();
  setFocus(0);

  const self = {
    /** Back to the first screen of the game; false when that is what is shown. */
    leaveInfo() { if (!inDetails) return false; if (direct) leavePage(); else closeDetails(); return true; },
    /** Wheel down opens the details, up goes back one level. */
    wheel(dir) {
      if (inDetails) return det.command(dir > 0 ? 'down' : 'up');
      if (dir > 0) openDetails(); else leavePage();
      return true;
    },
    command(cmd) {
      if (inDetails) {
        if (cmd === 'back') { if (!det.command('back')) self.leaveInfo(); return true; }
        // centred: the button it hangs on elsewhere is on the first screen
        if (cmd === 'menu' && !det.viewing) { const g = gameById(state.pageId); if (g) openMenu(null, gameMenuItems(g, { onPage: true })); return true; }
        det.command(cmd);
        return true;
      }
      switch (cmd) {
        case 'left': if (!line) setFocus(Math.max(0, fi - 1)); return true;
        case 'right': if (!line) setFocus(Math.min(btns().length - 1, fi + 1)); return true;
        case 'accept': (line || btns()[fi]).click(); return true;
        case 'menu': block.more.click(); return true;
        case 'filters': note.edit(); return true;
        case 'up': if (line) { const l = nextLine(-1); if (l) setLine(l); else setFocus(fi); return true; }   // falls through
        case 'back': leavePage(); return true;
        case 'down': { const l = nextLine(1); if (l) setLine(l); else openDetails(); return true; }
        default: return false;
      }
    },
  };
  return self;
}
