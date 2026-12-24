// "Версии игры": which store's copy Play starts, a copy shown as a game of its own, and two games joined into one.
// Opened from "Управление игрой". A game with one copy opens straight on the "join with" list.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, isReady } from '../state.js';
import { searchGames } from '../libsearch.js';
import { t } from '../i18n.js';
import { sourceName, sourceShort, fmtSize, fmtPlaytime, normalize } from '../util.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { openMenu } from '../parts/menu.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { playCopy, install } from '../actions.js';
import { offerUndo, undoLast } from '../undo.js';

let start = 'list';   // 'list' | 'join': what the screen opens on
export const openCopies = (join = false) => { start = join ? 'join' : 'list'; set({ overlay: 'copies' }); };

const short = (s, n = 36) => (s.length > n ? s.slice(0, n).trimEnd() + '…' : s);
/** The stores of a tile, for the row on the manage screen. */
export const copyNames = (g) => [...new Set((g.copies || [g]).map((c) => c.system || sourceShort(c.source)))].join(', ');

const FILLER = new Set(['the', 'of', 'and', 'a', 'in', 'edition']);
const words = (s) => normalize(s).split(/[^\p{L}\p{N}]+/u).filter((w) => w && !FILLER.has(w));
/** Library games whose title starts like this one's ("Game" and "Game: Definitive Edition"), the closest first. */
function similar(g) {
  const mine = words(g.originalTitle || g.title);
  const near = (x) => { const w = words(x.originalTitle || x.title); let n = 0; while (n < w.length && w[n] === mine[n]) n++; return n && n / Math.max(w.length, mine.length); };
  return state.games.map((x) => ({ x, s: x.addon || x.id === g.id ? 0 : near(x) })).filter((r) => r.s > 0).sort((a, b) => b.s - a.s || a.x.title.localeCompare(b.x.title)).slice(0, 8).map((r) => r.x);
}

export function mountCopies(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let mode = 'list', copies = null, failed = false, query = '', busy = false, seq = 0, listed = false;
  const game = () => gameById(state.manageId);

  function show(next) { mode = next; query = ''; rl.fi = 0; rl.reset(); render(true); }

  function leave() {
    if (mode === 'join' && start === 'list') { show('list'); rl.focusKey('join'); return; }
    set({ overlay: 'manage' });
  }

  async function load() {
    const g = game(), ticket = ++seq;
    if (!g || !g.copies) return;
    failed = false;
    try {
      const r = await api.gameCopies(g.id);
      if (ticket !== seq) return;
      // the backend lists the one that starts first; on the screen a row stays where it was when the choice moves
      const at = (c) => { const i = (copies || []).findIndex((x) => x.id === c.id); return i < 0 ? 99 : i; };
      copies = r.sort((a, b) => at(a) - at(b));
    } catch (e) { console.error(e); if (ticket !== seq) return; failed = true; }
    render();
  }

  /** One change at a time: a second press while the first is being saved would act on a list that is out of date. `done`: the message, or what gives it. */
  async function change(fn, done) {
    if (busy) return false;
    busy = true;
    try { await fn(); if (typeof done === 'function') done(); else toast(done); return true; }
    catch (e) { console.error(e); toast(t('toast.saveFail')); return false; }
    finally { busy = false; }
  }

  const prefer = (c) => change(() => api.setPreferredCopy(c.id, true), t(isReady(c) || !copies.some(isReady) ? 'cp.set' : 'cp.setLater', { store: sourceName(c.source) }));

  /** At once, with the way back in the message. The choice of the version that starts is kept by the backend; without one a joined tile goes by its first game. */
  function separate(c) {
    const rest = copies.find((x) => x !== c && x.front) || copies.find((x) => x !== c);
    const [first, second] = c.front ? [c, rest] : [rest, c];
    return change(() => api.separateCopy(c.id), () => offerUndo(t('cp.separated', { t: short(c.title) }), { run: async () => { await api.joinGames(first.id, second.id); toast(t('cp.joined')); } }));
  }

  function more(c) {
    const items = [c.installed ? { label: t('cp.once'), run: () => { const id = state.manageId; set({ overlay: null }); playCopy(id, c); } } : { label: t('cp.install'), run: () => install(c.id) },
      { label: t('cp.separate'), run: () => separate(c) }];
    if (copies.some((x) => x.preferred)) items.push({ label: t('cp.auto'), run: () => change(() => api.setPreferredCopy(c.id, false), t('cp.autoSet')) });
    openMenu(rl.el('c-' + c.id), items, { title: sourceName(c.source), align: 'right' });
  }

  function copyRow(c, g) {
    const chosen = copies.some((x) => x.preferred), front = copies.find((x) => x.front);
    const facts = [t(c.away ? 'emu.away' : c.installed ? 'cp.installed' : 'cp.notInstalled'), c.installed ? fmtSize(c.sizeBytes) : '', c.playtimeSecs >= 60 ? (c.playtimeFrom === 'hex' ? t('cp.viaHex', { t: fmtPlaytime(c.playtimeSecs) }) : fmtPlaytime(c.playtimeSecs)) : ''];
    if (c.title !== g.title) facts.unshift(short(c.title, 44));
    if (c.preferred && !c.front && front) facts.push(t('cp.instead', { store: sourceName(front.source) }));
    return { key: 'c-' + c.id, kind: 'radio', lead: c.source, label: sourceName(c.source), desc: facts.filter(Boolean).join('  ·  '), on: chosen ? c.preferred : c.front, run: () => prefer(c), more: () => more(c) };
  }

  function listRows(g) {
    const join = { key: 'join', kind: 'nav', icon: 'grid', label: t('cp.join'), desc: t('cp.joinHint'), run: () => show('join') };
    return [{ key: 'intro', kind: 'info', label: t('cp.intro') }, ...copies.map((c) => copyRow(c, g)), join];
  }

  async function find() {
    const v = await askText({ title: t('cp.findTitle'), hint: t('cp.findHint'), okLabel: t('cp.find'), maxLength: 80, value: query });
    if (v != null && state.overlay === 'copies') { show('join'); query = v; rl.reset(); render(); }
  }

  function joinAsk(g, x) {
    const name = (y) => short(y.title, 30) + (g.title === x.title ? ` (${sourceShort(y.source)})` : '');
    openMenu(rl.el('j-' + x.id), [{ label: t('ask.cancel'), run: () => {} }, { label: t('cp.joinDo'), run: async () => {
      if (!(await change(() => api.joinGames(g.id, x.id), t('cp.joined'))) || state.overlay !== 'copies') return;
      start = 'list'; copies = null; show('list'); load();   // one tile now: show its copies
    } }], { title: t('cp.joinAsk', { a: name(g), b: name(x) }), align: 'right' });
  }

  const joinable = (g) => (query ? searchGames(query).filter((x) => x.id !== g.id && !x.addon).slice(0, 30) : similar(g));

  function joinRows(g, found) {
    return [{ key: 'intro', kind: 'info', label: t('cp.joinIntro') },
      ...found.map((x) => ({ key: 'j-' + x.id, kind: 'action', lead: x.source, label: short(x.title, 60), desc: [copyNames(x), x.installed ? t('cp.installed') : t('cp.notInstalled')].join('  ·  '), run: () => joinAsk(g, x) })),
      { key: 'find', kind: 'action', chev: true, label: t('cp.findRow'), value: query ? short(query, 24) : '', run: find }];
  }

  function render(animate = false) {
    const g = game();
    if (!g) return;
    title.textContent = t(mode === 'join' ? 'cp.joinTitle' : 'cp.title');
    sub.textContent = g.title;
    // the list arriving starts at its top; after that the focus stays on its row
    const had = listed && mode === 'list' && rl.current();
    if (!had && mode === 'list') rl.fi = 0;
    listed = mode === 'list' && !!copies;
    const found = mode === 'join' ? joinable(g) : null;
    const none = found ? (found.length ? null : { title: query ? t('cp.none', { q: short(query, 40) }) : t('cp.noSimilar'), acts: [{ label: t('cp.findRow'), run: find }] }) : failed ? { title: t('cp.loadFail'), acts: [{ label: t('cat.retry'), run: load }] } : copies ? null : { title: t('store.loading'), wait: true };
    empty.show(none);
    if (none) return;
    rl.render(found ? joinRows(g, found) : listRows(g), { scope: mode, animate });
    if (had) rl.focusKey(had.key);
  }

  subscribe((keys) => {
    const on = state.overlay === 'copies';
    if (keys.has('overlay')) {
      root.hidden = !on;
      seq++;   // answers still on their way belong to the previous opening
      if (!on) { root.classList.remove('shown'); return; }
      copies = null; failed = false;
      show(start);
      load();
      requestAnimationFrame(() => root.classList.add('shown'));
    } else if (on && keys.has('libVer')) {
      const g = game();
      if (!g) set({ overlay: null });
      else if (mode === 'list' && !g.copies) set({ overlay: 'manage' });   // the last other copy left: nothing to choose here
      else { render(); load(); }
    }
  });

  return {
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'undo') { if (state.undo) undoLast(); } else if (cmd === 'back' || cmd === 'settings') leave();
      return true;
    },
  };
}
