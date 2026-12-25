// Settings > System > Backups: make a backup, the list of them, and one backup with what is in it and what restoring would change.
// Nothing is changed before "Restore" is pressed and confirmed. Sync between PCs: syncrows.js.
import { t, plural, locale, cap } from '../i18n.js';
import { state, set } from '../state.js';
import { api } from '../ipc.js';
import { clockOpts, fmtSize, fmtPlaytime, gamesCountText } from '../util.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';
import { withBackupPin } from '../family.js';
import { saveWhen } from './savetext.js';

const PARTS = ['library', 'settings', 'wishlist', 'options'];
const ERRORS = ['tooBig', 'damaged', 'notOurs', 'newer', 'unreadable', 'safety', 'failed'];
const sizeText = (b) => (b < 1048576 ? t('bk.kb', { n: Math.max(1, Math.round(b / 1024)) }) : fmtSize(b));
const n = (key, count) => t('bk.count', { n: count, w: plural(key, count) });
/** A date inside a sentence; as a name of its own a backup is called by saveWhen(). */
export const dateText = (at) => new Date(at * 1000).toLocaleString(locale(), { day: 'numeric', month: 'short', year: 'numeric', ...clockOpts() });
export const backupError = (e) => { const k = String((e && e.message) || e); return t('bk.e.' + (ERRORS.includes(k) ? k : 'failed')); };

/** `rl` = the settings row list; `show(page)` opens a settings page; `isPage(p)` says whether it is the open one; `rerender()` redraws it. */
export function createBackupPages({ rl, show, isPage, rerender }) {
  let listFailed = false, asking = false;
  let list = [], busy = '', cur = null, info = null, error = '', shut = false, replace = false;
  const chosen = new Set();

  async function load() {
    const again = asking = listFailed;
    if (again) rerender();   // tried again: the row says so
    try { list = await api.backupList(); listFailed = false; } catch (e) { console.error(e); listFailed = true; if (again) toast(t('bk.listFail')); }
    asking = false;
    rerender();
  }

  async function make() {
    if (busy) return;
    busy = 'make'; rerender();
    try { await api.backupCreate(); toast(t('bk.made')); } catch (e) { console.error(e); toast(t('bk.makeFail')); }
    busy = '';
    await load();
  }

  async function openOne(b) {
    show('restoreone');
    await preview(b);
  }
  async function preview(b) {
    cur = b; info = null; error = ''; shut = false; replace = false; chosen.clear();
    if (isPage('restoreone')) rerender();
    try {
      const p = await withBackupPin((pin) => api.backupPreview(b.name, pin));
      if (cur !== b) return;
      info = p; shut = !p;
      if (p) p.parts.forEach((x) => chosen.add(x));
    } catch (e) { console.error(e); if (cur !== b) return; error = backupError(e); }
    if (isPage('restoreone')) { rl.reset(); rerender(); }
  }

  async function restore() {
    if (busy || !cur) return;
    busy = 'restore'; rerender();
    try {
      const r = await withBackupPin((pin) => api.backupRestore(cur.name, [...chosen], replace, pin));
      if (!r) { busy = ''; rerender(); return; }
      busy = 'done'; rerender();   // still busy: the page starts again in a moment
      toast(t('bk.done'), 4000);
      set({ settings: { ...r.settings } });
      setTimeout(() => location.reload(), 1200);   // language and size are applied once, at start
    } catch (e) { console.error(e); toast(backupError(e), 7000); busy = ''; rerender(); }
  }

  const ask = () => openMenu(rl.el('do'), [{ label: t('ask.cancel'), run: () => {} }, { label: t('bk.do'), run: restore }], { title: t(replace ? 'bk.askReplace' : 'bk.askMerge') });

  function partText(p) {
    if (p === 'settings') return t('bk.p.settingsHint');
    if (p === 'wishlist') return gamesCountText(info.wishlist);
    if (p === 'options') return gamesCountText(info.options);
    const c = info.library || {};
    return [gamesCountText(c.games || 0), c.favorites && t('bk.fav', { n: c.favorites }), c.statuses && t('bk.status', { n: c.statuses }), c.collections && n('u.collection', c.collections),
      c.playSecs >= 60 && t('bk.played', { t: fmtPlaytime(c.playSecs) }), c.custom && t('bk.custom', { n: c.custom }), c.customMissing && t('bk.customMissing', { n: c.customMissing }),
      info.looks && t('bk.looks', { n: info.looks }), info.looksMissing && t('bk.looksMissing', { n: info.looksMissing })].filter(Boolean).join(' · ');
  }

  /** What the way of restoring does to the chosen parts. */
  function effectText(all) {
    const e = all ? info.replace : info.merge, lib = chosen.has('library') && info.library;
    const out = lib ? [e.games && t('bk.ef.games', { n: e.games }), e.collectionsAdded && t('bk.ef.colAdd', { n: e.collectionsAdded }), e.customAdded && t('bk.ef.cusAdd', { n: e.customAdded })] : [];
    if (!all) return cap([...out.filter(Boolean), t('bk.ef.keeps')].join(' · '));
    if (lib) out.push(e.gamesLosing && t('bk.ef.lose', { n: e.gamesLosing }), e.collectionsRemoved && t('bk.ef.colDel', { n: e.collectionsRemoved }), e.customRemoved && t('bk.ef.cusDel', { n: e.customRemoved }));
    if (chosen.has('wishlist')) out.push(info.wishlistRemoved && t('bk.ef.wishDel', { n: info.wishlistRemoved }));
    return cap(out.filter(Boolean).join(' · ') || t('bk.ef.same'));
  }

  /** The own games the chosen way brings in, with what each would start: a backup from somebody else can name any program. */
  function ownRows() {
    const own = chosen.has('library') ? (replace ? info.replace : info.merge).own : [];
    if (!own.length) return [];
    const cut = (s, max) => (s.length > max ? s.slice(0, max) + t('bk.own.more', { n: s.length - max }) : s);
    const cmd = (g) => [g.program, ...g.args].map((a) => (/\s/.test(a) || !a ? `"${a}"` : a)).join(' ');
    return [{ key: 'h-own', kind: 'head', label: t('bk.own') }, { key: 'own-hint', kind: 'info', quiet: true, label: t('bk.own.hint') },
      ...own.map((g, i) => ({ key: 'own-' + i, kind: 'item', label: cut(g.title || t('bk.own.noName'), 120), desc: cut(cmd(g), 900) }))];
  }

  const dir = () => { const d = (state.env && state.env.dataDir) || ''; return d + (/^[/~]/.test(d) ? '/backups' : '\\backups'); };
  const openFolder = () => api.backupOpenFolder().catch((e) => { console.error(e); toast(t('bk.folderFail', { dir: dir() })); });
  const toggle = (p) => { if (chosen.has(p)) chosen.delete(p); else chosen.add(p); rerender(); };
  const pick = (v) => { replace = v; rerender(); };

  return {
    load,
    /** How many there are, for the row that leads here. */
    count: () => (list.length ? String(list.length) : ''),
    /** The page of the backups; `more`: the rows of what else is copied. */
    rows: (more = []) => [
      { key: 'bk-make', kind: 'action', desc: t('bk.makeHint'), value: busy === 'make' ? t('set.d.working') : '', run: make },
      ...more,
      { key: 'h-list', kind: 'head', label: t('sys.copies') },
      ...(listFailed ? [{ key: 'again', kind: 'action', label: t('bk.listFail'), value: t(asking ? 'store.loading' : 'cat.retry'), run: load }] : list.length ? [] : [{ key: 'none', kind: 'info', label: t('bk.none') }]),
      ...list.map((b) => ({ key: 'b-' + b.name, kind: 'nav', label: saveWhen(b.at), desc: t(b.shared ? 'bk.shared' : b.auto ? 'bk.auto' : 'sv.k.manual'), value: sizeText(b.size), run: () => openOne(b) })),
      { key: 'folder', kind: 'action', desc: list.length ? t('bk.folderHint') : '', run: openFolder },
      { key: 'note', kind: 'info', quiet: true, label: t('bk.note') },
    ],
    pages: {
      restoreone: () => {
        if (error) return [{ key: 'err', kind: 'info', label: error }, { key: 'again', kind: 'action', label: t('cat.retry'), run: () => preview(cur) }, { key: 'folder', kind: 'action', label: t('bk.folder'), run: openFolder }];
        if (shut) return [{ key: 'shut', kind: 'info', label: t('bk.pinNeed') }, { key: 'pin', kind: 'action', locked: true, label: t('bk.pinGive'), run: () => preview(cur) }];
        if (!info) return [{ key: 'wait', kind: 'info', label: t('bk.reading') }];
        const parts = PARTS.filter((p) => info.parts.includes(p));
        const rows = [{ key: 'from', kind: 'info', quiet: true, label: [info.version && t('bk.from', { v: info.version }), info.profile && t('bk.profile', { n: info.profile })].filter(Boolean).join(' · ') || t('bk.oldFile') }];
        for (const p of parts) rows.push({ key: 'p-' + p, kind: 'toggle', label: t('bk.p.' + p), desc: partText(p), on: chosen.has(p), run: () => toggle(p) });
        if (parts.some((p) => p !== 'settings')) rows.push(
          { key: 'h-how', kind: 'head', label: t('bk.how') },
          { key: 'merge', kind: 'radio', label: t('bk.merge'), desc: effectText(false), on: !replace, run: () => pick(false) },
          { key: 'replace', kind: 'radio', label: t('bk.replace'), desc: effectText(true), on: replace, run: () => pick(true) },
        );
        rows.push(...ownRows());
        if (chosen.size) rows.push({ key: 'do', kind: 'action', label: t('bk.do'), desc: t('bk.doHint'), value: busy === 'restore' ? t('set.d.working') : '', run: ask });
        const notes = [info.lock && t(info.lock === 'child' ? 'bk.lockChild' : 'bk.lockPin'), info.unknown + info.skipped > 0 && t('bk.unknown'), info.sync && t('bk.syncNote')].filter(Boolean);
        if (notes.length) rows.push({ key: 'notes', kind: 'info', quiet: true, label: notes.join(' ') });
        return rows;
      },
    },
    title: () => (cur ? saveWhen(cur.at) : t('set.cat.backups')),
  };
}
