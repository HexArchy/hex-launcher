// "Games for <child>": the tiles of this library, a press allows a game or takes it back. Saved on the way out, in one piece.
// The age ratings on the covers only help to choose: they come in while the page is open, and what comes in marks nothing by itself.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, SORTS, cmpTitles, titlesLang } from '../state.js';
import { t, steamLang } from '../i18n.js';
import { toast } from '../parts/toast.js';
import { emptyPage } from '../parts/empty.js';
import { refresh } from '../actions.js';
import { openMenu } from '../parts/menu.js';
import { asParent } from '../family.js';
import { letterOf, jump } from '../letters.js';
import { sortTitle } from '../titlekey.js';
import { COLS } from './grid.js';
import { createVGrid } from './vgrid.js';

let job = null;   // { profile, name, rules }
export const openKidGames = (j) => { job = j; set({ overlay: 'kidgames' }); };

export function mountKidGames(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const count = h('div', { role: 'status' }), about = h('div', { class: 'kg-about' });
  const many = h('button', { class: 'cbtn', type: 'button', tabindex: '-1', 'aria-haspopup': 'menu', onclick: () => chooseMany(), onpointerenter: () => focusHead() }, t('kg.choose'));
  const grid = h('div', { class: 'lib-grid', role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': t('lib.title') });
  const scroll = h('div', { class: 'lib-scroll' }, grid);
  root.append(back, title, h('div', { class: 'lib-head' }, h('div', { class: 'lsel-n' }, count, about), h('div', { class: 'ldrops' }, many)), scroll);
  const empty = emptyPage(root, scroll);

  let list = [], picked = new Set(), focus = null, onHead = false, before = '', byMenu = false, saving = false;   // onHead: the button above the grid has the focus
  const vg = createVGrid({ scroll, grid, showSource: false, focusId: () => (onHead ? null : focus), decorate: mark });
  let rated = { board: '', steps: [], ages: {} }, missed = 0, run = 0;   // run: one filling of the page; the next one ends it
  const ids = (g) => [g.id, ...(g.copies || []).map((c) => c.id)];

  function mark(el, g) {
    if (!el.querySelector('.lsel')) el.querySelector('.lface').append(h('span', { class: 'lsel', 'aria-hidden': 'true' }, ico('check')));
    el.classList.toggle('sel', picked.has(g.id));
    el.setAttribute('aria-selected', String(picked.has(g.id)));
    const said = ageText(g.id);
    if ((el.dataset.age || '') === said) return;
    el.dataset.age = said;
    const face = el.querySelector('.lface'), old = face.querySelector('.kg-age');
    if (old) old.remove();
    if (said) face.append(h('span', { class: rated.ages[g.id] ? 'kg-age' : 'kg-age no', 'aria-hidden': 'true' }, said));
    if (el.dataset.desc === undefined) el.dataset.desc = el.getAttribute('aria-description') || '';
    el.setAttribute('aria-description', [el.dataset.desc, said].filter(Boolean).join(', '));
  }
  /** "12+", with who says so when it is not the board of the region; nothing while it is not known. */
  function ageText(id) {
    const a = rated.ages[id];
    return a === undefined ? '' : a ? a.age + '+' + (a.by ? ' ' + a.by : '') : t('kg.noAge');
  }
  const unknown = () => list.filter((g) => !(g.id in rated.ages));
  function paintAges() {
    const n = unknown().length;
    about.textContent = !rated.board || !list.length ? '' : t('kg.ageBy', { board: rated.board }) + (missed ? '  ·  ' + t('kg.ageMissed', { n: missed }) : n ? '  ·  ' + t('kg.ageLoads', { n }) : '');
  }
  function paint() {
    count.textContent = !list.length ? '' : picked.size ? t('kg.n', { n: picked.size }) : t('kg.none');
    many.classList.toggle('focus', onHead);
    vg.paintFocus(onHead ? null : focus);
    vg.redecorate();
  }
  const idx = () => list.findIndex((g) => g.id === focus);
  function focusAt(i) { if (!list.length) return; onHead = false; focus = list[Math.max(0, Math.min(list.length - 1, i))].id; vg.reveal(idx()); paint(); }
  function focusHead() { onHead = true; paint(); }
  const letterAt = (i) => letterOf(sortTitle(list[i].title), cmpTitles, titlesLang()).key;
  function toggle(id) { if (picked.has(id)) picked.delete(id); else picked.add(id); paint(); }
  function every(on) { picked = new Set(on ? list.map((g) => g.id) : []); byMenu = true; paint(); }
  /** Marks what is rated up to `n` and takes the mark from what is rated higher. A game without a rating stays as the parent left it. */
  function markUpTo(n) {
    byMenu = true;
    for (const g of list) { const a = rated.ages[g.id]; if (a) picked[a.age <= n ? 'add' : 'delete'](g.id); }
    paint();
  }
  /** Many games at once. The button says no value: what is ticked is seen on the tiles and in the number. */
  function chooseMany() {
    const steps = Object.values(rated.ages).some(Boolean) ? rated.steps : [];
    openMenu(many, [{ label: t('kg.all'), run: () => every(true) }, { label: t('kg.clear'), run: () => every(false) },
      ...steps.map((n, i) => ({ label: n ? t('kg.upTo', { n }) : t('kg.anyAge'), sep: !i, run: () => markUpTo(n) }))], { title: t('kg.which'), note: steps.length ? t('kg.byAgeNote') : '', align: 'right' });
  }

  /** What is kept comes at once; the rest one by one while the page is open, what is on the screen first. */
  async function fillAges() {
    const mine = ++run, open = () => mine === run && state.overlay === 'kidgames', failed = new Set();
    const ask = async (which, fetch) => { const r = await api.familyAges(which, steamLang(), fetch); if (open()) { rated = { ...r, ages: { ...rated.ages, ...r.ages } }; paintAges(); vg.redecorate(); } };
    let row = 0;   // failures in a row
    try {
      await ask(list.map((g) => g.id), false);
      if (!open()) return;
      while (open() && row < 3) {
        if (document.hidden) { await new Promise((r) => setTimeout(r, 5000)); continue; }   // nobody is looking
        const rest = unknown().filter((g) => !failed.has(g.id)), g = rest.find((x) => vg.has(x.id)) || rest[0];
        if (!g) break;
        try { await ask([g.id], true); row = 0; } catch (e) { if (/family:/.test(String(e))) throw e; failed.add(g.id); row++; continue; }
        // a game is running, or the library is asking Steam itself: its answers are kept in the same place
        if (open() && !(g.id in rated.ages)) { await new Promise((r) => setTimeout(r, 5000)); if (open()) await ask(unknown().map((x) => x.id), false); }
      }
    } catch (e) { console.warn('ages', e); }   // the parent's time on this page is over: nothing more is asked
    if (open()) { missed = unknown().length; paintAges(); }
  }

  function open() {
    const own = new Set(job.rules.games);
    const allowed = (g) => ids(g).some((id) => own.has(id));
    // what this parent hid is not shown to pick from, unless it is allowed already; an add-on's games start only through the add-on
    list = state.games.filter((g) => !g.addon && (allowed(g) || (g.installed && !g.hidden))).sort((a, b) => allowed(b) - allowed(a) || SORTS.name(a, b));
    picked = new Set(list.filter(allowed).map((g) => g.id));
    before = [...picked].sort().join(); byMenu = false; onHead = false; focus = list[0] ? list[0].id : null;
    title.textContent = t('kg.title', { name: job.name });
    empty.show(list.length ? null : { title: t('kg.empty'), hint: t('lib.emptyScanHint'), acts: [{ label: t('set.lib.now'), run: async () => { await refresh(); if (state.overlay === 'kidgames') open(); } }] });
    many.hidden = !list.length;
    rated = { board: '', steps: [], ages: {} }; missed = 0;
    paintAges();
    vg.setList(list, { top: true });
    paint();
    if (list.length) fillAges();
  }

  async function leave() {
    if (saving) return;
    if (before === [...picked].sort().join()) { close(); return; }
    // many games at one press: the parent sees the number once more
    if (byMenu) openMenu(null, [{ label: t('kg.save'), run: save }, { label: t('kg.drop'), run: close }], { title: picked.size ? t('kg.ask', { n: picked.size }) : t('kg.askNone') });
    else save();
  }
  const close = () => set({ overlay: 'settings', overlayAt: { page: 'profile', key: 'games' } });
  async function save() {
    saving = byMenu = true;   // not saved, by a refused PIN or a failure: the choice stays, and the next Back offers to leave without it
    const seen = new Set(list.flatMap(ids));
    const games = [...picked, ...job.rules.games.filter((id) => !seen.has(id))];   // allowed games this library does not have now stay allowed
    try {
      const f = await asParent(() => api.familyChildSet(job.profile, { ...job.rules, games }));
      if (f) { set({ family: f }); toast(t('kg.saved')); close(); }
    } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    saving = false;
  }

  grid.addEventListener('click', (e) => { const c = e.target.closest('.lcell'); if (c) { onHead = false; focus = c.dataset.id; toggle(focus); } });
  grid.addEventListener('pointerover', (e) => { const c = e.target.closest('.lcell'); if (c && state.input === 'mouse' && (c.dataset.id !== focus || onHead)) { onHead = false; focus = c.dataset.id; paint(); } });

  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'kidgames';
    root.hidden = !on;
    if (on && job) { open(); requestAnimationFrame(() => root.classList.add('shown')); } else root.classList.remove('shown');
  });

  return {
    command(cmd) {
      const i = idx();
      if (cmd === 'back') { leave(); return true; }
      if (empty.command(cmd)) return true;
      if (onHead) {
        if (cmd === 'down') focusAt(i < 0 ? 0 : i);
        else if (cmd === 'accept') many.click();
        return true;
      }
      if (cmd === 'left') focusAt(i - 1);
      else if (cmd === 'right') focusAt(i + 1);
      else if (cmd === 'down') focusAt(i + COLS);
      else if (cmd === 'up') { if (i >= COLS) focusAt(i - COLS); else if (list.length) focusHead(); }
      else if (cmd === 'first') focusAt(0);
      else if (cmd === 'last') focusAt(list.length - 1);
      else if (cmd === 'pageLeft' || cmd === 'pageRight') focusAt(jump(list.length, Math.max(0, i), cmd === 'pageLeft' ? -1 : 1, letterAt));   // from letter to letter, as in the library by name
      else if ((cmd === 'accept' || cmd === 'mark') && list[i]) toggle(focus);
      return true;
    },
  };
}
