// Trophies overview (overlay): the games by completion on the left, what was earned last on the right, one line with the totals under the title.
// Reached from Settings and from the library tile of Home. Enter opens a game's trophy list (gametro.js); X reads the library again, for whoever
// does not want to wait. Trophies are Steam achievements of the signed-in account (see js/trophies.js).
import { h, ico, enter, softTop } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, settingsFrom, subscribe, gameById, backFromMenu } from '../state.js';
import { toast } from '../parts/toast.js';
import { t, numbered } from '../i18n.js';
import { tlang, cup, lineText, trophyIcon, rarityText, dayOf } from '../trophies.js';
import { gameIcon } from '../parts/art.js';
import { twoStart, twoFit, twoStep } from '../parts/twocols.js';
import { reveal } from '../nav.js';
import { emptyState } from '../parts/empty.js';
import { keeper, same } from '../parts/kept.js';
import { openGameTrophies } from './gametro.js';

let from = 'settings';   // where the screen was opened from: 'settings' | null (Home)
export const openTrophies = (origin = null) => { from = origin; set({ overlay: 'trophies' }); };

export function mountTrophies(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('tro.title')), sub = h('p', { class: 'st-sub' });
  const body = h('div', { class: 'stt-body' });
  const scroller = softTop(h('div', { class: 'stat-scroll' }, body));
  root.append(back, title, sub, scroller);

  let data = null, loading = false, failed = false, timer = 0, ticket = 0;
  let above = null, cols = [[], []];   // what takes the focus: { el, run } above the lists (or the button of an empty page), and the rows of each
  let at = twoStart();
  const kept = keeper(() => state.trophyVer);

  async function load(mode) {
    const my = ++ticket, asked = kept.mark(), had = data;
    loading = !data; failed = false;
    if (loading) { at = twoStart(); render(); }
    let d = null, err = false;
    try { d = await api.trophiesOverview(tlang(), mode); } catch (e) { console.error(e); err = true; }
    if (my !== ticket) return;   // a newer load started: its answer wins
    if (d) { data = d; kept.put(asked, d); }
    failed = err && !data;   // a refresh that fails keeps the overview already shown
    loading = false;
    if (!had || (d && !same(had, d))) render(!had || mode === 'rescan', !!had);
    if (mode === 'rescan' && (err || !d.scanning)) toast(t(err ? 'tro.loadFail' : 'toast.upToDate'));
  }

  function leave() { set(from ? { overlay: 'settings', settingsPage: 'trophies' } : { overlay: null }); }

  const now = () => (at.above ? above : cols[at.col][at.rows[at.col]]);
  const count = () => ({ above: !!above, cols: cols.map((c) => c.length) });
  /** A row of a list: 0 the games, 1 the last trophies. */
  function reg(col, key, el, run) {
    const row = cols[col].length, here = () => { at = { above: false, col, rows: at.rows.map((r, i) => (i === col ? row : r)) }; paint(false); };
    el.addEventListener('pointerenter', here);
    el.addEventListener('click', () => { here(); run(); });
    cols[col].push({ key, el, run });
    return el;
  }
  function onTop(el, run) {
    el.addEventListener('pointerenter', () => { at = { ...at, above: true }; paint(false); });
    above = { el, run };
    return el;
  }
  function nothing(title, hint, label, run) {
    const e = emptyState({ title, hint, acts: [{ label, run }] });
    onTop(e.btns[0], run);
    return e.el;
  }

  function recentRow(r) {
    return reg(1, r.gameId + ' ' + r.name, h('button', { class: 'tro-r ringable', type: 'button' }, trophyIcon({ ...r, unlocked: true, hidden: false }, 'sm'),
      h('span', { class: 'tro-rb' }, h('b', null, r.name), h('span', null, r.game + '  ·  ' + dayOf(r.at, 'short')), h('span', { class: 'trar' }, h('em', null, rarityText(r))))),
    () => openGameTrophies(r.gameId, { focus: r.name, from: 'trophies' }));
  }

  function gameRow(g) {
    return reg(0, g.gameId, h('button', { class: 'stt-game ringable', type: 'button' }, gameIcon(gameById(g.gameId), g.gameId),
      h('span', { class: 'stt-gn' }, g.title), h('span', { class: 'stt-gv tro-gv' }, g.platinum ? cup('platinum') : null, lineText(g))),
    () => openGameTrophies(g.gameId, { from: 'trophies' }));
  }

  const part = (head, cls, rows) => h('section', { class: 'stt-col stt-sec' }, h('h2', null, t(head)), rows.length ? h('div', { class: cls }, rows) : h('p', { class: 'stt-none' }, t('tro.none')));
  const content = (d) => h('div', { class: 'stt-cols' }, part('tro.byGame', 'stt-games', d.games.map(gameRow)), part('tro.recent', 'tro-recent', d.recent.slice(0, 5).map(recentRow)));

  let asked = false;   // the accounts were opened from here: Back returns to the button
  const toAccounts = () => { asked = true; settingsFrom('store-steam'); };
  /** Steam shows no lists without a sign-in any more: the way to it, above what Hex already knows. */
  const gone = () => h('div', { class: 'tro-gone' }, h('p', null, t('tro.gone')), onTop(h('button', { class: 'cbtn ringable stt-retry', type: 'button', onclick: toAccounts }, t('tro.openAccounts')), toAccounts));

  /** "235 трофеев · 1 платина", and how far a scan is. */
  const totals = (d) => [numbered('u.trophy', d.earned), d.platinums ? numbered('u.platinum', d.platinums) : '', d.scanning ? t('tro.scan', { d: d.scanDone, n: d.scanTotal }) : ''].filter(Boolean).join(' · ');

  /** `hold`: the numbers changed under the reader, who stays on the same game. */
  function render(animate = false, hold = false) {
    const on = hold && !at.above && now();
    title.textContent = t('tro.title');
    const keep = scroller.scrollTop;
    above = null; cols = [[], []]; sub.textContent = ''; body.replaceChildren();
    if (loading && !data) body.append(emptyState({ title: t('store.loading'), wait: true }).el);
    else if (failed || !data) body.append(nothing(t('tro.loadFail'), '', t('cat.retry'), () => load('scan')));
    else if (!data.available) body.append(nothing(t('tro.noAccount'), t('tro.noAccountHint'), t('tro.openAccounts'), toAccounts));
    else if (!data.games.length && !data.scanning) body.append(state.offline ? nothing(t('ap.offline'), '', t('cat.retry'), () => load('rescan')) : nothing(t('tro.none'), t('tro.noneHint'), t('tro.rescan'), () => load('rescan')));
    else {
      sub.textContent = totals(data);
      body.append(...(data.publicGone ? [gone()] : []), content(data));
    }
    const row = on ? cols[at.col].findIndex((x) => x.key === on.key) : -1;
    if (row >= 0) at = { ...at, rows: at.rows.map((r, i) => (i === at.col ? row : r)) };
    paint(false);
    scroller.scrollTop = keep;   // a refresh while scanning keeps the reader where they are
    if (animate) enter([...body.querySelectorAll('.stt-col')], 0);
  }

  // `nav`: a key moved the focus, so bring it into view; a re-render or a hover must not move the page
  function paint(nav) {
    if (above || cols[0].length || cols[1].length) at = twoFit(count(), at);   // still loading: the place is kept
    const cur = now();
    for (const x of [above, ...cols[0], ...cols[1]]) if (x) x.el.classList.toggle('on', x === cur);
    if (nav && cur) reveal(cur.el, undefined, at.above || at.col === 0);
    if (nav && (at.above || !at.rows[at.col])) scroller.scrollTop = 0;
  }

  // the library scan and finished sessions move the numbers: ask the disk again (at most every 1.5 s)
  const refresh = () => { if (timer || state.overlay !== 'trophies') return; timer = setTimeout(() => { timer = 0; if (state.overlay === 'trophies') load('view'); }, 1500); };

  let prev = null;
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'trophies';
      root.hidden = !on;
      if (on && (prev === 'gametro' || (asked || backFromMenu()) && data)) load(asked ? 'scan' : 'view');   // back from a game's list or the accounts: same place, fresh numbers
      else if (on) { data = kept.take(); at = twoStart(); if (data) render(); scroller.scrollTop = 0; load('scan'); }
      if (state.overlay !== 'settings') asked = false;
      if (on) requestAnimationFrame(() => root.classList.add('shown'));
      else root.classList.remove('shown');
      prev = state.overlay;
    } else if ((keys.has('offline') || keys.has('answersAt')) && state.overlay === 'trophies') { if (!state.offline) load('scan'); }
    else if (keys.has('trophyVer')) refresh();
  });

  return {
    command(cmd) {
      switch (cmd) {
        case 'up': case 'down': case 'left': case 'right': case 'pageLeft': case 'pageRight': case 'first': case 'last':
          if (now()) { at = twoStep(count(), at, cmd); paint(true); }
          return true;
        case 'menu': if (cols[0].length) load('rescan'); return true;
        case 'accept': { const x = now(); x && x.run(); return true; }
        case 'back': leave(); return true;
        default: return true;
      }
    },
  };
}
