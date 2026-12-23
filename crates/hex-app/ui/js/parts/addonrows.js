// Settings > Дополнения: the addon list (a switch and a "…" menu per addon) and the page of one addon.
// Quiet by design: no promo, no store; install is from a file or folder.
import { t, IS_MAC } from '../i18n.js';
import { state, gameById } from '../state.js';
import { downloadText, storeMenuItems } from '../addonstores.js';
import { api } from '../ipc.js';
import { fmtSize } from '../util.js';
import { openMenu } from './menu.js';
import { askText } from './ask.js';
import { toast } from './toast.js';
import { loc, addonById, installFrom, setEnabled, setPermission, grantAndEnable, removeAddon, setSetting, setOverride, clearOverride, runCommand, loadAddons } from '../addons.js';

const provName = (id) => (state.providers.find((p) => p.id === id) || { name: id }).name;
const permLabel = (p) => (p.key === 'net' ? t('addon.perm.net', { host: p.host }) : p.key === 'override' ? t('addon.perm.override', { host: provName(p.host) }) : t('addon.perm.' + p.key));
const permHint = (p) => t('addon.perm.' + p.key + 'Hint');
// "Allow and turn on" covers everything except the two permissions that must be granted one by one (programs, replacing an integration)
const explicitOnly = (p) => p.name === 'launch.exe' || p.key === 'override';
const needsGrant = (a) => a.permissions.some((p) => !p.granted && !explicitOnly(p));

/** `rl` = the settings row list; `show(page)` opens a settings page; `back()` leaves the current one; `rerender()` redraws it. */
export function createAddonPages({ rl, show, back, isDetail, rerender, devEntry }) {
  let cur = null;   // id of the addon on its own page

  const stateText = (a) => (a.devPath && !a.error ? t('addon.dev.from', { p: a.devPath }) : a.error ? t('addon.state.err', { e: a.error }) : loc(a.description) || t(a.enabled ? 'addon.state.on' : 'addon.state.off'));

  function toggle(a) {
    if (a.enabled) return setEnabled(a.id, false).catch(fail);
    if (needsGrant(a)) return openDetail(a.id);   // look at the permissions first
    return setEnabled(a.id, true).catch(fail);
  }

  function fail(e) { console.error(e); toast(t('addon.saveFail')); }

  function openDetail(id, focus) {
    cur = id;
    show('addon');
    if (focus) rl.focusKey(focus);
  }

  function confirmRemove(a) {
    openMenu(rl.el('remove') || rl.el('ad-' + a.id), [
      { label: t('addon.removeDo'), run: async () => { try { await removeAddon(a.id); toast(t('addon.removed')); if (isDetail()) back(); } catch (e) { fail(e); } } },
      { label: t('ask.cancel'), run: () => {} },
    ], { title: t('addon.removeAsk', { n: loc(a.name) }) });
  }

  function rowMenu(a) {
    openMenu(rl.el('ad-' + a.id), [
      { label: t('addon.menu.details'), run: () => openDetail(a.id) },
      { label: t('addon.menu.perms'), run: () => openDetail(a.id, a.permissions.length ? 'perm-0' : null) },
      { label: t('addon.menu.remove'), run: () => confirmRemove(a) },
    ], { title: loc(a.name) });
  }

  async function install() {
    const path = await askText({ title: t('addon.askTitle'), hint: t('addon.askHint'), placeholder: t('addon.askPh'), okLabel: t('addon.askOk'), maxLength: 400 });
    if (!path) return;
    try {
      const r = await installFrom(path);
      toast(r.replaced ? t('addon.updated', { n: loc(r.name), v: r.version }) : t('addon.installed', { n: loc(r.name) }), 5000);
      openDetail(r.id);
    } catch (e) {
      console.error(e);
      toast(t('addon.installFail', { e: String(e && e.message ? e.message : e).slice(0, 140) }), 7000);
    }
  }

  // ---- replacing an integration: the warning is shown every time, and nothing changes without a yes
  function useAddon(p, a, anchor) {
    const ok = a.enabled && a.permissions.some((x) => x.name === 'override:' + p.id && x.granted);
    if (!ok) return toast(t('addon.prov.needOn'), 5000);
    openMenu(anchor, [
      { label: t('addon.prov.yes'), run: () => setOverride(p.id, a.id).catch(fail) },
      { label: t('ask.cancel'), run: () => {} },
    ], { title: t('addon.prov.ask', { p: p.name, n: loc(a.name) }) });
  }

  function providerRows() {
    const rows = [];
    const list = state.providers.filter((p) => p.candidates.length || p.active);
    if (!list.length) return rows;
    rows.push({ key: 'h-int', kind: 'head', label: t('addon.h.integrations') });
    for (const p of list) {
      const key = 'int-' + p.id;
      rows.push({ key, kind: 'action', chev: true, label: p.name, desc: p.fallback || t('addon.integrations.hint'), value: p.active ? loc(p.active.addonName) : t('addon.prov.builtin'),
        run: () => openMenu(rl.el(key), [
          { label: t('addon.prov.builtin'), check: !p.active, run: () => clearOverride(p.id).catch(fail) },
          ...p.candidates.map((c) => ({ label: t('addon.prov.by', { n: loc(c.addonName) }), check: !!p.active && p.active.addon === c.addon, run: () => { const a = addonById(c.addon); if (a) useAddon(p, a, rl.el(key)); } })),
        ], { title: t('addon.prov.pick', { p: p.name }) }) });
    }
    return rows;
  }

  // ---- program folders (launch.exe works only inside the folders the user picked)
  async function addRoot(a) {
    const path = await askText({ title: t('addon.exe.addTitle'), hint: t('addon.exe.addHint'), placeholder: IS_MAC ? '/Users/.../Games' : 'D:\\Games', okLabel: t('lo.save'), maxLength: 240 });
    if (!path) return;
    try { await api.addonsAddExeRoot(a.id, path); await loadAddons(a.id); } catch (e) { console.error(e); toast(t('addon.exe.bad'), 5000); }
  }

  // ---- one declared setting, drawn by Hex (the addon never supplies markup)
  function settingRow(a, f) {
    const v = a.settings[f.key];
    const base = { key: 'set-' + f.key, label: loc(f.label), desc: f.description ? loc(f.description) : '' };
    const save = (val) => setSetting(a.id, f.key, val).catch(fail);
    if (f.type === 'toggle') return { ...base, kind: 'toggle', on: !!v, run: () => save(!v) };
    if (f.type === 'choice') {
      const cur = f.options.find((o) => o.value === v) || f.options[0];
      return { ...base, kind: 'action', chev: true, value: cur ? loc(cur.label) : '', run: () => openMenu(rl.el(base.key), f.options.map((o) => ({ label: loc(o.label), check: o.value === v, run: () => save(o.value) })), { title: base.label }) };
    }
    if (f.type === 'number') {
      return { ...base, kind: 'action', chev: true, value: String(v), run: async () => {
        const s = await askText({ title: base.label, hint: base.desc, okLabel: t('lo.save'), kind: 'number', maxLength: 20, value: String(v) });
        if (s == null) return;
        const n = parseFloat(s.replace(',', '.'));
        if (!Number.isFinite(n)) return toast(t('addon.saveFail'));
        save(n);
      } };
    }
    return { ...base, kind: 'action', chev: true, value: v || '—', run: async () => {
      const s = await askText({ title: base.label, hint: base.desc, okLabel: t('lo.save'), maxLength: f.maxLength || 200, value: v || '' });
      if (s != null) save(s);
    } };
  }

  return {
    list() {
      const rows = [];
      if (!state.addons.length) rows.push({ key: 'none', kind: 'info', label: t('addon.none') + ' ' + t('addon.noneHint') });
      for (const a of state.addons) rows.push({ key: 'ad-' + a.id, kind: 'toggle', label: loc(a.name), desc: stateText(a), on: a.enabled, run: () => toggle(a), more: () => rowMenu(a) });
      if (state.addonBroken.length) rows.push({ key: 'h-broken', kind: 'head', label: t('addon.h.broken') });
      for (const b of state.addonBroken) rows.push({ key: 'bad-' + b.folder, kind: 'action', label: b.folder, desc: b.message, run: () => api.addonsOpenFolder().catch(() => {}) });
      rows.push(...providerRows());
      rows.push({ key: 'install', kind: 'action', label: t('addon.install'),
 desc: t('addon.installHint'), run: install });
      rows.push({ key: 'folder', kind: 'action', label: t('addon.folder'), desc: t('addon.folderHint'), run: () => api.addonsOpenFolder().catch(() => {}) });
      rows.push(devEntry());
      return rows;
    },

    detail() {
      const a = addonById(cur);
      if (!a) return [{ key: 'gone', kind: 'info', label: t('addon.removed') }];
      const rows = [];
      const d = loc(a.description);
      if (d) rows.push({ key: 'desc', kind: 'info', label: d });
      const needs = needsGrant(a);
      if (a.enabled || !needs) rows.push({ key: 'on', kind: 'toggle', label: t('addon.enable'), desc: a.error ? t('addon.state.err', { e: a.error }) : t('addon.enableHint'), on: a.enabled, run: () => setEnabled(a.id, !a.enabled).catch(fail) });
      else rows.push({ key: 'allow', kind: 'action', label: t('addon.allow'), desc: t('addon.allowHint'), run: () => grantAndEnable(a.id).catch(fail) });
      const loads = state.addonDownloads.filter((x) => x.id.startsWith('addon:' + a.id + ':store:'));
      if (loads.length) rows.push({ key: 'h-dl', kind: 'head', label: t('addon.store.h') });
      for (const x of loads) {
        const g = gameById(x.id);
        rows.push({ key: 'dl-' + x.id, kind: 'action', chev: x.actions.length > 0, label: x.title, desc: downloadText(x) + (x.error ? ' · ' + x.error : ''), bar: x.bytesTotal && x.bytesDone != null && !x.finishedAt ? x.bytesDone / x.bytesTotal : null,
          run: () => g && x.actions.length && openMenu(rl.el('dl-' + x.id), storeMenuItems(g), { title: x.title }) });
      }
      rows.push({ key: 'h-perms', kind: 'head', label: t('addon.h.perms') });
      for (const o of a.overrides || []) {
        const p = state.providers.find((x) => x.id === o);
        if (p) rows.push({ key: 'ovr-' + o, kind: 'toggle', label: t('addon.prov.use', { p: p.name }), desc: t('addon.prov.useHint', { p: p.name }), on: !!p.active && p.active.addon === a.id,
          run: () => (p.active && p.active.addon === a.id ? clearOverride(o).catch(fail) : useAddon(p, a, rl.el('ovr-' + o))) });
      }
      if (!a.permissions.length) rows.push({ key: 'noperms', kind: 'info', quiet: true, label: t('addon.noPerms') });
      a.permissions.forEach((p, i) => rows.push({ key: 'perm-' + i, kind: 'toggle', label: permLabel(p), desc: permHint(p), value: p.risk === 'high' ? t('addon.risk.high') : '', on: p.granted, run: () => setPermission(a.id, p.name, !p.granted).catch(fail) }));
      if (a.enabled && a.permissions.some((p) => p.name === 'launch.exe' && p.granted)) {
        rows.push({ key: 'h-exe', kind: 'head', label: t('addon.exe.head') });
        for (const r of a.exeRoots || []) rows.push({ key: 'root-' + r, kind: 'action', label: r, desc: t('addon.exe.rootHint'), run: () => api.addonsRemoveExeRoot(a.id, r).then(() => loadAddons(a.id)).catch(fail) });
        rows.push({ key: 'root-add', kind: 'action', label: t('addon.exe.add'), desc: (a.exeRoots || []).length ? '' : t('addon.exe.none'), run: () => addRoot(a) });
      }
      const cmds = a.enabled && a.hasEntry && a.permissions.some((p) => p.name === 'commands' && p.granted) ? a.contributes.commands || [] : [];
      if (cmds.length) {
        rows.push({ key: 'h-cmd', kind: 'head', label: t('addon.h.commands') });
        for (const c of cmds) rows.push({ key: 'cmd-' + c.id, kind: 'action', label: loc(c.title), run: () => runCommand(a, c) });
      }
      if (a.contributes.settings.length) {
        rows.push({ key: 'h-set', kind: 'head', label: t('addon.h.settings') });
        for (const f of a.contributes.settings) rows.push(settingRow(a, f));
      }
      rows.push({ key: 'h-about', kind: 'head', label: t('addon.h.about') });
      rows.push({ key: 'about-v', kind: 'status', label: t('addon.about.version'), value: a.version });
      rows.push({ key: 'about-a', kind: 'status', label: t('addon.about.author'), value: a.author });
      rows.push({ key: 'about-i', kind: 'status', label: t('addon.about.id'), value: a.id });
      if (a.devPath) rows.push({ key: 'about-d', kind: 'status', label: t('addon.dev.folder'), value: a.devPath });
      rows.push({ key: 'about-s', kind: 'status', label: t('addon.about.storage'), value: fmtSize(a.storageBytes) });
      rows.push({ key: 'remove', kind: 'action', label: t('addon.remove'), desc: t('addon.removeHint'), run: () => confirmRemove(a) });
      return rows;
    },

    openDetail,
    title() { const a = addonById(cur); return a ? loc(a.name) : t('set.cat.addons'); },
    /** The addon page is gone (removed): nothing to show. */
    isGone() { return !addonById(cur); },
    rerender,
  };
}
