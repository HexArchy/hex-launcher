// "Гайды и карты": the places that can help in this game, best first, and a plain search as the last row. Opened from the "..." menu of the
// game page. Asked for only when it opens; what exists is found by src/gamehelp.rs.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, returnTo } from '../state.js';
import { t, plural, locale } from '../i18n.js';
import { tlang } from '../trophies.js';
import { onNetworkBack } from '../offline.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { openPlace, phoneFor, SEARCH_HOST } from '../gamehelp.js';

let from = null;   // the screen the system menu was opened over: Back returns there, and to the game it was about
export function openGameHelp(id, place = null) {
  if (!place || place.overlay !== 'gamehelp') from = place && { place, manageId: state.manageId };
  set({ manageId: id, overlay: 'gamehelp' });
}

const about = (p) => (p.count == null ? p.host : t(p.ru ? 'help.steamRu' : 'help.steamEn', { n: p.count.toLocaleString(locale()), w: plural('u.guide', p.count) }));

export function mountGameHelp(root) {
  const leave = () => { const to = from; from = null; if (to) returnTo(to.place, { manageId: to.manageId }); else set({ overlay: null }); };
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: leave }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('help.title'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let help = null, failed = false, seq = 0;
  const shown = () => state.overlay === 'gamehelp';

  async function load() {
    const my = ++seq, id = state.manageId;
    help = null; failed = false; render();
    let r = null;
    try { r = await api.helpPlaces(id, tlang()); } catch (e) { console.error(e); }
    if (my !== seq || !shown()) return;
    help = r || { places: [], partial: true };
    failed = help.partial && !help.places.length;
    rl.fi = 0;
    render(true);
  }

  /** What the page says when there is nothing to list: the plain search is always there. */
  function nothing(g) {
    if (!help) return { title: t('help.wait'), wait: true };
    if (help.places.length) return null;
    const search = { label: t('help.search'), run: () => openPlace(g.id, { kind: null, label: t('help.search'), host: SEARCH_HOST }, empty.btn) };
    return failed ? { title: t('help.fail'), acts: [{ label: t('cat.retry'), run: load }, search] } : { title: t('help.none'), hint: t('help.noneHint'), acts: [search] };
  }

  function rows(g) {
    const place = (kind, label, desc, host) => ({ key: kind || 'search', kind: 'action', chev: phoneFor(g.id), label, desc, run: () => openPlace(g.id, { kind, label, host }, rl.el(kind || 'search')) });
    const out = help.places.map((p) => place(p.kind, t('help.' + p.kind), about(p), p.host));
    out.push(place(null, t('help.search'), SEARCH_HOST, SEARCH_HOST));
    if (help.partial) out.push({ key: 'partial', kind: 'info', quiet: true, label: t('help.partial') });
    return out;
  }

  function render(animate = false) {
    const g = gameById(state.manageId);
    if (!g) return;
    sub.textContent = g.title;
    const none = nothing(g);
    empty.show(none);
    if (none) return;
    rl.render(rows(g), { scope: g.id, animate });
  }

  onNetworkBack(() => { if (shown() && help && help.partial) load(); });
  subscribe((keys) => {
    if (keys.has('overlay') || shown() && keys.has('manageId')) {   // the system menu may ask for another game while this page is open
      root.hidden = !shown();
      if (shown() && gameById(state.manageId)) {
        rl.fi = 0; rl.reset();
        load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { root.classList.remove('shown'); seq++; }
    } else if (shown() && !gameById(state.manageId)) leave();
    else if (shown() && keys.has('phoneHere')) render();   // a place asks where to open, or opens at once
  });

  return {
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back') leave();
      return true;
    },
  };
}
