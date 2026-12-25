// Downloads (overlay): what is being downloaded, updated or moved now, what waits, what ended. Rows are patched in place, so the
// focus stays while the numbers move. Enter opens the actions the store really supports, and so does the menu key; on a failed row Enter does the one that helps.
import { h, ico } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { state, set, subscribe, gameById, pageFromOverlay, screenFromOverlay, takeOverlayAt } from '../state.js';
import { t } from '../i18n.js';
import { sourceApp } from '../util.js';
import { createRows } from '../parts/rows.js';
import { lostRows } from '../parts/lost.js';
import { emptyPage } from '../parts/empty.js';
import { allDownloads, describe, progressText, downloadMenu, retryAction, isBusy, readDownloads, reloadStores, updatable, updateAll } from '../downloads.js';
import { promptTitle, showLabel, showPrompt } from '../prompts.js';
import { clearStoreDownloads } from '../addonstores.js';
import { cancelSetup } from '../getlauncher.js';
import { readPlan } from '../parts/whendone.js';

export function mountDownloads(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const list = h('div', { class: 'st-list', role: 'list' });
  const sub = h('p', { class: 'st-sub' });
  root.append(back, h('h1', { class: 'st-title' }, t('dl.title')), sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);
  const leave = () => {
    const to = state.downloadsFrom;
    set({ overlay: to && to.overlay, overlayAt: to && to.at, settingsPage: to && to.overlay === 'settings' ? 'downloads' : null });
  };
  // the game's own picture; one that does not load gives its place to the launcher's mark
  const noPic = new Set();
  const picture = (d) => {
    const g = !d.own && !d.store && gameById(d.id), p = g && (g.square || g.icon || g.cover), src = p ? imgUrl(p, 160) : null;
    return src && !noPic.has(src) ? { thumb: src, shape: 'game' } : {};
  };
  list.addEventListener('error', (e) => { if (e.target.matches?.('.st-thumb')) { noPic.add(e.target.getAttribute('src')); render(); } }, true);

  function row(d, sec) {
    const key = sec + d.id;
    const r = { key, kind: 'action', lead: d.store ? 'addon' : d.source, label: d.title, desc: describe(d), ...picture(d) };
    const asks = !d.store && state.prompts.find((p) => p.source === d.source && (p.id === d.id || (!p.id && d.wait === 'yourAnswer')));
    if (asks) return { ...r, desc: promptTitle(asks.kind, asks.source), value: showLabel(asks), run: () => showPrompt(asks) };
    if (d.state === 'failed') { const a = retryAction(d); return a ? { ...r, ...(a.page ? { kind: 'nav' } : {}), value: a.label, chev: !a.label, opens: a.opens, run: () => a.run(rl.el(key)), more: a.more && (() => a.more(rl.el(key))) } : r; }
    if (d.state === 'done' && d.own) return { ...r, value: d.own.open.label, run: d.own.open.run };
    // finished: the game is there, its page is the next step
    const g = d.state === 'done' && gameById(d.id);
    if (g) return { ...r, kind: 'nav', run: () => pageFromOverlay(g.id, d.id) };
    r.value = progressText(d);
    if ((isBusy(d) || d.state === 'paused') && d.bytesTotal) { r.bar = Math.min(1, (d.bytesDone || 0) / d.bytesTotal); r.held = d.state === 'paused'; }
    if (!d.actions.length) return r;
    return { ...r, chev: true, opens: true, run: () => downloadMenu(d, rl.el(key)) };
  }

  let lost = false;   // stays while the list is asked for again
  const retry = () => { readDownloads(); if (!state.dlStores.length) reloadStores(); };

  function rows() {
    const { active, recent } = allDownloads();
    const stuck = recent.filter((d) => d.own && d.state === 'failed');   // a game waits for this launcher
    const now = active.filter((d) => d.state !== 'queued'), next = active.filter((d) => d.state === 'queued');
    const out = [];
    const section = (key, label, items) => { if (items.length) out.push({ key: 'h-' + key, kind: 'head', label }, ...items.map((d) => row(d, key))); };
    // a question about something the store has not begun yet
    const loose = state.prompts.filter((p) => !active.some((d) => d.source === p.source && (d.id === p.id || (!p.id && d.wait === 'yourAnswer'))));
    if (loose.length) out.push({ key: 'h-ask', kind: 'head', label: t('pr.play') }, ...loose.map((p) => ({ key: 'ask' + p.source, kind: 'action', lead: p.source, label: p.title || sourceApp(p.source), desc: promptTitle(p.kind, p.source), value: showLabel(p), run: () => showPrompt(p) })));
    if (stuck.length) { if (!loose.length) out.push({ key: 'h-ask', kind: 'head', label: t('pr.play') }); out.push(...stuck.map((d) => row(d, 'ask'))); }
    section('now', t('dl.now'), now);
    section('next', t('dl.next'), next);
    const all = updatable(next);
    if (all.length > 1) out.splice(out.findIndex((r) => r.key === 'h-next') + 1, 0, { key: 'all', kind: 'action', icon: 'download', label: t('dl.all', { n: all.length }), run: () => updateAll(all, rl.el('all')) });
    section('recent', t('dl.recent'), recent.filter((d) => !stuck.includes(d)));
    if (recent.length) out.push({ key: 'clear', kind: 'action', icon: 'close', label: t('dl.clear'), run: () => { clearStoreDownloads(); if (recent.some((d) => d.own)) cancelSetup(); api.downloadsClear().catch((e) => console.error(e)); } });
    if (state.dlRead !== 'wait') lost = state.dlRead === 'lost';
    if (lost && out.length) out.unshift(...lostRows(t('dl.old'), retry, state.dlRead === 'wait'));
    return out;
  }
  /** What the page says instead of rows. */
  function nothing() {
    const reading = state.dlRead === 'wait';
    if (lost) return { title: t('dl.lost'), hint: t('dl.lostHint'), acts: [{ label: t(reading ? 'store.loading' : 'cat.retry'), run: retry }] };
    if (reading) return { title: t('store.loading'), wait: true };
    return { title: t('dl.none'), hint: t('dl.noneHint'), acts: [{ label: t('fs.library'), run: () => screenFromOverlay({ screen: 'library', segment: 'all' }, null) }] };   // what is installed already needs no download
  }
  function render(animate = false) {
    const out = rows();
    empty.show(out.length ? null : nothing());
    sub.textContent = state.dlAfter ? t('dl.after.set.' + state.dlAfter) : '';
    rl.render(out, { scope: 'downloads', animate });
    for (const r of rl.rows) if (r.bar != null) rl.el(r.key).classList.toggle('held', !!r.held);
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'downloads';
      root.hidden = !on;
      if (on) { if (state.dlRead === 'lost') { lost = true; retry(); } readPlan(); rl.fi = 0; rl.reset(); render(true); const at = takeOverlayAt(); if (at) ['ask', 'now', 'next', 'recent'].forEach((s) => rl.focusKey(s + at)); requestAnimationFrame(() => root.classList.add('shown')); }
      else root.classList.remove('shown');
    } else if (state.overlay === 'downloads' && (keys.has('downloads') || keys.has('dlRead') || keys.has('dlAfter') || keys.has('prompts') || keys.has('addonDownloads') || keys.has('launcherSetup'))) render();
  });

  return {
    command(cmd) {
      if (cmd === 'back' || (cmd === 'accept' && !rl.current() && !empty.btn)) { leave(); return true; }
      if (empty.command(cmd)) return true;
      const r = rl.current();
      if (!rl.command(cmd) && cmd === 'menu' && r && r.opens) r.run();
      return true;
    },
  };
}
