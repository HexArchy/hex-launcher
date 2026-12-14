// "Картинки игры": pick which Steam app the pictures of a custom / Hydra game come from. Opened after a game was added when its title
// matched several games (or none exactly), and from "Управление игрой". A calm list: candidate rows with a small picture, one row to
// search another name, one to drop the link. Mouse, keyboard and pad like every Settings-style screen; Back always leaves.
import { h, ico } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { state, set, subscribe, gameById } from '../state.js';
import { t } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';

let target = null;   // { id, preload }
/** Open the screen for a game. `preload` = an ArtChoice already fetched by the caller (no second search). */
let prev = null;   // the overlay to return to on leave
export const openArtPick = (id, preload = null) => { target = { id, preload }; if (state.overlay !== 'artpick') prev = state.overlay; set({ overlay: 'artpick', artPickId: id }); };

export function mountArtPick(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('ap.title'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, sub, list);
  const rl = createRows(list);

  let choice = null, busy = false, failed = false, query = null;
  const leave = () => { const p = prev; prev = null; set({ overlay: p }); };
  const game = () => gameById(state.artPickId);

  // Every request has a ticket and the game it was for: an answer that arrives after the screen was closed or opened for another game
  // (or after a newer search) is dropped, so game B never shows the pictures found for game A.
  let seq = 0;
  async function load(q = null, auto = false) {
    const ticket = ++seq, id = state.artPickId;
    busy = true; failed = false; render();
    let answer = null, bad = false;
    try { answer = await api.artCandidates(id, q, auto); }
    catch (e) { console.error(e); bad = true; }
    if (ticket !== seq || id !== state.artPickId) return;
    if (bad) failed = true; else { choice = answer; query = q; }
    busy = false;
    if (choice && choice.linked != null && state.overlay === 'artpick') { toast(t('ap.linked')); leave(); return; }
    render();
  }

  async function pick(appid, name) {
    try { await api.setArtLink(state.artPickId, appid); toast(appid ? t('ap.set', { name }) : t('ap.cleared')); leave(); }
    catch (e) { console.error(e); toast(t('ap.fail')); }
  }

  async function other() {
    const v = await askText({ title: t('ap.searchTitle'), hint: t('ap.searchHint'), placeholder: 'Hades', okLabel: t('ap.search'), maxLength: 80, value: (choice && choice.query) || '' });
    if (v != null && v.trim()) load(v.trim(), false);
  }

  function rowsOf() {
    const rows = [];
    if (busy && !choice) { rows.push({ key: 'wait', kind: 'info', quiet: true, label: t('ap.searching') }, { key: 'other', kind: 'action', chev: true, label: t('ap.other'), run: other }); return rows; }   // never an inert screen: another name can be typed while the first search runs
    if (failed || !choice) { rows.push({ key: 'fail', kind: 'info', quiet: true, label: t('ap.fail') }, { key: 'retry', kind: 'action', label: t('cat.retry'), run: () => load(query, false) }); return rows; }
    if (choice.offline) rows.push({ key: 'off', kind: 'info', label: t('ap.offline') });
    else if (!choice.candidates.length) rows.push({ key: 'none', kind: 'info', label: t('ap.none', { q: choice.query }) });
    else rows.push({ key: 'intro', kind: 'info', label: t('ap.intro') });
    for (const c of choice.candidates) {
      rows.push({ key: 'c-' + c.appid, kind: 'radio', thumb: c.image ? imgUrl(c.image) : null, label: c.name, desc: 'Steam · ' + c.appid, on: choice.current === c.appid, run: () => pick(c.appid, c.name) });
    }
    rows.push({ key: 'other', kind: 'action', chev: true, label: t('ap.other'), value: busy ? t('ap.searching') : '', run: other });
    if (choice.current) rows.push({ key: 'clear', kind: 'action', label: t('ap.clear'), run: () => pick(null, '') });
    return rows;
  }

  function render(animate = false) {
    const g = game();
    sub.textContent = g ? g.title : '';
    rl.render(rowsOf(), { scope: state.artPickId + ':' + (choice ? choice.candidates.length : 'x') + (busy ? 'b' : ''), animate });
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'artpick';
      root.hidden = !on;
      if (on && game() && target) {
        seq++;   // answers still on their way belong to the previous opening
        rl.fi = 0; rl.reset();
        choice = target.preload; busy = false; failed = false; query = null;
        const pre = target.preload; target = null;
        if (pre) render(true); else load(null, false);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    }
  });

  return {
    command(cmd) {
      if (rl.command(cmd)) return true;
      if (cmd === 'back' || cmd === 'settings') leave();
      return true;
    },
  };
}
