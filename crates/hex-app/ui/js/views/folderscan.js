// "Папка с играми": choose a folder, Hex looks for games in the background, the user reviews the list, then they join the library.
// The list itself lives in the backend (folderscan.rs); here are only the ticks. Leaving the screen keeps the search and the list.
import { h, ico } from '../dom.js';
import { api, onFolderScan, onFolderDrop } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { t, cap, numbered, midSentence } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { askText } from '../parts/ask.js';
import { openMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';
import { artByTitle } from '../custom.js';
import { resetLibraryFilters } from '../libfilter.js';
import { fmtLastPlayed } from '../util.js';

let over = null;    // { overlay, at }: what Back opens again, null: the screen below
let begin = null;   // set by mountFolderScan: starts looking in a folder
/** Open the screen; with a path (a dropped folder) start looking there at once. */
export function openFolderScan(path = null, from = null) {
  over = from;
  set({ overlay: 'folderscan' });
  if (path && begin) begin(path);
}

const games = (n) => numbered('fs.u.games', n);
const counted = (n, e) => { const list = [n || !e ? games(n) : '', e ? numbered('emu.u.emus', e) : ''].filter(Boolean); return list.length > 1 ? t('emu.and', { a: list[0], b: list[1] }) : list[0]; };
const errText = (e) => { const s = String(e); return t(/network/.test(s) ? 'fs.err.network' : /missing/.test(s) ? 'fs.err.missing' : 'fs.err.other'); };

export function mountFolderScan(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('fs.title'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let job = { phase: 'idle', root: '', rows: [] };
  let folders = null;      // the remembered ones; null = not loaded yet
  let ticks = new Map();   // row id -> ticked
  let busy = false;
  const open = () => state.overlay === 'folderscan';
  let touched = false;     // switches were changed and nothing was added yet
  const leave = () => {
    if (job.phase === 'review' && touched) { touched = false; toast(t('fs.waits')); }
    if (job.phase === 'done') reset();
    set(over ? { overlay: over.overlay, overlayAt: over.at } : { overlay: null });
  };

  // ---- talking to the backend

  function take(next) {
    const fresh = next.phase === 'review' && (job.phase !== 'review' || job.root !== next.root);
    if (fresh) touched = false;
    if (fresh) ticks = new Map(next.rows.map((r) => [r.id, r.on]));
    job = next;
    return fresh;
  }
  async function pull() {
    try {
      const fresh = take(await api.folderScanState());
      if (fresh) { rl.fi = 0; rl.reset(); }
      render(fresh);
      return fresh;
    } catch (e) { console.error(e); return false; }
  }
  async function loadFolders() {
    try { folders = await api.folderList(); } catch (e) { console.error(e); folders = folders || []; }
    render();
  }

  begin = async (path) => {
    try { job = await api.folderScanStart(path); rl.fi = 0; rl.reset(); render(); }
    catch (e) { console.error(e); toast(errText(e)); if (job.phase === 'idle') loadFolders(); }
  };
  async function choose() {
    let p = null;
    try { p = await api.folderPick(t('fs.pickTitle')); } catch (e) { console.error(e); toast(t('fs.err.other')); }
    if (p) begin(p);
  }
  async function reset() {
    job = { phase: 'idle', root: '', rows: [] };
    rl.fi = 0; rl.reset(); render();
    try { await api.folderScanCancel(); } catch (e) { console.error(e); }
    loadFolders();
  }

  let before = new Set();   // the library before something was added: what is new in it was found here
  /** The library, on the first of the new games. */
  function openLibrary() {
    const g = state.games.find((x) => x.source === 'custom' && !before.has(x.id));
    reset();
    if (g) resetLibraryFilters();
    set({ overlay: null, screen: 'library', ...(g ? { segment: g.installed ? 'installed' : 'all', libFocusId: g.id } : {}) });
  }

  const ticked = () => job.rows.filter((r) => ticks.get(r.id));

  async function add() {
    if (busy) return;
    busy = true; render();
    before = new Set(state.games.map((g) => g.id));
    try {
      const r = await api.folderScanAdd(ticked().map((x) => x.id));
      touched = false;
      if (r.failed.length) toast(t('fs.failed', { title: r.failed[0], n: r.failed.length }));
      job = await api.folderScanState();
      rl.fi = 0; rl.reset();
      if (!r.added && !r.emulators) { toast(t('fs.remembered')); reset(); }
    } catch (e) { console.error(e); toast(errText(e)); }
    busy = false; render(true);
  }
  async function undo() {
    if (busy) return;
    busy = true;
    const e = job.emulators || 0;
    try {
      const n = await api.folderScanUndo();
      job = await api.folderScanState();
      toast(job.added ? t('fs.undoSome', { n: games(n) }) : t('fs.undone', { n: counted(n, e) }));
      if (!job.added) reset();
    } catch (e) { console.error(e); toast(t('fs.err.other')); }
    busy = false; render();
  }

  // ---- one row of the list

  async function edit(r, change) {
    try {
      const next = await api.folderScanEdit(r.id, change);
      job.rows = job.rows.map((x) => (x.id === r.id ? next : x));
      if (!next.args) { ticks.set(r.id, true); touched = true; }   // a corrected row is a wanted one
    } catch (e) { console.error(e); toast(t('fs.err.file')); }
    render();
  }
  async function rename(r) {
    const v = await askText({ title: t('ed.name'), hint: r.dir, placeholder: r.title, okLabel: t('lo.save'), maxLength: 120, value: r.title });
    if (v != null && v !== r.title) edit(r, { title: v });
  }
  async function otherFile(r) {
    let p = null;
    try { p = await api.pickGameFile(t('cg.pickTitle'), t('cg.pickFilter')); } catch (e) { console.error(e); }
    if (p) edit(r, { path: p });
  }
  const program = (r) => openMenu(rl.el('g-' + r.id), [
    ...r.programs.map((p, i) => ({ label: p, check: i === r.pick, run: () => { if (i !== r.pick) edit(r, { program: i }); } })),
    { label: t('fs.otherFile'), sep: true, run: () => otherFile(r) },
  ], { title: t('fs.program'), align: 'right' });
  const rowMenu = (r) => openMenu(rl.el('g-' + r.id), [
    { label: t('fs.program'), run: () => program(r) },
    { label: t('fs.rename'), run: () => rename(r) },
  ], { title: r.dir, align: 'right' });

  const listMenu = () => openMenu(rl.el('add'), [
    { label: t('fs.all'), run: () => tickAll(true) },
    { label: t('fs.none'), run: () => tickAll(false) },
    { label: t('fs.other'), sep: true, run: reset },
  ], { align: 'right' });
  const tickAll = (on) => { touched = true; job.rows.forEach((r) => { if (!on || !r.args) ticks.set(r.id, on); }); render(); };   // arguments are confirmed one by one
  /** A row with arguments shows the whole command before it is ticked: the line in the list may be cut. */
  function tick(r) {
    const on = !ticks.get(r.id);
    const go = () => { ticks.set(r.id, on); touched = true; render(); };
    if (!on || !r.args) { go(); return; }
    openMenu(rl.el('g-' + r.id), [{ label: t('ask.cancel'), run: () => {} }, { label: t('fs.tick'), run: go }], { full: true, title: t('fs.argsAsk', { cmd: (r.programs[r.pick] || '') + ' ' + r.args }), align: 'right' });
  }

  /** Why Hex is not sure; nothing for a sure find or one the user has corrected. The folder is the title of the row's menu, the program is in it. */
  const doubt = (r) => (r.edited || r.sure === 'high' ? '' : r.why ? cap(t('fs.why.' + r.why)) : t('fs.sure.' + r.sure));
  const gameRow = (r) => ({
    key: 'g-' + r.id, kind: 'toggle', on: !!ticks.get(r.id), label: r.title, desc: doubt(r),
    run: () => tick(r), more: () => rowMenu(r),
  });

  const emulatorRow = (r) => ({ key: 'g-' + r.id, kind: 'toggle', on: !!ticks.get(r.id), label: r.title, desc: t('emu.joins'), run: () => tick(r) });

  // ---- the page in its phases

  function skippedText() {
    const s = job.skipped || {};
    const parts = ['launcher', 'added', 'installer', 'links', 'unreadable'].filter((k) => s[k]).map((k) => t('fs.skip.' + k, { n: s[k] }));
    return parts.length ? t('fs.skipped', { list: parts.join(', ') }) : '';
  }

  function startRows() {
    const rows = [{ key: 'intro', kind: 'info', label: t('fs.intro') }, { key: 'pick', kind: 'action', chev: true, label: t('fs.pick'), run: choose }];
    if (folders && folders.length) {
      rows.push({ key: 'h', kind: 'head', label: t('fs.mine') });
      for (const f of folders) {
        rows.push({
          key: 'f-' + f.path, kind: f.missing ? 'action' : 'nav', label: f.path, desc: f.missing ? t('fs.missing') : t('fs.looked', { when: midSentence(fmtLastPlayed(f.lastScan)) }),
          value: f.fresh && !f.missing ? t('fs.fresh', { n: f.fresh }) : '', run: () => begin(f.path),
          more: () => openMenu(rl.el('f-' + f.path), [{ label: t('fs.again'), run: () => begin(f.path) }, { label: t('fs.forget'), run: () => forget(f) }], { title: f.path, align: 'right' }),
        });
      }
    }
    return rows;
  }
  async function forget(f) {
    try { await api.folderForget(f.path); toast(t(f.emulators ? 'emu.forgotten' : 'fs.forgotten')); } catch (e) { console.error(e); toast(t('fs.err.other')); }
    loadFolders();
  }

  function scanRows() {
    return [
      { key: 'stop', kind: 'action', label: t('fs.stop'), desc: job.total ? t('fs.progress', { done: job.done, total: job.total }) : t('fs.starting'), bar: job.total ? job.done / job.total : 0, run: reset },
      { key: 'bg', kind: 'info', quiet: true, label: t('fs.background') },
    ];
  }

  /** What the page says when there is nothing to list. */
  function nothing() {
    if (job.phase !== 'review' || !job.error && job.rows.length) return null;
    const other = { label: t('fs.other'), run: reset };
    return job.error ? { title: t('fs.err.missing'), acts: [{ label: t('cat.retry'), run: () => begin(job.root) }, other] } : { title: t('fs.nothing'), hint: skippedText(), acts: [other] };
  }

  function reviewRows() {
    const note = skippedText();
    const n = ticked().length, emus = ticked().filter((r) => r.emulator).length;
    const rows = [{ key: 'add', kind: 'action', label: busy ? t('fs.adding') : n ? t('fs.add', { n: counted(n - emus, emus) }) : t('fs.addNone'), desc: n ? t('fs.addHint') + (artByTitle() ? '. ' + t('cg.artAsk') : '') : t('fs.addNoneHint'), run: add, more: listMenu }];
    if (job.capped) rows.push({ key: 'cap', kind: 'info', quiet: true, label: t('fs.cap.' + job.capped) });
    const group = (key, items) => { if (items.length) rows.push({ key: 'h-' + key, kind: 'head', label: t('fs.g.' + key) }, ...items.map((r) => (r.emulator ? emulatorRow(r) : gameRow(r)))); };
    // the group comes from the scan and does not change with edits: a row never jumps away from under the focus
    const fresh = job.rows.filter((r) => r.emulator && !r.before);
    if (fresh.length) rows.push({ key: 'h-emu', kind: 'head', label: t('src.emulators') }, ...fresh.map(emulatorRow));
    group('found', job.rows.filter((r) => !r.emulator && !r.before && r.sure !== 'low'));
    group('check', job.rows.filter((r) => !r.before && r.sure === 'low'));
    group('before', job.rows.filter((r) => r.before));
    if (note) rows.push({ key: 'skip', kind: 'info', quiet: true, label: note });
    return rows;
  }

  const doneRows = () => [
    { key: 'ok', kind: 'info', label: t(job.emulators ? 'emu.doneGames' : 'fs.done', { n: counted(job.added, job.emulators) }) },
    { key: 'lib', kind: 'nav', label: t('fs.library'), run: openLibrary },
    { key: 'other', kind: 'nav', label: t('fs.other'), run: reset },
    { key: 'undo', kind: 'action', label: t('fs.undo', { n: counted(job.added, job.emulators) }), desc: t(job.emulators ? 'emu.undoHint' : 'fs.undoHint'), run: undo },
  ];

  function render(animate = false) {
    if (!open()) return;
    sub.textContent = job.phase === 'idle' ? '' : job.root;
    const none = nothing();
    empty.show(none);
    if (none) return;
    const rows = { idle: startRows, scan: scanRows, review: reviewRows, done: doneRows }[job.phase]();
    rl.render(rows, { scope: job.phase, animate });
  }

  // ---- events

  onFolderScan(async (p) => {
    if (p.phase === 'scan') {
      if (job.phase === 'scan') { job.done = p.done; job.total = p.total; render(); }
      return;
    }
    if (p.phase === 'idle') { if (open() && job.phase === 'idle') { try { folders = await api.folderList(); } catch (e) { console.error(e); } render(); } return; }
    if (!await pull() || open() || state.overlay === 'wizard') return;
    const e = job.rows.filter((r) => r.emulator).length;
    if (!job.rows.length) toast(t('fs.readyNone'));
    else toast(t('fs.ready', { n: counted(job.rows.length - e, e) }));
  }).catch(() => {});
  onFolderDrop((path) => { if (state.overlay !== 'wizard') openFolderScan(path); }).catch(() => {});

  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    root.hidden = !open();
    if (open()) {
      rl.fi = 0; rl.reset();
      render(true);
      if (job.phase === 'idle') loadFolders(); else pull();
      requestAnimationFrame(() => root.classList.add('shown'));
    } else root.classList.remove('shown');
  });

  return {
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back' || cmd === 'settings') leave();
      return true;
    },
  };
}
