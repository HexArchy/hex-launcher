// "Сохранения": where a game keeps its saves, a backup with one button, the switch for a backup after playing, and the kept
// versions with restore. Opened from "Управление игрой". The backend is src/saves.rs; it is never sent a path, only the key of a place.
import { h, ico } from '../dom.js';
import { api, onSavesChanged } from '../ipc.js';
import { state, set, subscribe, gameById, backFromMenu } from '../state.js';
import { t, midSentence } from '../i18n.js';
import { saveSize as size, saveAmount as amount, saveWhen as when } from '../parts/savetext.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { openMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';

export const openSaves = (id) => set({ manageId: id, overlay: 'saves' });

const KEEP = [3, 5, 10, 20], NEWEST = 3;
const CODES = ['broad', 'path', 'network', 'link', 'empty', 'locked', 'full', 'toobig', 'changed', 'damaged', 'running', 'unfinished', 'busy'];
const errText = (e) => { const c = String((e && e.message) || e); return t('sv.e.' + (CODES.includes(c) ? c : 'io')); };
/** Why the saves of a game do not go to another PC. */
const NO = ['cloud', 'store', 'synced', 'large', 'own', 'registry'];
const sendErr = (c) => (['away', 'password', 'program', 'names'].includes(c) ? t('svt.e.' + c) : errText(c));
/** The end of a path says which game it is, so a long one loses its middle. */
const shortPath = (p, n = 64) => (p.length <= n ? p : p.slice(0, 18) + '…' + p.slice(-(n - 19)));

/** `inline`: inside a sentence. */
const whenIn = (at) => midSentence(when(at));

export function mountSaves(root) {
  let all = false, mainFi = 0;   // the second level, "All backups", and the row it was opened from
  const leave = () => { if (all) { all = false; rl.fi = mainFi; render(true); } else set({ overlay: 'manage' }); };
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: leave }, ico('back'));
  const title = h('h1', { class: 'st-title' }), sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let first = false;
  let info = null, failed = false, busy = '', seq = 0;
  let restoring = null;   // the copy being restored: { game, id }
  const game = () => gameById(state.manageId);
  const shown = () => state.overlay === 'saves';

  async function load() {
    const my = ++seq, id = state.manageId;
    let r = null;
    try { r = await api.savesInfo(id); } catch (e) { console.error(e); }
    if (my !== seq || id !== state.manageId) return;
    failed = !r;
    if (r && !info && rl.fi === 0) first = true;   // the first answer puts the main action on top: focus it
    if (r) info = r;
    if (shown()) render();
  }

  /** One backend call at a time. The answer is told even if the screen was left meanwhile. */
  async function act(what, fn, copy = null) {
    if (busy || (info && info.busy)) { toast(t('sv.e.busy')); return; }
    busy = what; restoring = copy; render();
    try { await fn(); } catch (e) { console.error(e); toast(errText(e), 5000); }
    busy = ''; restoring = null;
    await load();
    if (shown()) render();
  }
  const ask = (key, title, label, run) => openMenu(rl.el(key), [{ label: t('ask.cancel'), run: () => {} }, { label, run }], { title, full: true, align: 'right' });

  const backup = (id, large = false) => act('backup', async () => {
    const r = await api.savesBackup(id, large);
    if (r.status === 'large') setTimeout(() => shown() && ask('now', t('sv.largeAsk', { size: size(r.bytes) }), t('sv.largeYes'), () => backup(id, true)));
    else toast(r.status === 'unchanged' ? t('sv.unchanged') : t('sv.done', { what: amount(r) }));
  });

  async function restoreAsk(id, b) {
    if (info.running) await load();   // it may have been closed since
    if (!shown() || !info) return;
    if (info.running) { toast(t('sv.e.running'), 5000); return; }
    const c = info.cloud;
    ask('b-' + b.id, (c && c.sure ? t('sv.cloudAsk', { name: c.name }) + ' ' : '') + t('sv.restoreAsk', { when: whenIn(b.at) }), t('sv.restoreYes'), () => act('restore', async () => {
      const kept = await api.savesRestore(id, b.id);
      toast(t(kept ? 'sv.restored' : 'sv.restoredNew'), 6000);
    }, { game: id, id: b.id }));
  }
  const backupMenu = (id, b) => openMenu(rl.el('b-' + b.id), [
    { label: t('sv.restore'), run: () => restoreAsk(id, b) },
    { label: t('sv.delete'), run: () => ask('b-' + b.id, t('sv.deleteAsk', { when: whenIn(b.at) }), t('sv.deleteYes'), () => act('delete', () => api.savesDelete(id, b.id))) },
  ], { title: when(b.at), align: 'right' });

  function placeMenu(id, p) {
    const items = [{ label: t('sv.open'), run: () => api.savesPlace(id, p.key, 'open').catch((e) => { console.error(e); toast(t('sv.e.io')); }) }];
    if (p.by === 'user') items.push({ label: t('sv.forget'), run: () => act('place', () => api.savesPlace(id, p.key, 'remove')) });
    else items.push({ label: t(p.excluded ? 'sv.include' : 'sv.exclude'), run: () => act('place', () => api.savesPlace(id, p.key, p.excluded ? 'include' : 'exclude')) });
    openMenu(rl.el('p-' + p.key), items, { title: shortPath(p.key, 48), align: 'right' });
  }
  const pick = (id) => act('pick', async () => { if (await api.savesPickFolder(id, t('sv.pickTitle'))) toast(t('sv.added')); });

  function placeDesc(p) {
    const what = p.excluded ? [t('sv.excluded')] : p.error ? [t('sv.e.' + (CODES.includes(p.error) ? p.error : 'io'))] : [p.files ? amount(p) : t('sv.noFiles'), p.by === 'wiki' ? '' : t('sv.by.' + p.by)];
    return [...what, shortPath(p.key, 48)].filter(Boolean).join(' · ');
  }

  /** A switch that is there for all games, answered for this one: as for all, yes or no. `own`: true, false or null. */
  function ownRow(id, key, own, all, row, keep) {
    const yes = (on) => t(on ? 'sheet.on' : 'sheet.off');
    const choose = async (v) => {
      keep(v); render();
      try { await api.savesSet({ id, [key]: v == null ? 'all' : v ? 'yes' : 'no' }); } catch (e) { console.error(e); toast(t('toast.saveFail')); load(); }
    };
    const item = (v, label) => ({ label, check: v === own, run: () => choose(v) });
    const asAll = t('svo.all', { v: midSentence(yes(all)) });
    const items = [item(null, asAll), item(true, yes(true)), item(false, yes(false))];
    return { key, kind: 'action', chev: true, value: own == null ? asAll : yes(own), ...row,
      run: () => openMenu(rl.el(key), items, { title: row.label, align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) }) };
  }

  /** For all games, and every backup after it prunes to this: the menu starts on the number in use. */
  function keepMenu() {
    const items = KEEP.map((k) => ({ label: String(k), check: k === info.keep, run: async () => {
      info.keep = k; render();
      try { await api.savesSet({ keep: k }); } catch (e) { console.error(e); toast(t('toast.saveFail')); load(); }
    } }));
    openMenu(rl.el('keep'), items, { title: t('sv.keep'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
  }

  const copyRow = (id, b) => ({ key: 'b-' + b.id, kind: 'action', chev: true, label: when(b.at), desc: t('sv.k.' + b.kind) + ' · ' + amount(b),
    value: restoring && restoring.game === id && restoring.id === b.id ? t('sv.restoring') : '', run: () => backupMenu(id, b) });

  /** The store keeps the saves itself and there is nothing to copy. */
  const byStore = () => !!info.byStore && !info.places.length && !!info.cloud && info.cloud.sure;

  /** What the page says when there is nothing to list. */
  function nothing(g) {
    if (!info) return failed ? { title: t('sv.loadFail'), acts: [{ label: t('cat.retry'), run: () => { failed = false; render(); load(); } }, { label: t('sv.add'), run: () => pick(g.id) }] } : { title: t('sv.searching'), wait: true };
    if (byStore() && !info.backups.length && !info.interrupted) return { title: t('sv.xbox'), hint: t('sv.xboxHint'), acts: [{ label: t('sv.add'), run: () => pick(g.id) }] };
    if (info.places.length || info.backups.length || info.interrupted || info.travel && !info.travel.no) return null;
    return { title: t(info.registry ? 'sv.regOnly' : info.expected ? 'svt.none' : 'sv.none'), hint: t(info.registry ? 'sv.regOnlyHint' : 'sv.noneHint'), acts: [{ label: t('sv.add'), run: () => pick(g.id) }] };
  }

  function rowsOf(g) {
    const rows = [], id = g.id;
    const add = { key: 'add', kind: 'action', chev: true, label: t('sv.add'), desc: t('sv.addHint'), run: () => pick(id) };
    const last = info.backups.find((b) => ['manual', 'auto'].includes(b.kind));
    if (info.interrupted) rows.push({ key: 'half', kind: 'info', label: t('sv.interrupted') });
    if (info.places.some((p) => !p.excluded && p.files)) {
      rows.push({ key: 'now', kind: 'action', label: t('sv.now'), desc: last ? t('sv.last', { when: whenIn(last.at) }) : t('sv.never'),
        value: (busy || info.busy) === 'backup' ? t('sv.copying') : info.busy === 'restore' && !restoring ? t('sv.restoring') : '', run: () => backup(id) });   // a restore shows on its copy, when it is known
    }
    if (info.places.length && !id.startsWith('emulators:')) {   // an emulator keeps its own saves: nothing is copied by itself there
      rows.push(ownRow(id, 'auto', info.autoOwn, info.autoAll,
        { label: t('sv.auto'), desc: info.lastError ? t('sv.autoFail', { why: errText(info.lastError.code) }) : t('sv.autoHint') }, (v) => { info.autoOwn = v; }));
    }
    const tr = info.travel;   // only while the library is synced
    if (tr && !tr.no) {
      rows.push(ownRow(id, 'travel', tr.own, tr.all, { label: t('svt.row'), desc: (tr.own ?? tr.all) && tr.error ? sendErr(tr.error) : t('svt.rowHint') }, (v) => { tr.own = v; }));
    } else if (tr && info.places.length && !(tr.no === 'cloud' && info.cloud && info.backups.length)) rows.push({ key: 'travel', kind: 'info', quiet: true, label: t('svt.no.' + (tr.no === 'cloud' && id.startsWith('gog:') && !state.settings.gogGalaxy ? 'cloudOwn' : NO.includes(tr.no) ? tr.no : 'any'), { size: size(tr.maxBytes) }) });
    if (info.backups.length) {
      rows.push({ key: 'h-copies', kind: 'head', label: t('sv.copies') });
      rows.push(...info.backups.slice(0, NEWEST).map((b) => copyRow(id, b)));   // the newest first, of every kind
      if (info.backups.length > NEWEST) rows.push({ key: 'all', kind: 'nav', label: t('sv.all'), value: String(info.backups.length), run: () => { mainFi = rl.fi; all = true; rl.fi = 0; render(true); } });
      if (info.cloud) rows.push({ key: 'cloud', kind: 'info', quiet: true, label: t(info.cloud.sure ? 'sv.cloud' : 'sv.cloudMaybe', { name: info.cloud.name }) });
      rows.push({ key: 'keep', kind: 'action', chev: true, label: t('sv.keep'), desc: t('sv.keepHint'), value: String(info.keep), run: keepMenu });
      rows.push({ key: 'dir', kind: 'action', label: t('sv.openCopies'), run: () => api.savesOpenBackups(id).catch((e) => { console.error(e); toast(t('sv.e.io')); }) });
    }
    rows.push({ key: 'h-where', kind: 'head', label: t('sv.where') });
    for (const [i, p] of info.places.entries()) rows.push({ key: 'p-' + p.key, kind: 'action', chev: true, label: t('sv.folder', { n: i + 1 }), desc: placeDesc(p), run: () => placeMenu(id, p) });
    if (!info.places.length && !info.registry) rows.push({ key: 'none', kind: 'info', label: t(byStore() ? 'sv.xbox' : info.expected ? 'svt.none' : 'sv.none') });
    rows.push(add);
    if (info.registry) rows.push({ key: 'reg', kind: 'info', quiet: true, label: t('sv.registry') });
    return rows;
  }

  function render(animate = false) {
    const g = game();
    if (!g) return;
    const cur = rl.current();
    if (all && info && !info.backups.length) { all = false; rl.fi = 0; }   // the last one was deleted
    title.textContent = t(all ? 'sv.all' : 'sv.title');
    sub.textContent = g.title;
    const none = nothing(g);
    empty.show(none);
    if (none) return;
    rl.render(all ? info.backups.map((b) => copyRow(g.id, b)) : rowsOf(g), { scope: g.id + (all ? ' all' : ''), animate });
    if (first) first = false;
    else if (cur && !animate) rl.focusKey(cur.key);   // rows appear and go above the focus
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      root.hidden = !shown();
      if (shown() && game()) {
        rl.fi = 0; rl.reset(); info = null; failed = false;
        const was = backFromMenu(); all = !!was && was.all;
        render(true); load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    } else if (shown() && !game()) set({ overlay: null });
  });
  onSavesChanged((e) => { if (shown() && !busy && e && e.id === state.manageId) load(); });

  return {
    here: () => ({ all }),
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back') leave();
      return true;
    },
  };
}
