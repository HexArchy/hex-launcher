// One game's trophies (overlay): a list with categories (all / earned / not earned) and a sort.
// Opened from the game page and from the trophies overview. LB / RB switch the category. Every row shows all there is to know; only one that
// is still to earn opens something, its menu (pin, search for help; what a hidden one is, only when asked).
import { h, ico, enter, softTop } from '../dom.js';
import { api } from '../ipc.js';
import { toast } from '../parts/toast.js';
import { state, set, subscribe, isChild, backFromMenu } from '../state.js';
import { t, locale } from '../i18n.js';
import { TIERS, pinsOf, pinnedOf, togglePinned, lineText, trophyIcon, trophyName, rarityText, platinumBadge, trophiesOf, forgetTrophies, dayOf, tlang } from '../trophies.js';
import { openMenu } from '../parts/menu.js';
import { emptyState } from '../parts/empty.js';
import { openTrophyHelp } from '../gamehelp.js';
import { reveal } from '../nav.js';
import { beside } from '../sections.js';

const CATS = ['all', 'earned', 'locked'];
const SORTS = ['default', 'rare', 'common', 'name'];
/** The categories of a list: none while they would all show the same (nothing earned yet, or everything). */
export const catsOf = (items) => (items.some((x) => x.unlocked) && items.some((x) => !x.unlocked) ? CATS : []);

let ctx = { id: null, focus: null, from: null };
/** Open the list of `id`'s trophies; `focus` = a trophy id or name to start on, `from` = 'trophies' when the overview opened it. */
export function openGameTrophies(id, { focus = null, from = null } = {}) {
  ctx = { id, focus, from };
  set({ overlay: 'gametro' });
}

export function mountGameTrophies(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('tro.title')), sub = h('p', { class: 'st-sub' });
  const tools = h('div', { class: 'stt-tabs gtro-tools', role: 'tablist' });
  const body = h('div', { class: 'stt-body' });
  const scroller = softTop(h('div', { class: 'stat-scroll gtro-scroll' }, body));
  root.append(back, title, sub, tools, scroller);

  let data = null, pins = [], loading = false, failed = false, my = 0;
  let cat = 'all', sort = 'default';
  let zone = 'list', ti = 0, ri = 0;
  let told = new Map();   // the hidden trophies the player asked about, until the screen is left
  let tbtns = [], rows = [];   // focusable: the row of categories / the trophy rows (or the one empty-state action)

  function leave() {
    if (ctx.from === 'trophies') set({ overlay: 'trophies' });
    else set({ overlay: null });
  }

  async function load() {
    const k = ++my;
    data = null; failed = false; loading = true;
    render();
    let r = null;
    let p = [];
    try { [r, p] = await Promise.all([trophiesOf(ctx.id), pinsOf(ctx.id)]); } catch { failed = true; }
    if (k !== my) return;
    loading = false; data = r; pins = p; failed = failed || (!r && state.offline);   // no answer while online means "none known", and asking again would not change it
    if (data && ctx.focus != null) {
      const x = data.items.find((y) => y.id === ctx.focus || (y.name && y.name === ctx.focus));
      if (x) cat = 'all';
    }
    render(true);
    if (data && ctx.focus != null) {
      const i = shown().findIndex((y) => y.id === ctx.focus || (y.name && y.name === ctx.focus));
      if (i >= 0) { zone = 'list'; ri = i; paint(true); }
      ctx.focus = null;
    }
  }

  const has = () => !!data && data.items.length > 0, cats = () => (has() ? catsOf(data.items) : []);
  const matches = (x) => cat === 'all' || (cat === 'earned') === !!x.unlocked;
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
  /** What a hidden trophy is: asked for one at a time. */
  async function tell(x) {
    const id = ctx.id;
    let r = null;
    try { r = await api.showTrophy(id, x.id, tlang()); } catch (e) { console.error(e); }
    if (id !== ctx.id || !data || state.overlay !== 'gametro') return;
    if (!r) { toast(t('tro.loadFail')); return; }
    told.set(x.id, r);
    render(); paint(true);
  }
  let places = {};   // category -> the row one was on
  function setCat(k) { if (k === cat) return; places[cat] = ri; cat = k; ti = CATS.indexOf(k); ri = places[k] || 0; render(); }
  function openSort(anchor) {
    openMenu(anchor, SORTS.map((k) => ({ label: t('gtro.sort.' + k), check: k === sort, run: () => { sort = k; ri = 0; places = {}; render(); } })), { title: t('gtro.sortTitle') });
  }

  function drawTools() {
    tools.replaceChildren();
    tbtns = [];
    if (!has()) return;
    const got = data.items.filter((x) => x.unlocked).length, n = { all: data.items.length, earned: got, locked: data.items.length - got };
    for (const k of cats()) {
      const b = h('button', { class: 'stt-tab' + (k === cat ? ' active' : ''), type: 'button', role: 'tab', 'aria-selected': String(k === cat), onclick: () => setCat(k) },
        t('gtro.' + k), h('i', { class: 'gtro-n' }, String(n[k])));
      tools.append(tool(b, () => setCat(k)));
    }
    tools.setAttribute('role', cats().length ? 'tablist' : 'group');
    // nothing to choose from: how far one is stands in the place of the categories
    if (!cats().length) tools.append(h('div', { class: 'gtro-all' }, data.platinum ? [platinumBadge(), h('span', null, data.unlocked + '/' + data.total)] : h('b', null, lineText(data))));
    tools.append(h('i', { class: 'gtro-gap' }));
    const s = h('button', { class: 'stt-tab gtro-sort', type: 'button', onclick: (e) => openSort(e.currentTarget) }, t('gtro.sort.' + sort), ico('chevron', 'down'));
    tools.append(tool(s, () => openSort(s)));
  }

  function trophyRow(one) {
    const hid = one.hidden && !one.unlocked, said = hid && told.get(one.id), x = said ? { ...one, ...said, hidden: false } : one;
    const secret = hid && !said, pinned = !x.unlocked && pins.includes(x.id), known = !secret && !!x.name;
    const sub = x.unlocked ? (x.at ? dayOf(x.at) : '') : pinned ? t('tro.pinned') : '';
    const desc = secret ? t(x.canShow ? 'tro.showHint' : 'tro.hiddenHint') : x.desc || '';
    const web = known && !isChild();   // a child has no way to the open web
    // a hidden one is not pinned, also when it was shown: its name would stand on the game page and on other PCs
    const acts = [...(secret && x.canShow ? [{ label: t('tro.show'), run: () => tell(x) }] : []), ...(pinned || (known && !hid) ? [{ label: t(pinned ? 'tro.unpin' : 'tro.pin'), run: () => togglePin(x) }] : [])];
    // earned, or nobody can say yet what it is: a row to read, as in Settings
    const opens = !x.unlocked && (web || acts.length > 0);
    const b = h('button', { class: 'gtro-r ringable' + (x.unlocked ? '' : ' locked') + (secret ? ' secret' : ''), type: 'button', 'data-kind': opens ? null : 'item', 'aria-description': x.unlocked ? null : t('tro.locked') },
      trophyIcon(x),
      h('span', { class: 'gtro-rb' }, h('b', null, trophyName(x)), desc ? h('span', { class: 'gtro-d' }, desc) : null,
        h('span', { class: 'gtro-m' }, h('span', { class: 'trar' }, h('em', null, rarityText(x))), sub ? h('span', { class: 'gtro-at' }, sub) : null)));
    if (!opens) return rowReg(b, null);
    const run = () => openTrophyHelp(ctx.id, x, b, { acts, web });
    b.addEventListener('click', () => { ri = rows.findIndex((r) => r.el === b); zone = 'list'; run(); paint(false); });
    return rowReg(b, run);
  }

  function nothing(title, label, run) {
    const e = emptyState({ title, acts: [{ label, run }] });
    rowReg(e.btns[0], run);
    return e.el;
  }

  function render(animate = false) {
    const g = state.games.find((x) => x.id === ctx.id);
    sub.textContent = g ? g.title : '';
    rows = [];
    body.replaceChildren();
    if (!cats().includes(cat)) cat = 'all';
    drawTools();
    if (loading) body.append(emptyState({ title: t('store.loading'), wait: true }).el);
    else if (failed) body.append(nothing(t('tro.loadFail'), t('cat.retry'), () => { forgetTrophies(ctx.id); load(); }));   // the empty answer is remembered
    else if (!has()) body.append(nothing(t('tro.none'), t('set.back'), leave));
    else {
      if (cats().length) body.append(h('div', { class: 'gtro-sum' }, h('b', null, lineText(data)), h('span', { class: 'tbar' }, h('i', { style: `width:${Math.max(3, data.percent)}%` }))));
      body.append(h('div', { class: 'gtro-list' }, shown().map(trophyRow)));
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
      if (on && data && backFromMenu()) { root.hidden = false; render(); requestAnimationFrame(() => root.classList.add('shown')); }   // the same place
      else if (on && prev !== 'gametro') {
        root.hidden = false;
        cat = 'all'; sort = 'default'; zone = 'list'; ti = 0; ri = 0; places = {}; told = new Map(); scroller.scrollTop = 0;
        load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else if (!on) { root.hidden = true; root.classList.remove('shown'); }
      prev = state.overlay;
    } else if (keys.has('trophyVer') && state.overlay === 'gametro' && data) {
      const id = ctx.id;
      Promise.all([trophiesOf(id), pinsOf(id)]).then(([r, p]) => { if (r && state.overlay === 'gametro' && ctx.id === id) { data = r; pins = p; render(); } });
    }
  });

  /** Left / right among the tools: a category opens when one comes to it, as in Statistics; the order waits for OK. */
  function toolStep(d) {
    ti = Math.max(0, Math.min(tbtns.length - 1, ti + d));
    const k = cats()[ti];
    if (k) setCat(k);
  }
  // the list is a grid of two columns (one for the single empty-state action)
  const cols = () => (rows.length && rows[0].el.classList.contains('gtro-r') ? 2 : 1);
  const step = (d) => { const k = beside(cats(), cat, d); if (k) { setCat(k); if (rows.length) zone = 'list'; paint(true); } };

  return {
    command(cmd) {
      const ri0 = ri;
      switch (cmd) {
        case 'left':
          if (zone === 'tools') toolStep(-1); else if (ri % cols() > 0) ri--;
          paint(true); return true;
        case 'right':
          if (zone === 'tools') toolStep(1); else if (ri % cols() < cols() - 1 && ri < rows.length - 1) ri++;
          paint(true); return true;
        case 'up':
          if (zone === 'list' && ri >= cols()) ri -= cols();
          else if (zone === 'list' && tbtns.length) { zone = 'tools'; ti = Math.max(0, cats().indexOf(cat)); }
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
        case 'prevTab': step(-1); return true;
        case 'nextTab': step(1); return true;
        case 'accept': {
          if (zone === 'tools' && cats()[ti] === cat) { zone = 'list'; ri = 0; paint(true); return true; }   // the open category: into it
          const x = zone === 'tools' ? tbtns[ti] : rows[ri];
          if (x && x.run) x.run();
          return true;
        }
        case 'back': leave(); return true;
        default: return true;
      }
    },
  };
}
