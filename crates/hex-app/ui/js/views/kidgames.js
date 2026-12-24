// "Games for <child>": the tiles of this library, a press allows a game or takes it back. Saved on the way out, in one piece.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, SORTS } from '../state.js';
import { t } from '../i18n.js';
import { toast } from '../parts/toast.js';
import { asParent } from '../family.js';
import { COLS } from './grid.js';
import { createVGrid } from './vgrid.js';

let job = null;   // { profile, name, rules }
export const openKidGames = (j) => { job = j; set({ overlay: 'kidgames' }); };

export function mountKidGames(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const count = h('div', { class: 'lsel-n', role: 'status' });
  const all = h('button', { class: 'cbtn', type: 'button', tabindex: '-1', onclick: () => every(true), onpointerenter: () => focusHead(0) }, t('kg.all'));
  const none = h('button', { class: 'cbtn ghost', type: 'button', tabindex: '-1', onclick: () => every(false), onpointerenter: () => focusHead(1) }, t('kg.clear'));
  const head = [all, none];
  const grid = h('div', { class: 'lib-grid', role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': t('lib.title') });
  const empty = h('p', { class: 'kg-empty', hidden: true }, t('kg.empty'));
  const scroll = h('div', { class: 'lib-scroll' }, grid, empty);
  root.append(back, title, h('div', { class: 'lib-head' }, count, h('div', { class: 'ldrops' }, head)), scroll);

  let list = [], picked = new Set(), focus = null, hi = -1, dirty = false, saving = false;   // hi: the button above the grid that has the focus
  const vg = createVGrid({ scroll, grid, showSource: true, focusId: () => (hi < 0 ? focus : null), decorate: mark });
  const ids = (g) => [g.id, ...(g.copies || []).map((c) => c.id)];

  function mark(el, g) {
    if (!el.querySelector('.lsel')) el.querySelector('.lface').append(h('span', { class: 'lsel', 'aria-hidden': 'true' }, ico('check')));
    el.classList.toggle('sel', picked.has(g.id));
    el.setAttribute('aria-selected', String(picked.has(g.id)));
  }
  function paint() {
    count.textContent = picked.size ? t('kg.n', { n: picked.size }) : t('kg.none');
    head.forEach((b, i) => b.classList.toggle('focus', i === hi));
    vg.paintFocus(hi < 0 ? focus : null);
    vg.redecorate();
  }
  const idx = () => list.findIndex((g) => g.id === focus);
  function focusAt(i) { if (!list.length) return; hi = -1; focus = list[Math.max(0, Math.min(list.length - 1, i))].id; vg.reveal(idx()); paint(); }
  function focusHead(i) { hi = i; paint(); }
  function toggle(id) { if (picked.has(id)) picked.delete(id); else picked.add(id); dirty = true; paint(); }
  function every(on) { picked = new Set(on ? list.map((g) => g.id) : []); dirty = true; paint(); }

  function open() {
    const own = new Set(job.rules.games);
    const allowed = (g) => ids(g).some((id) => own.has(id));
    // what this parent hid is not shown to pick from, unless it is allowed already; an add-on's games start only through the add-on
    list = state.games.filter((g) => !g.addon && (allowed(g) || (g.installed && !g.hidden))).sort((a, b) => allowed(b) - allowed(a) || SORTS.name(a, b));
    picked = new Set(list.filter(allowed).map((g) => g.id));
    dirty = false; hi = -1; focus = list[0] ? list[0].id : null;
    title.textContent = t('kg.title', { name: job.name });
    empty.hidden = list.length > 0;
    all.hidden = none.hidden = !list.length;
    vg.setList(list, { top: true });
    paint();
  }

  async function leave() {
    if (saving) return;
    if (dirty) {
      saving = true;
      const seen = new Set(list.flatMap(ids));
      const games = [...picked, ...job.rules.games.filter((id) => !seen.has(id))];   // allowed games this library does not have now stay allowed
      try {
        const f = await asParent(() => api.familyChildSet(job.profile, { ...job.rules, games }));
        if (f) { set({ family: f }); toast(t('kg.saved')); } else toast(t('toast.saveFail'));   // the PIN was not given
      } catch (e) { console.error(e); toast(t('toast.saveFail')); }
      saving = false;
    }
    set({ overlay: 'settings', overlayAt: { page: 'profile', key: 'games' } });
  }

  grid.addEventListener('click', (e) => { const c = e.target.closest('.lcell'); if (c) { hi = -1; focus = c.dataset.id; toggle(focus); } });
  grid.addEventListener('pointerover', (e) => { const c = e.target.closest('.lcell'); if (c && state.input === 'mouse' && (c.dataset.id !== focus || hi >= 0)) { hi = -1; focus = c.dataset.id; paint(); } });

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
      if (hi >= 0) {
        if (cmd === 'left' || cmd === 'right') focusHead(cmd === 'left' ? 0 : 1);
        else if (cmd === 'down') focusAt(i < 0 ? 0 : i);
        else if (cmd === 'accept') head[hi].click();
        return true;
      }
      if (cmd === 'left') focusAt(i - 1);
      else if (cmd === 'right') focusAt(i + 1);
      else if (cmd === 'down') focusAt(i + COLS);
      else if (cmd === 'up') { if (i >= COLS) focusAt(i - COLS); else if (list.length) focusHead(0); }
      else if (cmd === 'first') focusAt(0);
      else if (cmd === 'last') focusAt(list.length - 1);
      else if (cmd === 'pageLeft') focusAt(i - COLS * 3);
      else if (cmd === 'pageRight') focusAt(i + COLS * 3);
      else if ((cmd === 'accept' || cmd === 'mark') && list[i]) toggle(focus);
      return true;
    },
  };
}
