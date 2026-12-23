// Downloads (overlay): what is being downloaded, updated or moved now, what waits, what ended. Rows are patched in place, so the
// focus stays while the numbers move. Enter opens the actions the store really supports; on a failed row it does the one that helps.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, takeOverlayAt } from '../state.js';
import { t } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { allDownloads, describe, downloadMenu, retryAction, isBusy } from '../downloads.js';
import { clearStoreDownloads } from '../addonstores.js';

export function mountDownloads(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, h('h1', { class: 'st-title' }, t('dl.title')), list);
  const rl = createRows(list);
  const leave = () => set({ overlay: state.downloadsFrom, settingsPage: state.downloadsFrom ? 'downloads' : null });

  function row(d, sec) {
    const key = sec + d.id;
    const r = { key, kind: 'action', lead: d.source, label: d.title, desc: describe(d) };
    if (d.state === 'failed') { const a = retryAction(d); return a ? { ...r, value: a.label, run: () => a.run(rl.el(key)) } : r; }
    // finished: the game is there, its page is the next step
    const g = d.state === 'done' && gameById(d.id);
    if (g) return { ...r, chev: true, run: () => pageFromOverlay(g.id, d.id) };
    if (!d.actions.length) return r;
    if (isBusy(d) && d.bytesTotal) r.bar = Math.min(1, (d.bytesDone || 0) / d.bytesTotal);
    return { ...r, chev: true, run: () => downloadMenu(d, rl.el(key)) };
  }

  function rows() {
    const { active, recent } = allDownloads();
    const now = active.filter((d) => d.state !== 'queued'), next = active.filter((d) => d.state === 'queued');
    const out = [];
    const section = (key, label, items) => { if (items.length) out.push({ key: 'h-' + key, kind: 'head', label }, ...items.map((d) => row(d, key))); };
    section('now', t('dl.now'), now);
    section('next', t('dl.next'), next);
    section('recent', t('dl.recent'), recent);
    if (recent.length) out.push({ key: 'clear', kind: 'action', label: t('dl.clear'), run: () => { clearStoreDownloads(); api.downloadsClear().catch((e) => console.error(e)); } });
    if (!active.length && !recent.length) out.push({ key: 'none', kind: 'info', label: t('dl.none') });
    return out;
  }
  const render = (animate = false) => rl.render(rows(), { scope: 'downloads', animate });

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'downloads';
      root.hidden = !on;
      if (on) { rl.fi = 0; rl.reset(); render(true); const at = takeOverlayAt(); if (at) ['now', 'next', 'recent'].forEach((s) => rl.focusKey(s + at)); requestAnimationFrame(() => root.classList.add('shown')); }
      else root.classList.remove('shown');
    } else if (state.overlay === 'downloads' && (keys.has('downloads') || keys.has('addonDownloads'))) render();
  });

  return {
    command(cmd) {
      if (cmd === 'back' || cmd === 'settings') { leave(); return true; }
      rl.command(cmd);
      return true;
    },
  };
}
