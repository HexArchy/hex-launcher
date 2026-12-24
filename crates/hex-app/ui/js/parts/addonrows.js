// Settings > Дополнения: the addon list (A opens an addon, the word at the right says whether it is on, "…" is its menu),
// the page of one addon and its details, updates, and the catalogue when there is one (js/addonupdates.js).
// Quiet by design: no promo, no store; install is from a file or folder.
import { t } from '../i18n.js';
import { state, gameById } from '../state.js';
import { downloadText, storeMenuItems } from '../addonstores.js';
import { api } from '../ipc.js';
import { fmtSize } from '../util.js';
import { openMenu } from './menu.js';
import { awayRows } from './rows.js';
import { askText } from './ask.js';
import { toast } from './toast.js';
import { lostRows } from './lost.js';
import { readyFor, watched, lookNow, setLooks, update, updateAll, withYes } from '../addonupdates.js';
import { loc, addonById, stopText, artUrl, installFrom, installed, setEnabled, setPermission, grantAndEnable, removeAddon, setSetting, setOverride, clearOverride, runCommand, loadAddons } from '../addons.js';

const provName = (id) => (state.providers.find((p) => p.id === id) || { name: id }).name;
const permLabel = (p) => (p.key === 'net' ? t('addon.perm.net', { host: p.host }) : p.key === 'override' ? t('addon.perm.override', { host: provName(p.host) }) : t('addon.perm.' + p.key));
const permHint = (p) => t('addon.perm.' + p.key + 'Hint');
// "Allow and turn on" covers everything except the two permissions that must be granted one by one (programs, replacing an integration)
const explicitOnly = (p) => p.name === 'launch.exe' || p.key === 'override';
/** The picture of an add-on, or the first letter of its name. */
const face = (name, picture) => ({ shape: 'addon', ...(picture ? { thumb: picture } : { letter: [...loc(name)][0].toUpperCase() }) });
const faceOf = (a) => face(a.name, a.icon ? artUrl(a.id, a.icon) : null);
const card = (a, picture) => ({ key: 'card', kind: 'card', ...(picture === undefined ? faceOf(a) : face(a.name, picture)), label: loc(a.description), desc: t('adu.by', { a: a.author, v: a.version }) });
const permText = (p, i) => ({ key: 'perm-' + i, kind: 'item', label: permLabel(p), desc: permHint(p), value: p.risk === 'high' ? t('addon.risk.high') : '' });
const needsGrant = (a) => a.permissions.some((p) => !p.granted && !explicitOnly(p));

/** `rl` = the settings row list; `show(page)` opens a settings page; `back()` leaves the current one; `rerender()` redraws it. */
export function createAddonPages({ rl, current, show, openHere, back, isDetail, rerender, devEntry }) {
  let cur = null;   // id of the addon on its own page
  let looking = false, updating = false;   // a check or an update is on its way
  let cat = null, catLost = false, one = null, oneLost = false, oneId = null;   // the catalogue, and the entry whose page is open

  const stateText = (a) => (a.stopped ? stopText(a.stopped) : readyFor(a.id) ? t('adu.has', { v: readyFor(a.id).to }) : a.devPath && !a.error ? t('addon.dev.from', { p: a.devPath }) : a.error ? t('addon.state.err', { e: a.error }) : loc(a.description));

  function toggle(a) {
    if (a.enabled) return setEnabled(a.id, false).catch(fail);
    if (needsGrant(a)) return openDetail(a.id);   // look at the permissions first
    return setEnabled(a.id, true).catch(fail);
  }

  function fail(e) { console.error(e); toast(t('toast.saveFail')); }
  function installFail(e) {
    const why = String(e && e.message ? e.message : e);
    toast(why.startsWith('stopped:') ? stopText(why.slice(8)) : t('addon.installFail', { e: why.slice(0, 140) }), 7000);
  }

  const aboutRows = (a, up) => [
    { key: 'h-about', kind: 'head', label: t('addon.h.about') },
    ...(loc(a.whatsNew) && !up ? [{ key: 'new', kind: 'item', label: t('adu.new'), desc: loc(a.whatsNew) }] : []),
    { key: 'more', kind: 'nav', label: t('adu.more'), desc: t('adu.moreHint'), run: () => show('addonmore') },
    ...awayRows([{ key: 'remove', label: t('addon.removeIt', { n: loc(a.name) }), desc: t('addon.removeHint'), run: () => confirmRemove(a) }]),
  ];

  function openDetail(id, focus) {
    cur = id;
    show('addon');
    if (focus) rl.focusKey(focus);
  }

  function confirmRemove(a) {
    openMenu(rl.el('remove') || rl.el('ad-' + a.id), [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('addon.removeDo'), run: async () => { try { await removeAddon(a.id); toast(t('addon.removed')); if (isDetail()) back(); } catch (e) { fail(e); } } },
    ], { title: t('addon.removeAsk', { n: loc(a.name) }) });
  }

  function rowMenu(a) {
    openMenu(rl.el('ad-' + a.id), [
      ...(a.stopped ? [] : [{ label: t(a.enabled ? 'addon.menu.off' : 'addon.menu.on'), run: () => toggle(a) }, { label: t('addon.menu.perms'), run: () => openDetail(a.id, a.permissions.length ? 'perm-0' : null) }]),
      { label: t('addon.menu.remove'), run: () => confirmRemove(a) },
    ], { title: loc(a.name) });
  }

  async function install() {
    const path = await askText({ title: t('addon.askTitle'), hint: t('addon.askHint'), placeholder: t('addon.askPh'), okLabel: t('addon.askOk'), maxLength: 400 });
    if (!path) return;
    try {
      const r = await withYes((older, other) => installFrom(path, older, other));
      if (!r) return;
      toast(r.replaced ? t('addon.updated', { n: loc(r.name), v: r.version }) : t('addon.installed', { n: loc(r.name) }), 5000);
      openDetail(r.id);
    } catch (e) {
      console.error(e);
      installFail(e);
    }
  }

  // ---- updates and the catalogue
  async function look() {
    if (looking) return;
    looking = true; rerender();
    try { await lookNow(); } catch (e) { fail(e); }
    looking = false; rerender();
  }
  async function busy(run) {
    if (updating) return;
    updating = true; rerender();
    try { await run(); } finally { updating = false; rerender(); }
  }
  const takeOne = (r) => busy(async () => { await update(r, permLabel); });

  async function readCatalog(pressed) {
    catLost = false; if (pressed) rerender();
    try {
      cat = await api.addonsCatalog(pressed);
      if ((await api.addonsList()).some((a) => a.stopped && (addonById(a.id) || {}).enabled)) await loadAddons();   // the catalogue brought a stop
    } catch (e) { console.error(e); catLost = !cat; }
    if (current() === 'addoncat') rerender();
  }
  async function openEntry(id) {
    const again = oneId === id && oneLost;
    oneId = id; one = null; oneLost = false;
    if (again) rerender(); else show('addonnew');
    try { const p = await api.addonsCatalogOpen(id); if (oneId === id) one = p; } catch (e) { console.error(e); if (oneId === id) oneLost = true; }
    if (current() === 'addonnew') rerender();
  }
  async function installEntry(p) {
    try {
      const r = await withYes((older, other) => api.addonsCatalogInstall(p.id, older, other));
      if (!r) return;
      await installed(r);
      cat = null;
      toast(t('addon.installed', { n: loc(r.name) }), 5000);
      openHere(r.id);
    } catch (e) { console.error(e); installFail(e); }
  }

  // ---- replacing an integration: the warning is shown every time, and nothing changes without a yes
  function useAddon(p, a, anchor) {
    const ok = a.enabled && a.permissions.some((x) => x.name === 'override:' + p.id && x.granted);
    if (!ok) return toast(t('addon.prov.needOn'), 5000);
    openMenu(anchor, [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('addon.prov.yes'), run: () => setOverride(p.id, a.id).catch(fail) },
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
    const path = await askText({ title: t('addon.exe.addTitle'), hint: t('addon.exe.addHint'), placeholder: t('addon.exe.addPh'), okLabel: t('lo.save'), maxLength: 240 });
    if (!path) return;
    try { await api.addonsAddExeRoot(a.id, path); await loadAddons(a.id); } catch (e) { console.error(e); toast(t('addon.exe.bad'), 7000); }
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
        if (!Number.isFinite(n)) return toast(t('toast.saveFail'));
        save(n);
      } };
    }
    return { ...base, kind: 'action', chev: true, value: v || '—', run: async () => {
      const s = await askText({ title: base.label, hint: base.desc, okLabel: t('lo.save'), maxLength: f.maxLength || 200, value: v || '', empty: true });
      if (s != null) save(s);
    } };
  }

  return {
    /** `more`: rows of the settings that stand on this page too; `lost`: what stands for the add-ons when they could not be read. */
    list(more, lost) {
      const rows = [...(lost || [])];
      if (!lost && !state.addons.length) rows.push({ key: 'none', kind: 'info', label: t('addon.none') + ' ' + t('addon.noneHint') });
      for (const a of state.addons) {
        rows.push({ key: 'ad-' + a.id, kind: 'nav', ...faceOf(a), label: loc(a.name), desc: stateText(a), value: a.stopped ? '' : t(a.enabled ? 'addon.state.on' : 'addon.state.off'), run: () => openDetail(a.id), more: () => rowMenu(a) });
      }
      if (watched().length) rows.push({ key: 'upd', kind: 'nav', icon: 'download', label: t('set.cat.addonupd'), desc: t('adu.rowHint'), value: state.addonUpdates.ready.length ? String(state.addonUpdates.ready.length) : '', run: () => show('addonupd') });
      if (state.addonUpdates.catalog) rows.push({ key: 'cat', kind: 'nav', icon: 'bag', label: t('set.cat.addoncat'), desc: t('adu.catHint'), run: () => { show('addoncat'); readCatalog(false); } });
      if (state.addonBroken.length) rows.push({ key: 'h-broken', kind: 'head', label: t('addon.h.broken') });
      for (const b of state.addonBroken) rows.push({ key: 'bad-' + b.folder, kind: 'action', label: b.folder, desc: b.message, run: () => api.addonsOpenFolder().catch(() => {}) });
      rows.push(...providerRows());
      rows.push({ key: 'h-more', kind: 'head', label: t('addon.h.more') });
      rows.push({ key: 'install', kind: 'action', label: t('addon.install'), desc: t('addon.installHint'), run: install }, ...more, devEntry());
      return rows;
    },

    detail() {
      const a = addonById(cur);
      if (!a) return [{ key: 'gone', kind: 'info', label: t('addon.removed') }];
      const rows = [];
      rows.push(card(a));
      const needs = needsGrant(a), up = readyFor(a.id);
      if (!a.fingerprint && !a.devPath && !a.enabled && needs) rows.push({ key: 'bare', kind: 'info', label: t('adu.unsignedWarn') });
      if (up) rows.push({ key: 'up', kind: 'action', label: t('adu.to', { v: up.to }), desc: loc(up.whatsNew), value: updating ? t('adu.working') : up.asks.length ? t('adu.wants') : '', run: () => takeOne(up) });
      if (a.stopped) {   // nothing to switch or to allow: what happened, a repaired version when there is one, and the way out
        rows.splice(1, 0, { key: 'stop', kind: 'info', label: stopText(a.stopped) + '. ' + t('adu.stopHint') });
        return [...rows.filter((r) => r.key !== 'bare'), ...aboutRows(a, up)];
      }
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
      return [...rows, ...aboutRows(a, up)];
    },

    pages: {
      /** Rows without an action take the focus, so that a page longer than the screen scrolls with the keys and the gamepad. */
      addonmore() {
        const a = addonById(cur);
        if (!a) return [{ key: 'gone', kind: 'info', label: t('addon.removed') }];
        return [
          { key: 'v', kind: 'item', label: t('addon.about.version'), value: a.version },
          { key: 'a', kind: 'item', label: t('addon.about.author'), desc: t('adu.authorHint'), value: a.author },
          ...(a.devPath ? [] : [{ key: 'k', kind: 'item', label: t('adu.sign'), desc: t(a.fingerprint ? 'adu.signHint' : 'adu.unsignedHint'), value: a.fingerprint || t('adu.unsigned') }]),
          ...(a.fingerprint ? [{ key: 'u', kind: 'item', label: t('adu.from'), value: a.updateHost || t(state.addonUpdates.catalog ? 'adu.fromCat' : 'adu.fromNone') }] : []),
          { key: 'i', kind: 'item', label: t('addon.about.id'), value: a.id },
          ...(a.devPath ? [{ key: 'd', kind: 'item', label: t('addon.dev.folder'), desc: a.devPath }] : []),
          { key: 's', kind: 'item', label: t('addon.about.storage'), value: fmtSize(a.storageBytes) },
        ];
      },

      addonupd() {
        const { ready, on } = state.addonUpdates, rows = [], easy = ready.filter((r) => !r.asks.length);
        if (easy.length > 1) rows.push({ key: 'all', kind: 'action', label: t('adu.all'), value: updating ? t('adu.working') : String(easy.length), run: () => busy(updateAll) });
        for (const r of ready) {
          const a = addonById(r.id);
          if (a) rows.push({ key: 'up-' + r.id, kind: 'action', ...faceOf(a), label: loc(r.name) + ' ' + r.to, desc: loc(r.whatsNew), value: updating ? '' : t(r.asks.length ? 'adu.wants' : 'adu.do'), run: () => takeOne(r), more: () => openDetail(r.id) });
        }
        if (!ready.length) rows.push({ key: 'none', kind: 'info', label: t('adu.nothing') });
        rows.push({ key: 'look', kind: 'action', label: t('adu.look'), value: looking ? t('adu.looking') : '', run: look });
        rows.push({ key: 'daily', kind: 'toggle', label: t('adu.daily'), desc: t(state.addonUpdates.catalog ? 'adu.dailyCat' : 'adu.dailyHint'), on, run: () => setLooks(!on).then(rerender).catch(fail) });
        return rows;
      },

      addoncat() {
        if (catLost) return lostRows(t('adu.catLost'), () => readCatalog(true));
        if (!cat) return [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
        if (!cat.length) return [{ key: 'none', kind: 'action', label: t('adu.catEmpty'), run: () => readCatalog(true) }];
        return cat.map((c) => { const a = addonById(c.id); return { key: 'c-' + c.id, kind: 'nav', ...(a ? faceOf(a) : face(c.name)), label: loc(c.name), desc: loc(c.description) || c.author, value: a ? t('adu.catHave') : '', run: () => (a ? openHere(c.id) : openEntry(c.id)) }; });
      },

      /** An add-on of the catalogue before it is installed: all of this comes from its signed package. */
      addonnew() {
        if (oneLost) return lostRows(t('adu.newLost'), () => openEntry(oneId));
        if (!one) return [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
        const rows = [card(one, one.picture)];
        rows.push(one.installed ? { key: 'go', kind: 'nav', label: t('adu.openIt'), run: () => openHere(one.id) } : { key: 'go', kind: 'action', label: t('adu.install'), desc: t('adu.installHint'), run: () => installEntry(one) });
        if (one.permissions.length) rows.push({ key: 'h-perms', kind: 'head', label: t('adu.needs') }, ...one.permissions.map(permText));
        rows.push({ key: 'h-about', kind: 'head', label: t('addon.h.about') });
        if (loc(one.whatsNew)) rows.push({ key: 'new', kind: 'item', label: t('adu.new'), desc: loc(one.whatsNew) });
        rows.push({ key: 'k', kind: 'item', label: t('adu.sign'), desc: t('adu.signHint'), value: one.fingerprint });
        return rows;
      },
    },

    openDetail,
    title(page) {
      if (page === 'addonnew') return one ? loc(one.name) : t('set.cat.addoncat');
      if (page === 'addonupd' || page === 'addoncat') return t('set.cat.' + page); const a = addonById(cur); return a ? loc(a.name) : t('set.cat.addons'); },
    /** The addon page is gone (removed): nothing to show. */
    isGone() { return !addonById(cur); },
    rerender,
  };
}
