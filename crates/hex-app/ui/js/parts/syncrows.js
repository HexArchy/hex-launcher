// Settings > Phone and other PCs > Sync between PCs: the switch, the folder, the state and the PCs that share it.
import { midSentence, t } from '../i18n.js';
import { api, onSyncChanged } from '../ipc.js';
import { folderName, pickCloud } from './cloudpick.js';
import { lostRows } from './lost.js';
import { toast } from './toast.js';
import { dateText } from './backuprows.js';
import { fmtLastPlayed } from '../util.js';
import { openMenu } from './menu.js';
import { askNewPassword, askPassword } from './syncpass.js';

const ERRORS = ['noFolder', 'noWrite', 'safety', 'full', 'inHex', 'otherProfile', 'failed', 'askPassword', 'passwordChanged', 'passwordGone', 'notYet'];
const ASKS = ['askPassword', 'passwordChanged'];
const errorText = (e) => { const k = String((e && e.message) || e); return t(k === 'lockWait' ? 'sync.st.wait' : 'sync.e.' + (ERRORS.includes(k) ? k : 'failed')); };

/** `rl` = the settings row list; `show(page)` opens a settings page; `isPage(p)` says whether it is the open one; `rerender()` redraws it. */
export function createSyncPage({ rl, show, isPage, rerender }) {
  let s = null, busy = false, saves = null;   // saves: go they to the other PCs too? null: not known
  let lost = false, reading = false, turn = 0;   // lost: the last look at the state failed

  async function load() {
    const my = ++turn;
    reading = true;
    if (lost) rerender();   // tried again: the row says so
    let bad = false;
    try { const n = await api.syncStatus(); if (my === turn) s = n; } catch (e) { console.error(e); bad = true; }
    if (my !== turn) return;   // a newer answer is there or on its way
    reading = false; lost = bad;
    if (s && s.enabled) await api.savesSettings().then((v) => { saves = v.travelAll; }, (e) => console.error(e));
    rerender();
  }
  onSyncChanged(() => { if (!busy && (isPage('sync') || isPage('data'))) load(); });

  async function act(call) {
    if (busy) return;
    busy = true; rerender();
    try { s = await call(); turn++; lost = reading = false; } catch (e) { console.error(e); toast(errorText(e), 7000); }
    busy = false; rerender();
    if (s && s.enabled && saves == null) load();
  }
  async function flipSaves() {
    saves = !saves; rerender();
    try { await api.savesSet({ travelAll: saves }); } catch (e) { console.error(e); toast(t('toast.saveFail')); load(); }
  }

  const offers = () => (s && s.suggestions) || [];
  /** What helps somebody without a shared folder: this system's own cloud, or a program for systems that have none. */
  const adviceText = () => (s.turnOn ? t('sync.turnOn', { name: s.turnOn }) : s.noCloud && !offers().some((o) => ['syncthing', 'nextcloud'].includes(o.kind)) ? t('sync.noCloud') : '');

  const choose = (path) => act(() => api.syncChoose(path, t('sync.pick')));
  const chooseMenu = (key) => pickCloud({ at: rl.el(key), offers: offers(), folder: s.folder, title: t('sync.pick'), choose });
  const flip = () => (s.enabled ? act(() => api.syncEnable(false)) : s.folder ? act(() => api.syncEnable(true)) : chooseMenu('on'));

  // ---- the password of the folder
  async function enter() {
    if (busy) return;
    const work = (on) => { busy = on; rerender(); };
    try {
      const n = await askPassword(async (p) => { work(true); try { return await api.syncUnlock(p); } finally { work(false); } });
      if (n) { s = n; turn++; lost = reading = false; rerender(); }
    } catch (e) { console.error(e); toast(errorText(e), 7000); }
  }
  async function setPassword(title, hint) {
    const p = await askNewPassword(title, hint);
    if (p) await act(async () => { const n = await api.syncProtect(p); if (!n.error) toast(t('sync.lockDone'), 9000); return n; });
  }
  /** One question before the folder is open again; the way back is first. */
  const openUp = (key, title, note, label) => openMenu(rl.el(key), [{ label: t('ask.cancel'), run: () => {} }, { label, run: () => act(() => api.syncUnprotect()) }], { title, note, full: true });
  const lockMenu = () => openMenu(rl.el('lock'), [
    { label: t('sync.p.change'), run: () => setPassword(t('sync.p.change'), t('sync.p.changeHint')) },
    { label: t('sync.p.off'), run: () => openUp('lock', t('sync.p.offTitle'), t('sync.p.offNote'), t('sync.p.off')) },
  ], { title: t('sync.p.enter') });
  function lockRow() {
    if (ASKS.includes(s.error)) return { key: 'lost', kind: 'action', chev: true, label: t('sync.forgot'), desc: t('sync.lostHint'), run: () => setPassword(t('sync.lostTitle'), t('sync.lostText')) };
    if (s.error === 'passwordGone') return null;
    const desc = !s.protected ? 'sync.lockHint' : s.askAgain ? 'sync.lockAgain' : 'sync.lockOn';
    return { key: 'lock', kind: 'action', chev: true, label: t('sync.p.enter'), desc: t(desc), value: t(s.protected ? 'sync.lockSet' : 'sync.lockNone'), run: () => (s.protected ? lockMenu() : setPassword(t('sync.lock'), t('sync.p.newHint'))) };
  }

  /** One line for the whole state: what is, since when, and the one thing that helps when something is wrong. */
  function stateRow() {
    const again = () => act(() => api.syncNow());
    const row = (label, desc, run = again) => ({ key: 'now', kind: 'action', label, desc, value: s.lastOk ? fmtLastPlayed(s.lastOk) : '', run });
    if (busy || (s.running && !lost)) return { ...row(t('sync.st.run'), ''), value: '' };
    const bad = (e, desc, run, chev = false) => ({ ...row(errorText(e), desc, run), chev, value: s.lastOk ? t('sync.st.last', { d: midSentence(fmtLastPlayed(s.lastOk)) }) : '' });
    if (ASKS.includes(s.error)) return bad(s.error, t(s.error === 'passwordChanged' ? 'sync.act.enterNew' : 'sync.act.enter'), enter, true);   // an old one would open what somebody put back
    if (s.error === 'passwordGone') return bad(s.error, t('sync.act.gone'), () => openUp('now', t('sync.e.passwordGone'), t('sync.p.goneNote'), t('sync.p.goneGo')));
    if (s.error === 'lockWait') return row(t('sync.st.wait'), t('sync.act.wait'));
    if (s.error) return ['noFolder', 'inHex', 'otherProfile'].includes(s.error) ? bad(s.error, t('sync.act.folder'), () => chooseMenu('now'), true) : bad(s.error, t('sync.act.again'));
    if (s.newer) return row(t('sync.st.new'), t('sync.act.new'));
    if (s.away || s.waiting) return row(t('sync.st.wait'), t('sync.act.wait'));
    return row(t(s.lastOk ? 'sync.st.ok' : 'sync.st.soon'), t(s.open ? 'sync.act.open' : 'sync.act.now'));
  }

  return {
    load,
    row: () => ({ key: 'nav-sync', kind: 'nav', label: t('set.cat.sync'), desc: t('sync.rowHint'), value: s ? t(s.enabled ? 'sync.on' : 'sync.off') : lost ? t('set.partFail') : '', run: () => show('sync') }),
    page: () => {
      const bad = lost ? lostRows(t('sync.lost'), load, reading) : [];
      if (!s) return lost ? bad : [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
      const rows = [
        ...(s.enabled ? [] : [{ key: 'intro', kind: 'info', label: t('sync.intro') }]),
        ...bad,
        { key: 'on', kind: 'toggle', label: t('sync.switch'), desc: t(s.enabled && (ASKS.includes(s.error) || (s.protected && s.error !== 'passwordGone')) ? 'sync.switchLocked' : s.enabled ? 'sync.switchOn' : 'sync.switchHint'), on: s.enabled, run: flip },
        ...(s.enabled ? [stateRow()] : []),
      ];
      if (!s.folder && adviceText()) rows.push({ key: 'advice', kind: 'info', quiet: true, label: adviceText() });
      if (s.folder) rows.push({ key: 'folder', kind: 'action', chev: true, label: t('sync.folder'), desc: folderName(offers(), s.folder), run: () => chooseMenu('folder') });
      const lock = s.enabled && lockRow();
      if (lock) rows.push(lock);
      if (s.enabled && saves != null) rows.push({ key: 'saves', kind: 'toggle', label: t('svt.all'), desc: t('svt.allHint'), on: saves, run: flipSaves });
      if (s.enabled) rows.push({ key: 'backups', kind: 'toggle', label: t('sync.backups'), desc: t('sync.backupsHint'), on: s.backups, run: () => act(() => api.syncBackups(!s.backups)) });
      if (s.enabled && s.devices.length) {   // one line for all of them: there is nothing to press
        rows.push({ key: 'pcs', kind: 'status', label: t('sync.pcs'), desc: s.devices.map((d) => (d.label || 'PC') + ': ' + (d.here ? midSentence(t('sync.here')) : dateText(d.at))).join(' · ') });
        if (s.devices.length < 2) rows.push({ key: 'alone', kind: 'info', quiet: true, label: t('sync.alone') });
      }
      rows.push({ key: 'note', kind: 'info', quiet: true, label: t('sync.note') });
      return rows;
    },
  };
}
