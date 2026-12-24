// "Название и картинки": the name, cover, background, logo and icon of any game, each with its own way back (js/edits.js).
// Opened from "Управление игрой".
import { h, ico } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { state, set, subscribe, gameById } from '../state.js';
import { t } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { askText } from '../parts/ask.js';
import { openMenu } from '../parts/menu.js';
import { openMedia, loadMedia, usable } from '../media.js';
import { PICTURES, edit, isEdited, resetEdit } from '../edits.js';
import { openArtPick } from './artpick.js';

export const openArtEdit = (id) => set({ artEditId: id, overlay: 'artedit' });

const short = (s, n = 40) => (s.length > n ? s.slice(0, n) + '…' : s);

export function mountArtEdit(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, title, sub, list);
  const rl = createRows(list);

  let resume = null;    // the row to return to from a screen opened here
  let working = null;   // the picture being prepared: a big one takes a second or two
  let shots = null;     // the game with a screenshot that can be its background
  const leave = () => set({ overlay: 'manage' });
  async function lookForShots(id) {
    shots = null;
    try { if ((await loadMedia(false, id)).items.some(usable) && state.artEditId === id) shots = id; } catch (e) { console.warn('shots', e); }
  }
  const game = () => gameById(state.artEditId);

  async function rename(g) {
    const old = g.originalTitle || g.title;
    const v = await askText({ title: t('ed.name'), hint: t('ed.nameHint', { t: short(old, 60) }), placeholder: old, okLabel: t('lo.save'), maxLength: 120, value: g.title, empty: true });   // emptied: the title of the store again
    if (v == null || v.trim() === g.title) return;
    if (!v.trim() || v.trim() === old) { if (g.originalTitle) resetEdit(g.id, 'title'); return; }
    edit(() => api.setUserTitle(g.id, v.trim()));
  }

  async function fromFile(g, field) {
    if (working) return;
    working = field; render();
    await edit(() => api.pickUserArt(g.id, field, t('ed.pick'), t('ed.pickFilter')));
    working = null; render();
  }

  function pictureMenu(g, field) {
    const go = (run) => () => { resume = field; run(); };
    const items = [
      { label: t('ed.file'), run: () => fromFile(g, field) },
      { label: t('ed.steam'), run: go(() => openArtPick(g.id, null, field)) },
    ];
    if (field === 'hero' && shots === g.id) items.push({ label: t('ed.shots'), run: go(() => openMedia({ game: g.id, pick: true })) });
    if (isEdited(g, field)) items.push({ label: t('ed.reset'), run: () => resetEdit(g.id, field) });
    openMenu(rl.el(field), items, { title: t('ed.' + field), align: 'right' });
  }

  function nameMenu(g) {
    if (!g.originalTitle) { rename(g); return; }
    openMenu(rl.el('name'), [{ label: t('ed.rename'), run: () => rename(g) }, { label: t('ed.reset'), run: () => resetEdit(g.id, 'title') }], { title: t('ed.name'), align: 'right' });
  }

  const picture = (g, field) => (field === 'cover' ? g.cover || g.square : field === 'hero' ? g.hero || (g.heroes && g.heroes[0] && g.heroes[0].path) : g[field]);

  function rowsOf(g) {
    const rows = [{ key: 'name', kind: 'action', letter: [...g.title][0].toUpperCase(), chev: true, label: t('ed.name'), desc: g.originalTitle ? t('ed.was', { t: short(g.originalTitle, 60) }) : '', value: short(g.title, 34), run: () => nameMenu(g) }];
    for (const f of PICTURES) {
      const p = picture(g, f);
      rows.push({ key: f, kind: 'action', chev: true, thumb: p ? imgUrl(p, 420) : 'none', shape: f, label: t('ed.' + f), desc: t('ed.d.' + f),
        value: working === f ? t('ed.working') : isEdited(g, f) ? t('ed.changed') : p ? '' : t('lo.none'), run: () => pictureMenu(g, f) });
    }
    if (g.source === 'custom' || g.source === 'hydra') rows.push({ key: 'set', kind: 'nav', label: t('ed.set'), desc: t('ed.setHint'), run: () => { resume = 'set'; openArtPick(g.id); } });
    if ((g.edited || []).length > 1) {
      rows.push({ key: 'all', kind: 'action', icon: 'restart', label: t('ed.all'), desc: t('ed.allHint'),
        run: () => openMenu(rl.el('all'), [{ label: t('ask.cancel'), run: () => {} }, { label: t('ed.allYes'), run: () => resetEdit(g.id) }], { title: t('ed.allAsk'), align: 'right' }) });
    }
    return rows;
  }

  function render(animate = false) {
    const g = game();
    if (!g || state.overlay !== 'artedit') return;
    title.textContent = t('ed.title');
    sub.textContent = g.title;
    rl.render(rowsOf(g), { scope: g.id, animate });
    if (resume) { rl.focusKey(resume); resume = null; }
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'artedit';
      root.hidden = !on;
      if (on && game()) {
        rl.fi = 0; rl.reset();
        render(true);
        lookForShots(state.artEditId);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    } else if (state.overlay === 'artedit') { if (!game()) set({ overlay: null }); else if (keys.has('libVer')) render(); }
  });

  return {
    command(cmd) {
      if (rl.command(cmd)) return true;
      if (cmd === 'back' || cmd === 'settings') leave();
      return true;
    },
  };
}
