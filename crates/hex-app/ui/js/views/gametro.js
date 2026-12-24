// One game's trophies (overlay): a list with categories (all / earned / not earned), rarity tier filters and a sort.
// Opened from the game page and from the trophies overview. LB / RB switch the category, Enter shows a full description.
import { h, ico, enter } from '../dom.js';
import { state, set, subscribe, isChild } from '../state.js';
import { t, locale } from '../i18n.js';
import { TIERS, tierName, gradeName, pinsOf, pinnedOf, togglePinned, cup, lineText, trophyIcon, trophyName, rarityText, platinumBadge, trophiesOf } from '../trophies.js';
import { openMenu } from '../parts/menu.js';
import { openTrophyHelp } from '../gamehelp.js';
import { reveal } from '../nav.js';
import { beside } from '../sections.js';

const CATS = ['all', 'earned', 'locked'];
const SORTS = ['default', 'rare', 'common', 'name'];

let ctx = { id: null, focus: null, from: null };
/** Open the list of `id`'s trophies; `focus` = a trophy id or name to start on, `from` = 'trophies' when the overview opened it. */
export function openGameTrophies(id, { focus = null, from = null } = {}) {
  ctx = { id, focus, from };
  set({ overlay: 'gametro' });
}

const when = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' });

export function mountGameTrophies(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const tools = h('div', { class: 'stt-tabs gtro-tools', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = h('div', { class: 'stat-scroll gtro-scroll' }, body);
  root.append(back, title, tools, scroller);

  let data = null, pins = [], failed = false, my = 0;
  let cat = 'all', tier = null, sort = 'default';
  let zone = 'list', ti = 0, ri = 0;
  let tbtns = [], rows = [];   // focusable: the row of categories / the trophy rows (or the one empty-state action)

  function leave() {
    if (ctx.from === 'trophies') set({ overlay: 'trophies' });
    else set({ overlay: null });
  }

  async function load() {
    const k = ++my;
    data = null; failed = false;
    render();
    let r = null;
    let p = [];
    try { [r, p] = await Promise.all([trophiesOf(ctx.id), pinsOf(ctx.id)]); } catch { failed = true; }
    if (k !== my) return;
    data = r; pins = p; failed = failed || !r;
    if (data && ctx.focus != null) {
      const x = data.items.find((y) => y.id === ctx.focus || (y.name && y.name === ctx.focus));
      if (x) { cat = 'all'; tier = null; }
    }
    render(true);
    if (data && ctx.focus != null) {
      const i = shown().findIndex((y) => y.id === ctx.focus || (y.name && y.name === ctx.focus));
      if (i >= 0) { zone = 'list'; ri = i; paint(true); }
      ctx.focus = null;
    }
  }

  const matches = (x) => (cat === 'all' || (cat === 'earned') === !!x.unlocked) && (!tier || x.tier === tier);
  function shown() {
    if (!data) return [];
    const list = data.items.filter(matches);
    const nameOf = (x) => (x.name || '￿').toLocaleLowerCase(locale());
    const rar = (x) => (x.graded ? TIERS.indexOf(x.tier) : x.rarity == null ? 101 : x.rarity);
    if (sort === 'rare') list.sort((a, b) => rar(a) - rar(b));
    else if (sort === 'common') list.sort((a, b) => rar(b) - rar(a));
    else if (sort === 'name') list.sort((a, b) => nameOf(a).localeCompare(nameOf(b), locale()));
    // 'default': the backend's order (earned, latest first, then the locked ones). The pinned ones stand before all, in every order
    const top = pinnedOf(data, pins).filter((x) => list.includes(x));
    return top.length ? [...top, ...list.filter((x) => !top.includes(x))] : list;
  }

  const tool = (el, run) => { const i = tbtns.length; el.addEventListener('pointerenter', () => { zone = 'tools'; ti = i; paint(false); }); tbtns.push({ el, run }); return el; };
  const rowReg = (el, run) => { const i = rows.length; el.addEventListener('pointerenter', () => { zone = 'list'; ri = i; paint(false); }); rows.push({ el, run }); return el; };

  /** The row moves; the focus goes with it. */
  async function togglePin(x) {
    const id = ctx.id, next = await togglePinned(id, data, pins, x);
    if (id !== ctx.id || !data) return;
    pins = next;
    const i = shown().findIndex((y) => y.id === x.id);
    if (i >= 0) ri = i;
    render(); paint(true);
  }
  let places = {};   // category -> the row one was on
  function setCat(k) { places[cat] = ri; cat = k; ri = places[k] || 0; render(); }
  function setTier(k) { tier = tier === k ? null : k; ri = 0; places = {}; render(); }
  function openSort(anchor) {
    openMenu(anchor, SORTS.map((k) => ({ label: t('gtro.sort.' + k), check: k === sort, run: () => { sort = k; ri = 0; places = {}; render(); } })), { title: t('gtro.sortTitle') });
  }

  function drawTools() {
    tools.replaceChildren();
    tbtns = [];
    if (!data || !data.total) return;
    const n = { all: data.items.length, earned: data.unlocked, locked: data.items.length - data.unlocked };
    for (const k of CATS) {
      const b = h('button', { class: 'stt-tab' + (k === cat ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(k === cat), onclick: () => setCat(k) },
        t('gtro.' + k), h('i', { class: 'gtro-n' }, String(n[k])));
      tools.append(tool(b, () => setCat(k)));
    }
    tools.append(h('i', { class: 'gtro-gap' }));
    for (const k of TIERS) {
      const all = data.items.filter((x) => x.tier === k);
      if (!all.length) continue;
      const got = all.filter((x) => x.unlocked).length;
      const label = t('gtro.tierCount', { t: (data.items[0].graded ? gradeName : tierName)(k), u: got, n: all.length });
      const b = h('button', { class: 'stt-tab gtro-tier' + (k === tier ? ' active' : ''), type: 'button', 'aria-pressed': String(k === tier), 'aria-label': label, title: label, onclick: () => setTier(k) },
        cup(k), h('span', null, got + '/' + all.length));
      tools.append(tool(b, () => setTier(k)));
    }
    const s = h('button', { class: 'stt-tab gtro-sort', type: 'button', onclick: (e) => openSort(e.currentTarget) }, t('gtro.sort.' + sort), ico('chevron', 'down'));
    tools.append(tool(s, () => openSort(s)));
    fitTools.disconnect();
    fitTools.observe(s);   // also when the text size changes
  }
  /** One line is too short for all of them: the cups and the order go under the categories. */
  const fitTools = new ResizeObserver(() => {
    root.classList.remove('two');
    root.classList.toggle('two', tools.scrollWidth > tools.clientWidth + 1);
  });

  function trophyRow(x) {
    const secret = x.hidden && !x.unlocked;
    const sub = x.unlocked ? (x.at ? t('tro.at', { date: when(x.at) }) : '') : t(pins.includes(x.id) ? 'tro.pinned' : 'tro.locked');
    const desc = secret ? t('tro.hiddenHint') : x.desc || '';
    const b = h('button', { class: 'gtro-r ringable' + (x.unlocked ? '' : ' locked') + (secret ? ' secret' : ''), type: 'button' },
      trophyIcon(x),
      h('span', { class: 'gtro-rb' }, h('b', null, trophyName(x)), desc ? h('span', { class: 'gtro-d' }, desc) : null,
        h('span', { class: 'gtro-m' }, h('span', { class: 'trar' }, cup(x.tier), h('em', null, rarityText(x))), sub ? h('span', { class: 'gtro-at' }, sub) : null)));
    // earned, or nobody may know yet what it is: the row only shows its whole text. A child has no way to the open web
    const pinned = pins.includes(x.id), known = !secret && !!x.name;
    const pin = { label: t(pinned ? 'tro.unpin' : 'tro.pin'), run: () => togglePin(x) };
    const run = () => (x.unlocked || !(known || pinned) ? b.classList.toggle('open') : openTrophyHelp(ctx.id, x, b, { pin, web: known && !isChild() }));
    b.addEventListener('click', () => { ri = rows.findIndex((r) => r.el === b); zone = 'list'; run(); paint(false); });
    return rowReg(b, run);
  }

  function render(animate = false) {
    const g = state.games.find((x) => x.id === ctx.id);
    title.textContent = g ? t('gtro.title', { g: g.title }) : t('tro.title');
    rows = [];
    body.replaceChildren();
    drawTools();
    if (!data && !failed) body.append(h('p', { class: 'stt-none big' }, t('store.loading')));
    else if (failed || !data.total) {
      body.append(h('p', { class: 'stt-none big' }, t(failed ? 'tro.loadFail' : 'tro.none')));
      if (failed) { const b = h('button', { class: 'cbtn ringable stt-retry', type: 'button', onclick: () => load() }, t('cat.retry')); body.append(rowReg(b, () => load())); }
    } else {
      const bar = h('span', { class: 'tbar' }, h('i', { style: `width:${Math.max(data.unlocked ? 3 : 0, data.percent)}%` }));
      body.append(h('div', { class: 'gtro-sum' }, data.platinum ? platinumBadge() : h('span', { class: 'tsum-top' }, cup('common', 'big'), h('b', null, lineText(data))),
        h('span', { class: 'stt-l' }, t('tro.summary', { u: data.unlocked, n: data.total })), bar));
      const list = shown();
      if (list.length) body.append(h('div', { class: 'gtro-list' }, list.map(trophyRow)));
      else {
        body.append(h('p', { class: 'stt-none big' }, t('gtro.empty')));
        const reset = () => { cat = 'all'; tier = null; ri = 0; render(); };
        body.append(rowReg(h('button', { class: 'cbtn ringable stt-retry', type: 'button', onclick: reset }, t('gtro.showAll')), reset));
      }
    }
    if (zone === 'list' && !rows.length && tbtns.length) zone = 'tools';
    ti = Math.max(0, Math.min(ti, tbtns.length - 1));
    ri = Math.max(0, Math.min(ri, rows.length - 1));
    paint(false);
    if (animate) enter([body], 0);
  }

  // `nav`: a key moved the focus, so bring it into view; a re-render or a hover must not move the page
  function paint(nav) {
    tbtns.forEach((x, i) => x.el.classList.toggle('on', zone === 'tools' && i === ti));
    rows.forEach((x, i) => x.el.classList.toggle('on', zone === 'list' && i === ri));
    if (!nav) return;
    if (zone === 'tools' || ri === 0) scroller.scrollTop = 0;
    else if (rows[ri]) reveal(rows[ri].el);
  }

  let prev = null;
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'gametro';
      if (on && prev !== 'gametro') {
        root.hidden = false;
        cat = 'all'; tier = null; sort = 'default'; zone = 'list'; ti = 0; ri = 0; places = {}; scroller.scrollTop = 0;
        load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else if (!on) { root.hidden = true; root.classList.remove('shown'); }
      prev = state.overlay;
    } else if (keys.has('trophyVer') && state.overlay === 'gametro' && data) {
      const id = ctx.id;
      Promise.all([trophiesOf(id), pinsOf(id)]).then(([r, p]) => { if (r && state.overlay === 'gametro' && ctx.id === id) { data = r; pins = p; render(); } });
    }
  });

  // the list is a grid of two columns (one for the single empty-state action)
  const cols = () => (rows.length && rows[0].el.classList.contains('gtro-r') ? 2 : 1);
  const step = (d) => { const k = beside(CATS, cat, d); if (k) { setCat(k); if (rows.length) zone = 'list'; paint(true); } };

  return {
    command(cmd) {
      const ri0 = ri;
      switch (cmd) {
        case 'left':
          if (zone === 'tools') { if (ti > 0) ti--; } else if (ri % cols() > 0) ri--;
          paint(true); return true;
        case 'right':
          if (zone === 'tools') { if (ti < tbtns.length - 1) ti++; } else if (ri % cols() < cols() - 1 && ri < rows.length - 1) ri++;
          paint(true); return true;
        case 'up':
          if (zone === 'list' && ri >= cols()) ri -= cols();
          else if (zone === 'list' && tbtns.length) zone = 'tools';
          paint(true); return true;
        case 'down':
          if (zone === 'tools') { if (rows.length) { zone = 'list'; ri = 0; } }
          else if (ri + cols() < rows.length) ri += cols();
          else if (Math.floor(ri / cols()) < Math.floor((rows.length - 1) / cols())) ri = rows.length - 1;   // a short last line
          paint(true); return true;
        case 'first': zone = rows.length ? 'list' : 'tools'; ri = 0; paint(true); return true;
        case 'last': if (rows.length) { zone = 'list'; ri = rows.length - 1; } paint(true); return true;
        case 'pageLeft': if (zone === 'list') { ri = Math.max(ri % cols(), ri - 5 * cols()); paint(true); } return true;
        case 'pageRight': if (zone === 'list') { while (ri + cols() < rows.length && ri < ri0 + 5 * cols()) ri += cols(); paint(true); } return true;
        case 'prevTab': if (data && data.total) step(-1); return true;
        case 'nextTab': if (data && data.total) step(1); return true;
        case 'accept': { const x = zone === 'tools' ? tbtns[ti] : rows[ri]; x && x.run(); return true; }
        case 'back': case 'settings': leave(); return true;
        default: return true;
      }
    },
  };
}
