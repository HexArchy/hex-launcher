// Settings: PS5-style full-screen list. Root = categories, each opens a page of rows (toggle / radio / action / note).
// Rows are keyed and updated in place, so switches animate and focus survives live updates (download progress, scans).
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, launcherFound } from '../state.js';
import { patchSettings, refresh, installComponent, cancelComponent, removeComponent, setLauncherEnabled, setAutostart, loadAccounts } from '../actions.js';
import { accountModel, runAccountAction, sortAccounts } from '../parts/accounts.js';
import { openMenu } from '../parts/menu.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { launcherMark } from '../parts/launchermark.js';
import { saveShopSettings } from '../shop.js';
import { sourceName, plainError } from '../util.js';
import { UI_SCALES } from '../scale.js';
import { t, plural } from '../i18n.js';

const AI = 'realesrgan';
const KNOWN = ['steam', 'epic', 'ea', 'riot', 'gog', 'ubisoft', 'battlenet'];
const LANGS = ['auto', 'ru', 'en'];
const REGIONS = ['RU', 'KZ', 'BY', 'UA', 'TR', 'AR', 'US', 'DE', 'PL'];   // DE stands for the euro zone
const regionName = (r) => { try { return new Intl.DisplayNames([document.documentElement.lang || 'ru'], { type: 'region' }).of(r) + (r === 'DE' ? ' (EUR)' : ''); } catch { return r; } };
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : l === 'ru' ? 'Русский' : 'English');   // endonyms stay as they are

export function mountSettings(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => goBack() }, ico('back'));
  const title = h('h1', { class: 'st-title' }, t('set.title'));
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(back, title, list);

  let page = null, fi = 0, rootFi = 0, sig = '', scanning = false;
  const rescan = async () => { if (scanning) return; scanning = true; render(); try { await api.detectLaunchers(); } catch (e) { console.error(e); } scanning = false; render(); };
  const els = new Map();   // key -> element of the current page

  const onComp = () => state.components[AI] || null;
  const goBack = () => { if (page) { page = null; fi = rootFi; render(true); } else set({ overlay: null }); };
  const open = (p) => { rootFi = fi; page = p; fi = 0; render(true); };

  // ---- page definitions
  const pages = {
    root: () => [
      nav('launchers', 'set.cat.launchers', 'set.cat.launchersHint'),
      nav('accounts', 'set.cat.accounts', 'set.cat.accountsHint'),
      nav('shop', 'set.cat.shop', 'set.cat.shopHint'),
      nav('pictures', 'set.cat.pictures', 'set.cat.picturesHint'),
      nav('language', 'set.cat.language', 'set.cat.languageHint', langName(state.settings.language || 'auto')),
      nav('window', 'set.cat.window', 'set.cat.windowHint'),
      nav('library', 'set.cat.library', 'set.cat.libraryHint'),
      nav('setup', 'set.cat.setup', 'set.cat.setupHint'),
      { key: 'quit', kind: 'action', label: t('set.cat.quit'), run: () => api.windowClose().catch(() => {}) },
      ...(state.env ? [{ key: 'about', kind: 'info', quiet: true, label: t('set.about', { v: state.env.version }) + (state.env.dataDir ? '  ·  ' + t('set.dataDir', { dir: state.env.dataDir }) : '') }] : []),
    ],

    launchers: () => {
      const map = new Map(state.launchers.map((l) => [l.source, l]));
      const all = [...KNOWN, ...state.launchers.map((l) => l.source).filter((s) => !KNOWN.includes(s))];
      const found = all.filter((s) => s !== 'custom' && launcherFound(map.get(s)));
      const missing = KNOWN.filter((s) => !found.includes(s)).map(sourceName);
      const off = new Set(state.settings.disabledSources || []);
      const rows = [{ key: 'intro', kind: 'info', label: t('set.l.intro') }];
      if (!found.length) rows.push({ key: 'none', kind: 'info', label: t('set.l.none') });
      for (const s of found) {
        const n = map.get(s).gameCount;
        rows.push({ key: 'l-' + s, kind: 'toggle', lead: s, label: sourceName(s), desc: off.has(s) ? t('wz.l.off') : n > 0 ? t('set.l.games', { n, w: plural('u.game', n) }) : t('set.l.noGames'),
          on: !off.has(s), run: () => setLauncherEnabled(s, off.has(s)) });
      }
      if (missing.length) rows.push({ key: 'missing', kind: 'info', quiet: true, label: t('set.l.missing') + ': ' + missing.join(', ') });
      rows.push({ key: 'rescan', kind: 'action', label: t('set.l.rescan'), value: scanning ? t('set.lib.scanning') : '', run: rescan });
      return rows;
    },

    accounts: () => {
      const rows = [{ key: 'intro', kind: 'info', label: t('acc.privacy') }];
      if (!state.accounts.length) rows.push({ key: 'none', kind: 'info', quiet: true, label: t('acc.none') });
      for (const a of sortAccounts(state.accounts)) {
        const m = accountModel(a);
        rows.push({ key: 'acc-' + a.source, kind: 'account', lead: a.source, label: m.name + (m.beta ? ' (' + t('acc.beta') + ')' : ''),
          desc: m.status + (m.sub ? '  ·  ' + m.sub : ''), run: () => accountMenu(a, m),
          menu: m.actions.length > 1, value: m.actions.length > 1 ? '' : m.actions[0].label });
      }
      return rows;
    },

    pictures: () => {
      const c = onComp(), s = state.settings;
      const busy = c && c.state === 'downloading', ready = c && c.state === 'ready', failed = c && c.state === 'failed';
      const mb = c && c.sizeBytes ? Math.round(c.sizeBytes / 1048576) : 45;
      const aiOn = !!(s.aiUpscale && ready) || !!busy;
      const noVulkan = !!(state.env && state.env.vulkan === false);
      const rows = [
        { key: 'steam', kind: 'toggle', label: t('set.p.steam'), desc: t('set.p.steamHint'), on: s.downloadArt !== false, run: () => patchSettings({ downloadArt: !(s.downloadArt !== false) }) },
        { key: 'ai', kind: 'toggle', label: t('set.p.ai'), desc: noVulkan ? t('set.p.noVulkan') : t('set.p.aiHint'), on: aiOn && !noVulkan,
          run: () => {
            if (noVulkan) return;
            if (busy) cancelComponent(AI);
            else if (aiOn) patchSettings({ aiUpscale: false });
            else if (ready) patchSettings({ aiUpscale: true });
            else installComponent(AI);
          } },
        { key: 'facts', kind: 'info', quiet: true, label: t('set.p.compFacts', { mb }) },
      ];
      const status = busy ? t('set.p.busy', { p: Math.round(c.progress * 100) }) : ready ? t('set.p.ready') : failed ? t('set.p.failed') : t('set.p.absent');
      rows.push({ key: 'comp', kind: 'status', label: t('set.p.comp'), value: status, bar: busy ? c.progress : null,
        desc: failed ? plainError(c.error) : null,
        run: () => (busy ? cancelComponent(AI) : failed ? installComponent(AI) : ready ? removeComponent(AI) : installComponent(AI)) });
      rows.push({ key: 'act', kind: 'action', label: busy ? t('set.p.cancel') : failed ? t('set.p.retry') : ready ? t('set.p.remove') : t('set.p.install'),
        desc: ready ? t('set.p.removeHint') : null, run: () => (busy ? cancelComponent(AI) : failed ? installComponent(AI) : ready ? removeComponent(AI) : installComponent(AI)) });
      return rows;
    },

    shop: () => {
      const s = state.shopSettings || { region: 'RU', hideRiskySellers: true };
      return [
        { key: 'intro', kind: 'info', label: t('set.shop.regionHint') },
        { key: 'region', kind: 'action', label: t('set.shop.region'), value: regionName(s.region), run: () => openMenu(els.get('region'), REGIONS.map((r) => ({ label: regionName(r), run: () => saveShopSettings({ region: r }) }))) },
        { key: 'risky', kind: 'toggle', label: t('set.shop.risky'), desc: t('set.shop.riskyHint'), on: s.hideRiskySellers !== false, run: () => saveShopSettings({ hideRiskySellers: s.hideRiskySellers === false }) },
        { key: 'gog', kind: 'toggle', label: t('set.shop.gog'), desc: t('set.shop.gogHint'), on: s.gogCatalog !== false, run: () => saveShopSettings({ gogCatalog: s.gogCatalog === false }) },
        { key: 'epic', kind: 'toggle', label: t('set.shop.epic'), desc: t('set.shop.epicHint'), on: !!s.epicCatalog, run: () => saveShopSettings({ epicCatalog: !s.epicCatalog }) },
        { key: 'note', kind: 'info', quiet: true, label: t('set.shop.note') },
      ];
    },

    language: () => [
      ...LANGS.map((l) => ({ key: 'lang-' + l, kind: 'radio', label: langName(l), on: (state.settings.language || 'auto') === l,
        run: () => { if ((state.settings.language || 'auto') !== l) patchSettings({ language: l }).then(() => location.reload()); } })),
      { key: 'note', kind: 'info', quiet: true, label: t('set.lang.note') },
    ],

    window: () => [
      { key: 'fs', kind: 'toggle', label: t('set.w.fullscreen'), desc: t('set.w.fullscreenHint'), on: !!state.fullscreen, run: () => toggleFullscreen() },
      { key: 'auto', kind: 'toggle', label: t('set.w.autostart'), desc: t('set.w.autostartHint'), on: !!state.settings.autostart, run: () => setAutostart(!state.settings.autostart) },
      { key: 'scale', kind: 'action', label: t('set.w.scale'), desc: t('set.w.scaleHint'), value: (state.settings.uiScale || 100) + '%',
        run: () => openMenu(els.get('scale'), UI_SCALES.map((p) => ({ label: p + '%' + (p === 100 ? '  ·  ' + t('set.w.scaleStd') : ''), run: () => patchSettings({ uiScale: p }) })), { title: t('set.w.scale') }) },
      { key: 'motion', kind: 'toggle', label: t('set.w.motion'), desc: t('set.w.motionHint'), on: !!state.settings.reduceMotion, run: () => patchSettings({ reduceMotion: !state.settings.reduceMotion }) },
    ],

    library: () => [
      { key: 'rescan', kind: 'toggle', label: t('set.lib.rescan'), on: !!state.settings.rescanOnStart, run: () => patchSettings({ rescanOnStart: !state.settings.rescanOnStart }) },
      { key: 'hidden', kind: 'toggle', label: t('set.lib.hidden'), on: !!state.settings.showHidden, run: () => patchSettings({ showHidden: !state.settings.showHidden }) },
      { key: 'refresh', kind: 'action', label: t('set.lib.refresh'), value: state.refreshing ? t('set.lib.scanning') : '', run: () => refresh() },
    ],

    setup: () => [
      { key: 'run', kind: 'action', label: t('set.setup.run'), desc: t('set.setup.hint'), run: () => set({ overlay: 'wizard' }) },
    ],
  };
  function nav(p, label, hintKey, value) { return { key: 'nav-' + p, kind: 'nav', label: t(label), desc: t(hintKey), value, run: () => open(p) }; }
  /** Enter on an account row: one action runs at once, several open a small menu (sign in / out, refresh, launcher). */
  function accountMenu(a, m) {
    const all = m.actions;
    const el = els.get('acc-' + a.source);
    // a row with one action shows that action as its value instead of a chevron, so Enter never surprises
    if (all.length === 1) { runAccountAction(a, all[0].id, el); return; }
    openMenu(el, all.map((x) => ({ label: x.label, run: () => runAccountAction(a, x.id, el) })));
  }

  // ---- rendering
  const focusable = (r) => r.kind !== 'info' && r.kind !== 'status';
  let rows = [], fIdx = [];   // rows of the page; indexes of the focusable ones

  function build(r) {
    const el = h('button', { class: 'st-row ringable', type: 'button', role: 'listitem' },
      h('span', { class: 'st-lead' }), h('span', { class: 'st-tx' }, h('span', { class: 'st-l' }), h('span', { class: 'st-d' })),
      h('span', { class: 'st-v' }), h('span', { class: 'sw' }, h('i')), h('span', { class: 'st-ck' }, ico('check')), h('span', { class: 'st-go' }, ico('chevron')),
      h('span', { class: 'st-bar' }, h('i')));
    el.addEventListener('click', () => { const i = fIdx.findIndex((x) => rows[x].key === el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rows.find((x) => x.key === el.dataset.key); rr && rr.run && rr.run(); });
    el.addEventListener('pointerenter', () => { const i = fIdx.findIndex((x) => rows[x].key === el.dataset.key); if (i >= 0) { fi = i; paint(); } });
    return el;
  }
  function fill(el, r) {
    el.dataset.key = r.key;
    el.dataset.kind = r.kind;
    el.querySelector('.st-l').textContent = r.label || '';
    const d = el.querySelector('.st-d'); d.textContent = r.desc || ''; d.hidden = !r.desc;
    const lead = el.querySelector('.st-lead');
    if (r.lead && lead.dataset.src !== r.lead) { lead.replaceChildren(launcherMark(r.lead)); lead.dataset.src = r.lead; }
    lead.hidden = !r.lead;
    const v = el.querySelector('.st-v'); v.textContent = r.value || ''; v.hidden = !r.value;
    el.querySelector('.sw').hidden = r.kind !== 'toggle';
    el.querySelector('.sw').classList.toggle('on', !!r.on);
    el.querySelector('.st-ck').hidden = !(r.kind === 'radio' && r.on);
    el.querySelector('.st-go').hidden = r.kind !== 'nav' && !(r.kind === 'account' && r.menu);
    const bar = el.querySelector('.st-bar'); bar.hidden = r.bar == null;
    if (r.bar != null) bar.firstChild.style.transform = `scaleX(${r.bar})`;
    el.setAttribute('aria-checked', r.kind === 'toggle' || r.kind === 'radio' ? String(!!r.on) : '');
    if (r.kind === 'toggle') el.setAttribute('role', 'switch'); else el.setAttribute('role', 'listitem');
  }

  function render(animate = false) {
    const key = page || 'root';
    rows = pages[key]();
    fIdx = rows.map((r, i) => (focusable(r) ? i : -1)).filter((i) => i >= 0);
    fi = Math.max(0, Math.min(fi, fIdx.length - 1));
    const nsig = key + ':' + rows.map((r) => r.key).join(',');
    const same = nsig === sig;
    sig = nsig;
    title.textContent = page ? t('set.cat.' + page) : t('set.title');
    back.setAttribute('aria-label', page ? t('set.back') : t('set.back'));
    const nodes = rows.map((r) => {
      let el = same ? els.get(r.key) : null;
      if (!el) { el = r.kind === 'info' ? h('p', { class: 'st-info' }) : build(r); }
      if (r.kind === 'info') { el.textContent = r.label; el.classList.toggle('quiet', !!r.quiet); el.dataset.key = r.key; } else fill(el, r);
      return [r.key, el];
    });
    if (!same) { els.clear(); nodes.forEach(([k, e]) => els.set(k, e)); list.replaceChildren(...nodes.map(([, e]) => e)); if (animate) enter(nodes.map(([, e]) => e)); }
    paint();
  }
  function paint() {
    const cur = fIdx[fi];
    rows.forEach((r, i) => { const el = els.get(r.key); if (el && focusable(r)) el.classList.toggle('on', i === cur); });
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings';
      root.hidden = !on;
      if (on) { page = null; fi = 0; sig = ''; loadAccounts(); render(true); requestAnimationFrame(() => root.classList.add('shown')); } else root.classList.remove('shown');
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components') || keys.has('libVer') || keys.has('accounts') || keys.has('shopSettings'))) render();
  });

  return {
    command(cmd) {
      if (cmd === 'up') { fi = (fi + fIdx.length - 1) % fIdx.length; paint(); }
      else if (cmd === 'down') { fi = (fi + 1) % fIdx.length; paint(); }
      else if (cmd === 'first') { fi = 0; paint(); }
      else if (cmd === 'last') { fi = fIdx.length - 1; paint(); }
      else if (cmd === 'pageLeft') { fi = Math.max(0, fi - 5); paint(); }
      else if (cmd === 'pageRight') { fi = Math.min(fIdx.length - 1, fi + 5); paint(); }
      else if (cmd === 'accept') { const r = rows[fIdx[fi]]; r && r.run && r.run(); }
      else if (cmd === 'back') goBack();
      else if (cmd === 'settings') set({ overlay: null });
      return true;
    },
  };
}
