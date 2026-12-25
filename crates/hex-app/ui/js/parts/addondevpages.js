// Settings > Add-ons > For developers: the developer mode switch, add-ons that run from a folder on this PC, their log and their check.
import { t, IS_MAC, IS_LINUX } from '../i18n.js';
import { clockText } from '../util.js';
import { state } from '../state.js';
import { api } from '../ipc.js';
import { openMenu } from './menu.js';
import { askText } from './ask.js';
import { toast } from './toast.js';
import { loc, addonById, loadAddons, removeAddon } from '../addons.js';
import { setDevMode, applyReloads } from '../addondev.js';

const LOG_SHOWN = 100;
const EXAMPLE = IS_MAC ? '/Users/.../my-addon' : IS_LINUX ? '/home/.../my-addon' : 'D:\\addons\\my-addon';
const reason = (e) => String(e && e.message ? e.message : e).slice(0, 160);

/** `show(page)` opens a settings page, `current()` names the one on screen, `details(id)` opens the page of an add-on. */
export function createDevPages({ rl, show, current, rerender, details }) {
  let cur = null;       // the add-on whose log or check is open
  let lines = [], report = null, timer = 0;
  let key = null, keyBad = '';   // the author's key: null until asked, false when there is none

  const fail = (e) => { console.error(e); toast(t('addon.dev.fail', { e: reason(e) }), 7000); };

  async function afterLink(r) {
    await loadAddons(r.id);
    rerender();
    toast(t('addon.dev.linked', { n: loc(r.name) }), 5000);
    details(r.id);
  }
  async function link() {
    const path = await askText({ title: t('addon.dev.linkTitle'), hint: t('addon.dev.linkHint'), placeholder: EXAMPLE, okLabel: t('addon.dev.linkOk'), maxLength: 400 });
    if (!path) return;
    try { await afterLink(await api.addonsDevLink(path)); } catch (e) { fail(e); }
  }
  async function create() {
    const name = await askText({ title: t('addon.dev.newName'), placeholder: 'My add-on', okLabel: t('addon.dev.next'), maxLength: 60 });
    if (!name) return;
    const path = await askText({ title: t('addon.dev.newFolder'), hint: t('addon.dev.newFolderHint'), placeholder: EXAMPLE, okLabel: t('addon.dev.create'), maxLength: 400 });
    if (!path) return;
    try { await afterLink(await api.addonsDevCreate(path, name)); } catch (e) { fail(e); }
  }

  async function reload(a) { try { await applyReloads([await api.addonsDevReload(a.id)]); } catch (e) { fail(e); } }
  async function pack(a) { try { const r = await api.addonsDevPack(a.id); toast(t(r.signed ? 'adu.packed' : 'adu.packedBare', { p: r.folder }), 9000); } catch (e) { fail(e); } }
  async function loadKey() {
    try { key = (await api.addonsDevKey()) || false; keyBad = ''; } catch (e) { key = false; keyBad = reason(e); }
    if (current() === 'addondev') rerender();
  }
  async function makeKey() { try { key = await api.addonsDevKeyCreate(); rerender(); toast(t('adu.keyMade'), 7000); } catch (e) { fail(e); } }
  const keyRow = () => (key ? { key: 'key', kind: 'item', label: t('adu.key'), desc: t('adu.keyFile', { p: key.file }), value: key.fingerprint }
    : { key: 'key', kind: 'action', label: t('adu.keyMake'), desc: keyBad || t('adu.keyMakeHint'), run: keyBad ? loadKey : makeKey });

  // ---- log: asked once a second while its page is open
  async function pollLog() {
    clearTimeout(timer);
    if (current() !== 'addonlog' || state.overlay !== 'settings') return;
    try {
      const fresh = await api.addonsDevLog(cur, lines.length ? lines[0].seq : 0);
      if (fresh.length) { lines = [...fresh.reverse(), ...lines].slice(0, LOG_SHOWN); if (current() === 'addonlog') rerender(); }
    } catch (e) { console.warn('addon log', reason(e)); }
    timer = setTimeout(pollLog, 1000);
  }
  function openLog(id) { cur = id; lines = []; show('addonlog'); pollLog(); }

  async function openCheck(id) {
    cur = id; report = null;
    show('addoncheck');
    try { report = await api.addonsDevCheck(id); } catch (e) { fail(e); report = { ok: false, problems: [] }; }
    if (current() === 'addoncheck') rerender();
  }

  function menu(a) {
    const el = rl.el('dev-' + a.id);
    openMenu(el, [
      { label: t('addon.menu.details'), run: () => details(a.id) },
      { label: t('addon.dev.log'), run: () => openLog(a.id) },
      { label: t('addon.dev.check'), run: () => openCheck(a.id) },
      { label: t('addon.dev.reload'), run: () => reload(a) },
      { label: t('addon.dev.pack'), run: () => pack(a) },
      { label: t('addon.dev.unlink'), sep: true, run: () => openMenu(el, [
        { label: t('ask.cancel'), run: () => {} },
        { label: t('addon.dev.unlink'), run: () => removeAddon(a.id).catch(fail) },
      ], { title: t('addon.dev.unlinkAsk', { n: loc(a.name) }) }) },
    ], { title: loc(a.name) });
  }

  return {
    /** The row on the add-ons page that leads here. */
    entry: () => ({ key: 'dev', kind: 'nav', label: t('set.cat.addondev'), desc: t(state.addonDev ? 'addon.dev.onHint' : 'addon.dev.entryHint'), value: state.addonDev ? t('addon.state.on') : '', run: () => show('addondev') }),

    pages: {
      addondev() {
        const rows = [{ key: 'mode', kind: 'toggle', label: t('addon.dev.mode'), desc: t('addon.dev.modeHint'), on: state.addonDev, run: () => setDevMode(!state.addonDev).then(rerender).catch(fail) }];
        rows.push({ key: 'folder', kind: 'action', label: t('addon.folder'), desc: t('addon.folderHint'), run: () => api.addonsOpenFolder().catch(() => {}) });
        if (!state.addonDev) return rows;
        rows.push({ key: 'new', kind: 'action', label: t('addon.dev.new'), desc: t('addon.dev.newHint'), run: create });
        rows.push({ key: 'link', kind: 'action', label: t('addon.dev.link'), desc: t('addon.dev.linkRowHint'), run: link });
        if (key === null) { key = false; loadKey(); }
        rows.push(keyRow());
        const mine = state.addons.filter((a) => a.devPath);
        if (mine.length) rows.push({ key: 'h-mine', kind: 'head', label: t('addon.dev.mine') });
        for (const a of mine) rows.push({ key: 'dev-' + a.id, kind: 'action', chev: true, label: loc(a.name), desc: a.error || a.devPath, value: t(a.enabled ? 'addon.state.on' : 'addon.state.off'), run: () => menu(a), more: () => menu(a) });
        return rows;
      },
      addonlog() {
        if (!lines.length) return [{ key: 'none', kind: 'item', label: t('addon.dev.logEmpty'), desc: t('addon.dev.logEmptyHint') }];
        const at = (ms) => clockText(new Date(ms), { second: '2-digit' });
        // rows without an action: they take the focus so that a long log scrolls with the keys and the gamepad
        const rows = lines.map((l) => ({ key: 'l-' + l.seq, kind: 'item', label: l.text, desc: at(l.at) + ' · ' + t('addon.dev.lv.' + l.level) + (l.source === 'hex' ? ' · Hex' : '') }));
        rows.push({ key: 'clear', kind: 'action', label: t('addon.dev.logClear'), run: async () => { try { await api.addonsDevLogClear(cur); lines = []; rerender(); } catch (e) { fail(e); } } });
        return rows;
      },
      addoncheck() {
        if (!report) return [{ key: 'wait', kind: 'info', label: t('addon.dev.checking') }];
        const rows = [{ key: 'sum', kind: 'info', label: !report.ok ? t('addon.dev.checkBad') : report.problems.length ? t('addon.dev.checkWarn') : t('addon.dev.checkOk') }];
        report.problems.forEach((p, i) => rows.push({ key: 'p-' + i, kind: 'item', label: p.message, desc: [p.file + (p.line ? ':' + p.line : '') + (p.field ? ' → ' + p.field : ''), p.hint].filter(Boolean).join('  ·  '), value: t(p.level === 'error' ? 'addon.dev.lv.error' : 'addon.dev.lv.warn') }));
        rows.push({ key: 'again', kind: 'action', label: t('addon.dev.checkAgain'), run: () => openCheck(cur) });
        return rows;
      },
    },

    title(page) { const a = addonById(cur); return t('set.cat.' + page) + (page !== 'addondev' && a ? ' · ' + loc(a.name) : ''); },
  };
}
