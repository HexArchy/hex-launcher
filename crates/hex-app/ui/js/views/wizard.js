// First-run setup wizard (also reachable from Settings): language, found launchers, art download, optional AI component, done.
import { h } from '../dom.js';
import { state, set, subscribe } from '../state.js';
import { patchSettings, refresh, installComponent, loadComponents } from '../actions.js';
import { sourceName } from '../util.js';
import { t, plural, setLang, lang } from '../i18n.js';

const AI = 'realesrgan';
const KNOWN = ['steam', 'epic', 'ea', 'riot', 'gog', 'ubisoft', 'battlenet'];
const STEPS = ['welcome', 'launchers', 'art', 'ai', 'done'];
const LANG_OPTS = [['ru', 'Русский'], ['en', 'English']];

export function mountWizard(root) {
  let step = 0, fi = 0;
  const bootLang = lang();
  const draft = { language: 'auto', downloadArt: true };
  const body = h('div', { class: 'wz-body' });
  root.append(body);

  const btn = (label, { primary = false, on, cls = '', disabled = false } = {}) =>
    h('button', { class: `wz-btn ringable ${primary ? 'primary' : ''} ${cls}`, type: 'button', onclick: on, disabled }, label);
  const opt = (label, selected, on) => h('button', { class: 'wz-opt ringable' + (selected ? ' sel' : ''), type: 'button', role: 'radio', 'aria-checked': String(selected), onclick: on },
    h('span', { class: 'dot' }), h('span', { class: 'lbl' }, label));

  const go = (d) => { step = Math.max(0, Math.min(STEPS.length - 1, step + d)); fi = -1; render(); };

  function finish() {
    const changed = draft.language !== 'auto' && draft.language !== bootLang;
    patchSettings({ setupDone: true, downloadArt: draft.downloadArt, language: draft.language === 'auto' ? state.settings.language : draft.language })
      .then(() => { set({ overlay: null }); if (changed) location.reload(); });
  }

  const hexMark = () => {
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '0 0 100 100'); s.setAttribute('class', 'wz-mark');
    s.innerHTML = '<path d="M50 6 88 28v44L50 94 12 72V28Z" fill="none" stroke="currentColor" stroke-width="5" stroke-linejoin="round"/>';
    return s;
  };

  function content(name) {
    switch (name) {
      case 'welcome':
        return {
          title: t('wz.welcome'), text: t('wz.welcomeText'), mark: true,
          extra: h('div', { class: 'wz-group' }, h('div', { class: 'wz-sub' }, t('wz.language')),
            LANG_OPTS.map(([k, label]) => opt(label, lang() === k, () => { draft.language = k; setLang(k); render(); }))),
        };
      case 'launchers': {
        const found = new Map(state.launchers.map((l) => [l.source, l]));
        const rows = [...KNOWN.filter((s) => found.has(s)), ...state.launchers.map((l) => l.source).filter((s) => !KNOWN.includes(s)), ...KNOWN.filter((s) => !found.has(s))];
        return {
          title: t('wz.found'), text: t('wz.foundText'),
          extra: h('div', { class: 'wz-list' }, rows.map((s) => {
            const l = found.get(s);
            const status = !l ? (state.refreshing ? t('wz.scanning') : t('wz.notFound'))
              : l.gameCount > 0 ? t('wz.foundN', { n: l.gameCount, games: plural('u.game', l.gameCount) }) : t('wz.foundNone');
            return h('div', { class: 'wz-li' + (l ? '' : ' off') }, h('span', { class: 'n' }, sourceName(s)), h('span', { class: 'v' }, status));
          }), h('div', { class: 'wz-note' }, t('wz.foundNote'))),
        };
      }
      case 'art':
        return {
          title: t('wz.art'), text: t('wz.artText'),
          extra: h('div', { class: 'wz-group' },
            opt(t('wz.artYes'), draft.downloadArt, () => { draft.downloadArt = true; render(); }),
            opt(t('wz.artNo'), !draft.downloadArt, () => { draft.downloadArt = false; render(); })),
        };
      case 'ai': {
        const c = state.components[AI];
        const mb = c && c.sizeBytes ? Math.round(c.sizeBytes / 1048576) : 46;
        const busy = c && c.state === 'downloading';
        const ready = c && c.state === 'ready';
        const failed = c && c.state === 'failed';
        const bar = h('div', { class: 'wz-bar' + (busy ? ' on' : '') }, h('i', { style: `transform: scaleX(${busy ? c.progress : ready ? 1 : 0})` }));
        const status = busy ? t('wz.aiBusy', { p: Math.round(c.progress * 100) }) : ready ? t('wz.aiReady') : failed ? t('wz.aiFail', { e: c.error || '?' }) : t('wz.aiWithout');
        return {
          title: t('wz.ai'), text: t('wz.aiText', { mb }),
          extra: h('div', { class: 'wz-group' }, bar, h('div', { class: 'wz-status' }, status)),
          actions: ready || busy ? [] : [btn(failed ? t('wz.aiRetry') : t('wz.aiInstall'), { primary: true, on: () => installComponent(AI) })],
          nextLabel: ready ? t('wz.next') : t('wz.skip'), nextPrimary: ready,
        };
      }
      default:
        return { title: t('wz.done'), text: t('wz.doneText'), mark: true, extra: draft.downloadArt ? h('div', { class: 'wz-note' }, t('wz.doneArt')) : null, last: true };
    }
  }

  function render() {
    const name = STEPS[step];
    const c = content(name);
    const left = step > 0 ? [btn(t('wz.back'), { on: () => go(-1) })] : [];
    const nextLabel = c.last ? t('wz.start') : (c.nextLabel || t('wz.next'));
    const nextPrimary = c.last || c.nextPrimary !== undefined ? (c.last || c.nextPrimary) : !(c.actions && c.actions.length);
    const next = btn(nextLabel, { primary: nextPrimary, on: c.last ? finish : () => go(1) });
    const foot = h('div', { class: 'wz-foot' }, left, c.actions || [], next);
    body.replaceChildren(...[
      h('div', { class: 'wz-step' }, t('wz.step', { i: step + 1, n: STEPS.length })),
      c.mark ? hexMark() : null,
      h('h1', { class: 'wz-title' }, c.title),
      h('p', { class: 'wz-text' }, c.text),
      c.extra, foot].filter(Boolean));
    const items = focusables();
    if (fi < 0 || fi >= items.length) fi = items.indexOf(foot.querySelector('.primary')) >= 0 ? items.indexOf(foot.querySelector('.primary')) : items.length - 1;
    paint();
  }
  const focusables = () => [...body.querySelectorAll('.wz-btn:not([disabled]), .wz-opt')];
  function paint() { focusables().forEach((b, i) => b.classList.toggle('is-focus', i === fi && document.documentElement.classList.contains('kbd'))); }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'wizard';
      root.hidden = !on;
      if (on) {
        step = 0; fi = -1; draft.language = 'auto'; draft.downloadArt = state.settings.downloadArt !== false;
        loadComponents(); refresh({ silent: true });
        render();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else root.classList.remove('shown');
    } else if (state.overlay === 'wizard' && (keys.has('libVer') || keys.has('refreshing') || keys.has('components'))) {
      const keep = fi; render(); fi = keep; paint();
    }
  });

  return {
    command(cmd) {
      const items = focusables();
      if (cmd === 'left' || cmd === 'up') fi = Math.max(0, fi - 1);
      else if (cmd === 'right' || cmd === 'down') fi = Math.min(items.length - 1, fi + 1);
      else if (cmd === 'accept') { items[fi] && items[fi].click(); return true; }
      else if (cmd === 'back') { if (step > 0) go(-1); return true; }
      paint();
      return true;
    },
  };
}
