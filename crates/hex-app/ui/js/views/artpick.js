// "Картинки игры": pick which Steam app the pictures of a custom / Hydra game come from.
// With a `field` (cover, hero, logo, icon) only that picture of any game is taken from the chosen app.
// Opened after adding a game whose title matched several (or no) games, and from "Название и картинки".
import { h, ico } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { state, set, subscribe, gameById, backFromMenu } from '../state.js';
import { t } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { edit } from '../edits.js';
import { onNetworkBack } from '../offline.js';

let target = null;   // { id, preload, field }
let prev = null;   // the overlay to return to on leave
/** Open the screen for a game. `preload` = an ArtChoice already fetched by the caller (no second search). */
export const openArtPick = (id, preload = null, field = null) => { target = { id, preload, field }; if (state.overlay !== 'artpick') prev = state.overlay; set({ overlay: 'artpick', artPickId: id }); };

export function mountArtPick(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('ap.title'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let choice = null, busy = false, failed = false, query = null, field = null, taking = null;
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

  onNetworkBack(() => { if (state.overlay === 'artpick' && !busy && !taking && (failed || choice && choice.offline)) load(query, false); });

  async function pick(appid, name) {
    try { await api.setArtLink(state.artPickId, appid); toast(appid ? t('ap.set', { name }) : t('ap.cleared')); leave(); }
    catch (e) { console.error(e); toast(t('toast.saveFail')); }
  }

  async function take(appid) {
    if (taking) return;
    taking = appid; render();
    const id = state.artPickId, f = field;
    const ok = await edit(() => api.setUserArtFromSteam(id, f, appid));
    taking = null;
    if (state.overlay !== 'artpick' || id !== state.artPickId || f !== field) return;   // left meanwhile
    if (ok) leave(); else render();
  }

  async function other() {
    const v = await askText({ title: t('ap.searchTitle'), hint: t('ap.searchHint'), placeholder: 'Hades', okLabel: t('ap.search'), maxLength: 80, value: (choice && choice.query) || '' });
    if (v != null && v.trim()) load(v.trim(), false);
  }

  /** What the page says when there is nothing to choose from. */
  function nothing() {
    const byName = { label: t('ap.other'), run: other }, again = { label: t('cat.retry'), run: () => load(query, false) };
    if (busy && !choice) return { title: t('ap.searching'), wait: true };
    if (failed || !choice) return { title: t('ap.loadFail'), acts: [again, byName] };
    if (choice.candidates.length || choice.current && !field) return null;
    return choice.offline ? { title: t(state.offline ? 'ap.offline' : 'ed.e.offline'), acts: [again] } : { title: t('ap.none', { q: choice.query }), acts: [byName] };
  }

  function rowsOf() {
    const rows = [];
    if (!choice.candidates.length) rows.push({ key: 'none', kind: 'info', label: t('ap.none', { q: choice.query }) });
    else rows.push({ key: 'intro', kind: 'info', label: t(field ? 'ed.from' : 'ap.intro') });
    for (const c of choice.candidates) {
      if (field) { rows.push({ key: 'c-' + c.appid, kind: 'action', thumb: c.image ? imgUrl(c.image) : null, label: c.name, value: taking === c.appid ? t('ed.working') : '', run: () => take(c.appid) }); continue; }
      rows.push({ key: 'c-' + c.appid, kind: 'radio', thumb: c.image ? imgUrl(c.image) : null, label: c.name, on: choice.current === c.appid, run: () => pick(c.appid, c.name) });
    }
    rows.push({ key: 'other', kind: 'action', chev: true, icon: 'search', label: t('ap.other'), value: busy ? t('ap.searching') : '', run: other });
    if (choice.current && !field) rows.push({ key: 'clear', kind: 'action', icon: 'close', label: t('ap.clear'), run: () => pick(null, '') });
    return rows;
  }

  function render(animate = false) {
    const g = game();
    title.textContent = field ? t('ed.fromTitle', { f: t('ed.' + field) }) : t('ap.title');
    sub.textContent = g ? g.title : '';
    const none = nothing();
    empty.show(none);
    if (none) return;
    rl.render(rowsOf(), { scope: state.artPickId + ':' + (choice ? choice.candidates.length : 'x') + (busy ? 'b' : ''), animate });
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'artpick';
      root.hidden = !on;
      if (on && game() && !target && backFromMenu()) {   // the same pictures
        rl.reset();
        if (choice || failed) render(true); else load(query, false);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else if (on && game() && target) {
        seq++;   // answers still on their way belong to the previous opening
        rl.fi = 0; rl.reset();
        choice = target.preload; field = target.field; busy = false; failed = false; query = null; taking = null;
        const pre = target.preload; target = null;
        if (pre) render(true); else load(null, false);
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    }
  });

  return {
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back') leave();
      return true;
    },
  };
}
