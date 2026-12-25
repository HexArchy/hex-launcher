// "Моды": which mods a game has, how it starts with or without them, and the way to the program that manages them. Opened from
// "Управление игрой", or from the message of a start that failed (actions.js). Two pages: the game, then one group of mods. The backend is src/mods.rs; it is never sent a path, only names it gave.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, backFromMenu } from '../state.js';
import { t, numbered, locale } from '../i18n.js';
import { fmtSize } from '../util.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { openMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';

export const openMods = (id) => set({ manageId: id, overlay: 'mods', modsFrom: 'manage' });

const count = (n) => numbered('u.mod', n);
const day = (at) => new Date(at * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' }).replace(/\s*г\.$/, '');   // a sentence goes on after it
const wayName = (w) => (w.mods ? [w.name, w.detail].filter(Boolean).join(' · ') : t('mods.without'));
const groupName = (g) => (g.kind === 'workshop' ? t('mods.workshop') : g.name || t('mods.folderMods'));
/** These need another program or a loader to load, and Hex knows no way to start them. */
const elsewhere = (g, ways) => !g.always && g.on > 0 && ['mo2', 'r2', 'prism'].includes(g.kind) && !ways.some((w) => w.mods && (w.name === g.name));

/** The line of the row in "Управление игрой"; null: the game has nothing to show. */
export function modsLine(info) {
  if (!info || (!info.groups.length && !info.gone)) return null;
  const n = info.groups.reduce((a, g) => a + g.total, 0), w = info.ways.find((x) => x.id === info.chosen);
  return { desc: info.gone ? t('mods.goneShort') : n ? count(n) : t('mods.none'), value: w ? t(w.mods ? 'mods.with' : 'mods.without') : '' };
}

export function mountMods(root) {
  const leave = () => (page ? closeGroup() : set({ overlay: state.modsFrom }));
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' });
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let info = null, failed = false, seq = 0, saving = false;
  let page = null;    // id of the open group
  let names = {};     // Workshop item -> its name, null when Steam does not show it
  const game = () => gameById(state.manageId);
  const shown = () => state.overlay === 'mods';

  async function load() {
    const my = ++seq, id = state.manageId;
    let r = null;
    try { r = await api.modsInfo(id); } catch (e) { console.error(e); }
    if (my !== seq || !shown()) return;
    const first = !info && rl.fi === 0;
    failed = !r; info = r;
    if (page && !(r && r.groups.some((g) => g.id === page))) page = null;
    render(false, !first);
    if (!r || !r.groups.some((g) => g.kind === 'workshop' && g.total)) return;
    try { const n = await api.modsNames(id); if (my === seq && shown()) { names = n || {}; render(); } }
    catch (e) { console.error(e); }   // the numbers stay
  }

  async function open(group, what, item = null) {
    if (what === 'workshop') toast(t('mods.toSteam', { name: names[item] || (item ? t('mods.item', { n: item }) : t('mods.workshop')) }));   // Steam takes its time
    try { await api.modsOpen(state.manageId, group, what, item); } catch (e) { console.error(e); toast(t(what === 'workshop' ? 'store.openFail' : 'md.revealFail')); }
  }

  async function choose(way) {
    const i = info, id = state.manageId, was = i.chosen, gone = i.gone;   // the screen may show another game before this is saved
    if (saving || way === was) return;
    saving = true; i.chosen = way; i.gone = false; render();
    try { await api.modsChoose(id, way); }
    catch (e) { console.error(e); i.chosen = was; i.gone = gone; toast(t('toast.saveFail')); }
    saving = false;
    if (!shown() || state.manageId !== id) return;
    render();
    if (info !== i || gone && !i.gone) load();
  }

  async function seen(w) {
    info.warning = null; rl.fi = 0; render(false, false);
    try { await api.modsSeen(state.manageId, w.key); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    if (shown()) load();   // there may be one more
  }

  function openGroup(id) { page = id; rl.fi = 0; render(true, false); }
  function closeGroup() { const key = 'g-' + page; page = null; render(true, false); rl.focusKey(key); }

  function playRow() {
    const { ways, chosen, gone } = info, on = ways.find((w) => w.id === chosen);
    if (!ways.length) return null;
    const withMods = ways.filter((w) => w.mods), plain = ways.find((w) => !w.mods);
    if (!gone && ways.length === 2 && withMods.length === 1 && plain) {
      const m = withMods[0];
      return { key: 'play', kind: 'toggle', label: t('mods.play'), on: chosen === m.id,
        desc: m.id === 'redmod' ? t('mods.redmodHint') : t('mods.playVia', { name: wayName(m) }), run: () => choose(info.chosen === m.id ? plain.id : m.id) };
    }
    return { key: 'play', kind: 'action', chev: true, label: t('mods.start'), desc: gone ? t('mods.gone') : t('mods.startHint'), value: on && !gone ? wayName(on) : '',
      run: () => {
        const items = ways.map((w) => ({ label: wayName(w), check: !gone && w.id === info.chosen, run: () => choose(w.id) }));
        openMenu(rl.el('play'), items, { title: t('mods.start'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
      } };
  }

  function amount(g) {
    if (!g.total) return t('mods.none');
    return count(g.total) + (g.on < g.total ? ', ' + t('mods.onOf', { n: g.on }) : '');
  }

  /** What the page says when there is nothing to list. */
  function nothing() {
    if (!info) return failed ? { title: t('mods.loadFail'), acts: [{ label: t('cat.retry'), run: () => { failed = false; render(); load(); } }] } : { title: t('mods.searching'), wait: true };
    if (info.waiting) return { title: t('mods.paused') };
    return gameRows().length ? null : { title: t('mods.nothing'), hint: t('mods.nothingHint'), acts: [{ label: t('md.rescan'), run: () => load().then(() => { if (shown() && !failed) toast(t('toast.upToDate')); }) }] };
  }

  function gameRows() {
    const rows = [], w = info.warning, play = playRow();
    if (w) rows.push({ key: 'warn', kind: 'info', label: w.kind === 'anticheat' ? t('mods.w.anticheat', { a: w.anticheat, l: w.loader }) : t('mods.w.older', { l: w.loader, g: day(w.gameAt), o: day(w.loaderAt) }) });
    if (play) rows.push(play);
    const always = info.groups.filter((g) => g.always && g.on);
    if (play && always.length) rows.push({ key: 'always', kind: 'info', quiet: true, label: t('mods.always', { names: always.map(groupName).join(', ') }) });
    if (info.groups.length) rows.push({ key: 'h-mods', kind: 'head', label: t('mods.found') });
    for (const g of info.groups) {
      rows.push({ key: 'g-' + g.id, kind: 'nav', label: groupName(g), desc: [g.detail, amount(g)].filter(Boolean).join(' · '), value: g.bytes ? fmtSize(g.bytes) : '', run: () => openGroup(g.id) });
    }
    if (w) rows.push({ key: 'h-warn', kind: 'head', label: t('mods.warning') }, { key: 'seen', kind: 'action', label: t('mods.hideWarn'), run: () => seen(w) });   // last: it takes the warning away for good, so the page does not start on it
    return rows;
  }

  function groupRows(g) {
    // Hex switches no single mod: where that is done stands at the way there
    const rows = [], one = !g.mods.some((m) => !m.item) ? '' : t(g.manager ? 'mods.oneThere' : 'mods.oneOut');
    if (elsewhere(g, info.ways)) rows.push({ key: 'where', kind: 'info', quiet: true, label: t('mods.elsewhere', { name: g.name }) });
    if (g.manager) rows.push({ key: 'manager', kind: 'action', label: t('menu.openApp', { app: g.name }), desc: one, run: () => open(g.id, 'manager') });
    if (g.kind === 'workshop') rows.push({ key: 'shop', kind: 'action', label: t('mods.openWorkshop'), run: () => open(g.id, 'workshop') });
    if (g.folder) rows.push({ key: 'folder', kind: 'action', label: t('mods.openFolder'), desc: g.manager ? '' : one, run: () => open(g.id, 'folder') });
    if (!g.total) { rows.push({ key: 'none', kind: 'info', label: t('mods.none') }); return rows; }
    rows.push({ key: 'h-list', kind: 'head', label: amount(g) });
    g.mods.forEach((m, i) => {
      if (m.item) {
        const name = names[m.item];
        rows.push({ key: 'w-' + m.item, kind: 'action', label: name || t('mods.item', { n: m.item }), desc: name === null ? t('mods.itemGone') : '', run: () => open(g.id, 'workshop', m.item) });
      } else rows.push({ key: 'm-' + i, kind: 'item', label: m.name, desc: m.version || '', value: m.off ? t('mods.off') : '' });
    });
    if (g.total > g.mods.length) rows.push({ key: 'more', kind: 'item', label: t('mods.more', { n: g.total - g.mods.length }) });
    return rows;
  }

  function render(animate = false, keep = true) {
    const g = game();
    if (!g) return;
    const cur = keep ? rl.current() : null;
    const group = page && info && info.groups.find((x) => x.id === page);
    title.textContent = group ? groupName(group) : t('mods.title');
    sub.textContent = group && group.detail ? g.title + ' · ' + group.detail : g.title;
    const none = group ? null : nothing();
    empty.show(none);
    if (none) return;
    rl.render(group ? groupRows(group) : gameRows(), { scope: g.id + '/' + (page || ''), animate });
    if (cur) rl.focusKey(cur.key);
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      root.hidden = !shown();
      if (shown() && game()) {
        rl.fi = 0; rl.reset(); info = null; failed = false; names = {};
        const was = backFromMenu(); page = was ? was.group : null;
        render(true, false); load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { root.classList.remove('shown'); seq++; }
    } else if (shown() && !game()) set({ overlay: null });
    else if (shown() && keys.has('running') && info && info.waiting) load();   // the game was closed
  });

  return {
    here: () => ({ group: page }),
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back') leave();
      return true;
    },
  };
}
