// Settings > Data and backup > Sync between PCs: the switch, the folder, the state and the PCs that share it.
import { t } from '../i18n.js';
import { api, onSyncChanged } from '../ipc.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';
import { dateText } from './backuprows.js';

const ERRORS = ['noFolder', 'noWrite', 'safety', 'inHex', 'otherProfile', 'failed'];
const errorText = (e) => { const k = String((e && e.message) || e); return t('sync.e.' + (ERRORS.includes(k) ? k : 'failed')); };

/** iCloud Drive's folder has a name nobody knows; the other clouds of a Mac lie side by side in one folder. */
export const folderText = (p) => String(p).replace(/^.*\/com~apple~CloudDocs/, 'iCloud Drive').replace(/^.*\/Library\/CloudStorage\//, '');

/** `rl` = the settings row list; `show(page)` opens a settings page; `isPage(p)` says whether it is the open one; `rerender()` redraws it. */
export function createSyncPage({ rl, show, isPage, rerender }) {
  let s = null, busy = false;

  async function load() {
    try { s = await api.syncStatus(); } catch (e) { console.error(e); }
    rerender();
  }
  onSyncChanged(() => { if (!busy && (isPage('sync') || isPage('data'))) load(); });

  async function act(call) {
    if (busy) return;
    busy = true; rerender();
    try { s = await call(); } catch (e) { console.error(e); toast(errorText(e), 7000); }
    busy = false; rerender();
  }

  const offers = () => (s && s.suggestions) || [];
  /** A cloud's own name instead of a path nobody knows ("iCloud Drive" lies in "com~apple~CloudDocs"). */
  function folderText(p) {
    const o = offers().find((x) => p === x.path || (p.startsWith(x.path) && /[\\/]/.test(p[x.path.length])));
    return o ? o.name + p.slice(o.path.length) : p;
  }
  /** Two folders with one name are told apart by their place. */
  const offerText = (o) => (offers().filter((x) => x.name === o.name).length > 1 ? `${o.name} · ${o.path}` : o.name) + (o.inUse ? ` · ${t('sync.inUse')}` : '');
  /** What helps somebody without a shared folder: this system's own cloud, or a program for systems that have none. */
  const adviceText = () => (s.turnOn ? t('sync.turnOn', { name: s.turnOn }) : s.noCloud && !offers().some((o) => ['syncthing', 'nextcloud'].includes(o.kind)) ? t('sync.noCloud') : '');

  const choose = (path) => act(() => api.syncChoose(path, t('sync.pick')));
  function chooseMenu(key) {
    const list = offers().map((o) => ({ label: offerText(o), check: o.path === s.folder, run: () => choose(o.path) }));
    if (!list.length) return choose(null);
    openMenu(rl.el(key), [...list, { label: t('sync.other'), run: () => choose(null) }], { title: t('sync.pick') });
  }
  const flip = () => (s.enabled ? act(() => api.syncEnable(false)) : s.folder ? act(() => api.syncEnable(true)) : chooseMenu('on'));

  const stateText = () => (busy || s.running ? t('set.d.working') : s.lastOk ? t('sync.last', { d: dateText(s.lastOk) }) : '');

  return {
    load,
    dataRow: () => ({ key: 'bk-sync', kind: 'nav', label: t('set.cat.sync'), desc: t('sync.rowHint'), value: s ? t(s.enabled ? 'sync.on' : 'sync.off') : '', run: () => show('sync') }),
    page: () => {
      if (!s) return [{ key: 'wait', kind: 'info', label: t('set.d.working') }];
      const rows = [
        { key: 'intro', kind: 'info', label: t('sync.intro') },
        { key: 'on', kind: 'toggle', label: t('sync.switch'), desc: t('sync.switchHint'), on: s.enabled, run: flip },
      ];
      if (!s.folder && adviceText()) rows.push({ key: 'advice', kind: 'info', quiet: true, label: adviceText() });
      if (s.folder) rows.push({ key: 'folder', kind: 'action', chev: true, label: t('sync.folder'), desc: folderText(s.folder), run: () => chooseMenu('folder') });
      if (s.enabled) {
        rows.push({ key: 'now', kind: 'action', label: t('sync.now'), desc: s.error ? errorText(s.error) : t('sync.nowHint'), value: stateText(), run: () => act(() => api.syncNow()) });
        if (s.away) rows.push({ key: 'away', kind: 'info', quiet: true, label: t('sync.away', { n: s.away }) });
        if (s.waiting) rows.push({ key: 'waiting', kind: 'info', quiet: true, label: t('sync.waiting', { n: s.waiting }) });
        if (s.newer) rows.push({ key: 'newer', kind: 'info', quiet: true, label: t('sync.newer') });
        if (s.devices.length) {
          rows.push({ key: 'h-pcs', kind: 'head', label: t('sync.pcs') });
          s.devices.forEach((d, i) => rows.push({ key: 'pc-' + i, kind: 'status', label: d.label || 'PC', desc: d.here ? t('sync.here') : t('sync.seen', { d: dateText(d.at) }) }));
          if (s.devices.length < 2) rows.push({ key: 'alone', kind: 'info', quiet: true, label: t('sync.alone') });
        }
      }
      if (s.enabled) rows.push({ key: 'backups', kind: 'toggle', label: t('sync.backups'), desc: t('sync.backupsHint'), on: s.backups, run: () => act(() => api.syncBackups(!s.backups)) });
      rows.push({ key: 'note', kind: 'info', quiet: true, label: t('sync.note') });
      return rows;
    },
  };
}
