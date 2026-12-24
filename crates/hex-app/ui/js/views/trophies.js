// Trophies overview (overlay): totals per rarity tier, recent unlocks, games by completion. Reached from Settings and from the library tile of Home.
// Enter opens a game's trophy list (gametro.js). Trophies are Steam achievements of the signed-in account (see js/trophies.js).
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { toast } from '../parts/toast.js';
import { t, locale } from '../i18n.js';
import { TIERS, tierName, tlang, cup, lineText, trophyIcon, rarityText } from '../trophies.js';
import { reveal } from '../nav.js';
import { openGameTrophies } from './gametro.js';

let from = 'settings';   // where the screen was opened from: 'settings' | null (Home)
export const openTrophies = (origin = null) => { from = origin; set({ overlay: 'trophies' }); };

const when = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' });

export function mountTrophies(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('tro.title'));
  const tools = h('div', { class: 'stt-tabs tro-tools' });
  const body = h('div', { class: 'stt-body' });
  const scroller = h('div', { class: 'stat-scroll' }, body);
  root.append(back, title, tools, scroller);

  let data = null, loading = false, failed = false, timer = 0, ticket = 0;
  let fi = 0;
  let items = [];   // focusable rows: [{ el, run }]

  async function load(mode) {
    const my = ++ticket;
    loading = !data; failed = false;
    if (loading) render();
    let d = null, err = false;
    try { d = await api.trophiesOverview(tlang(), mode); } catch (e) { console.error(e); err = true; }
    if (my !== ticket) return;   // a newer load started: its answer wins
    if (d) data = d;
    failed = err && !data;   // a refresh that fails keeps the overview already shown
    loading = false;
    render(mode !== 'view');
    if (mode === 'rescan' && (err || !d.scanning)) toast(t(err ? 'tro.loadFail' : 'toast.upToDate'));
  }

  function leave() { set(from ? { overlay: 'settings', settingsPage: 'trophies' } : { overlay: null }); }

  const reg = (el, run) => {
    const i = items.length;
    el.addEventListener('pointerenter', () => { fi = i; paint(false); });
    items.push({ el, run });
    return el;
  };
  const action = (label, run, cls = '') => reg(h('button', { class: 'cbtn ringable stt-retry ' + cls, type: 'button', onclick: run }, label), run);

  const tile = (tier, n) => h('div', { class: 'stt-tile tro-tile' }, h('span', { class: 'tro-th' }, cup(tier, 'big'), h('b', { class: 'stt-big' }, String(n))), h('span', { class: 'stt-l' }, tierName(tier)));
  const plain = (big, label) => h('div', { class: 'stt-tile' }, h('span', { class: 'stt-l' }, label), h('b', { class: 'stt-big' }, String(big)));

  function recentRow(r) {
    const open = () => openGameTrophies(r.gameId, { focus: r.name, from: 'trophies' });
    const b = h('button', { class: 'tro-r ringable', type: 'button', onclick: () => { fi = items.findIndex((x) => x.el === b); open(); } },
      trophyIcon({ ...r, unlocked: true, hidden: false }, 'sm'),
      h('span', { class: 'tro-rb' }, h('b', null, r.name), h('span', null, r.game + '  ·  ' + when(r.at)), h('span', { class: 'trar' }, cup(r.tier), h('em', null, rarityText(r)))));
    return reg(b, open);
  }

  function gameRow(g) {
    const open = () => openGameTrophies(g.gameId, { from: 'trophies' });
    const b = h('button', { class: 'stt-game ringable', type: 'button', onclick: () => { fi = items.findIndex((x) => x.el === b); open(); } },
      h('span', { class: 'stt-gn' }, g.title), h('span', { class: 'stt-gv tro-gv' }, g.platinum ? cup('platinum') : null, lineText(g)),
      h('span', { class: 'stt-bar' }, h('i', { style: `width:${Math.max(g.unlocked ? 3 : 0, g.percent)}%` })));
    return reg(b, open);
  }

  function content(d) {
    const left = h('div', { class: 'stt-col' },
      h('section', { class: 'stt-sec' }, h('h2', null, t('tro.byTier')), h('div', { class: 'stt-tiles tro-tiles' }, TIERS.map((k) => tile(k, d.totals[k])))),
      h('section', { class: 'stt-sec' }, h('h2', null, t('tro.recent')),
        d.recent.length ? h('div', { class: 'tro-recent' }, d.recent.slice(0, 5).map(recentRow)) : h('p', { class: 'stt-none' }, t('tro.none'))));
    const right = h('div', { class: 'stt-col' },
      h('section', { class: 'stt-sec' }, h('h2', null, t('tro.total')), h('div', { class: 'stt-tiles' }, plain(d.earned, t('tro.earned')), plain(d.platinums, t('tro.platinums')))),
      h('section', { class: 'stt-sec' }, h('h2', null, t('tro.byGame')),
        d.games.length ? h('div', { class: 'stt-games' }, d.games.map(gameRow)) : h('p', { class: 'stt-none' }, t('tro.none'))));
    return h('div', { class: 'stt-cols' }, left, right);
  }

  function render(animate = false) {
    title.textContent = t('tro.title');
    const keep = scroller.scrollTop;
    items = []; tools.replaceChildren(); body.replaceChildren();
    if (loading && !data) body.append(h('p', { class: 'stt-none big' }, t('store.loading')));
    else if (failed || !data) { body.append(h('p', { class: 'stt-none big' }, t('tro.loadFail'))); body.append(action(t('cat.retry'), () => load('scan'))); }
    else if (!data.available) {
      body.append(h('p', { class: 'stt-none big' }, t('tro.noAccount')), h('p', { class: 'stt-none flush' }, t('tro.noAccountHint')));
      body.append(action(t('tro.openAccounts'), () => set({ overlay: 'settings', settingsPage: 'accounts' })));
    } else {
      tools.append(action(t('tro.rescan'), () => load('rescan'), 'tro-refresh'));
      if (data.scanning) tools.append(h('span', { class: 'tro-scan' }, t('tro.scan', { d: data.scanDone, n: data.scanTotal })));
      if (!data.games.length && !data.scanning && state.offline) body.append(h('p', { class: 'stt-none big' }, t('ap.offline')));
      else if (!data.games.length && !data.scanning) body.append(h('p', { class: 'stt-none big' }, t('tro.none')), h('p', { class: 'stt-none flush' }, t('tro.noneHint')));
      else body.append(...(data.publicGone ? [h('p', { class: 'stt-none tro-gone' }, t('tro.gone'))] : []), content(data));
    }
    fi = Math.max(0, Math.min(fi, items.length - 1));
    paint(false);
    scroller.scrollTop = keep;   // a refresh while scanning keeps the reader where they are
    if (animate) enter([...body.querySelectorAll('.stt-col')], 0);
  }

  // `nav`: a key moved the focus, so bring it into view; a re-render or a hover must not move the page
  function paint(nav) {
    items.forEach((x, i) => x.el.classList.toggle('on', i === fi));
    const cur = items[fi];
    if (nav && cur) reveal(cur.el);
    if (nav && fi === 0) scroller.scrollTop = 0;
  }

  // the library scan and finished sessions move the numbers: ask the disk again (at most every 1.5 s)
  const refresh = () => { if (timer || state.overlay !== 'trophies') return; timer = setTimeout(() => { timer = 0; if (state.overlay === 'trophies') load('view'); }, 1500); };

  let prev = null;
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'trophies';
      root.hidden = !on;
      if (on && prev === 'gametro') load('view');   // back from a game's list: same place, fresh numbers
      else if (on) { fi = 0; data = null; scroller.scrollTop = 0; load('scan'); }
      if (on) requestAnimationFrame(() => root.classList.add('shown'));
      else root.classList.remove('shown');
      prev = state.overlay;
    } else if (keys.has('offline') && state.overlay === 'trophies') { if (!state.offline) load('scan'); }
    else if (keys.has('trophyVer')) refresh();
  });

  return {
    command(cmd) {
      const n = items.length;
      switch (cmd) {
        case 'up': if (fi > 0) fi--; paint(true); return true;
        case 'down': if (fi < n - 1) fi++; paint(true); return true;
        case 'first': fi = 0; paint(true); return true;
        case 'last': fi = Math.max(0, n - 1); paint(true); return true;
        case 'accept': { const x = items[fi]; x && x.run(); return true; }
        case 'back': case 'settings': leave(); return true;
        default: return true;
      }
    },
  };
}
