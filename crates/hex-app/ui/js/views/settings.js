// Settings: simple full-screen list, PS5 style.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { patchSettings, refresh, installComponent, removeComponent } from '../actions.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { t } from '../i18n.js';

const AI = 'realesrgan';
const LANGS = ['auto', 'ru', 'en'];
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : l === 'ru' ? 'Русский' : 'English');

export function mountSettings(root) {
  const list = h('div', { class: 'st-list', role: 'list' });
  root.append(h('h1', { class: 'st-title' }, t('set.title')), list);
  let fi = 0, rows = [];

  const toggle = (label, key) => ({ label, kind: 'toggle', get: () => !!state.settings[key], run: () => patchSettings({ [key]: !state.settings[key] }) });
  const defs = () => {
    const c = state.components[AI];
    const ai = !c || c.state === 'absent'
      ? { label: t('set.aiInstall'), kind: 'action', text: () => (c && c.sizeBytes ? `${Math.round(c.sizeBytes / 1048576)} ${t('size.mb')}` : ''), run: () => installComponent(AI) }
      : c.state === 'downloading'
        ? { label: t('set.ai'), kind: 'action', text: () => t('set.downloading', { p: Math.round(c.progress * 100) }), run: () => {} }
        : c.state === 'failed'
          ? { label: t('set.aiInstall'), kind: 'action', text: () => t('set.failed', { e: c.error || '?' }), run: () => installComponent(AI) }
          : toggle(t('set.ai'), 'aiUpscale');
    const out = [
      { label: t('set.language'), kind: 'action', text: () => langName(state.settings.language || 'auto'),
        run: () => { const cur = LANGS.indexOf(state.settings.language || 'auto'); patchSettings({ language: LANGS[(cur + 1) % LANGS.length] }).then(() => location.reload()); } },
      { label: t('set.fullscreen'), kind: 'toggle', get: () => state.fullscreen, run: () => toggleFullscreen() },
      toggle(t('set.rescan'), 'rescanOnStart'),
      toggle(t('set.hidden'), 'showHidden'),
      toggle(t('set.motion'), 'reduceMotion'),
      toggle(t('set.art'), 'downloadArt'),
      ai,
    ];
    if (c && c.state === 'ready') out.push({ label: t('set.remove'), kind: 'action', text: () => '', run: () => removeComponent(AI) });
    out.push(
      { label: t('set.refresh'), kind: 'action', text: () => (state.refreshing ? t('set.scanning') : ''), run: () => refresh() },
      { label: t('set.wizard'), kind: 'action', text: () => t('set.wizardRun'), run: () => set({ overlay: 'wizard' }) },
      { label: t('set.close'), kind: 'action', text: () => '', run: () => api.windowClose().catch(() => {}) },
    );
    return out;
  };

  function render() {
    list.textContent = '';
    rows = defs();
    fi = Math.min(fi, rows.length - 1);
    rows.forEach((r, i) => {
      const val = r.kind === 'toggle' ? (r.get() ? t('set.on') : t('set.off')) : r.text();
      list.append(h('button', { class: 'st-row' + (i === fi ? ' on' : ''), type: 'button', role: 'listitem',
        onpointerenter: () => { fi = i; paintOn(); }, onclick: () => { fi = i; r.run(); } },
      h('span', { class: 'st-l' }, r.label), h('span', { class: 'st-v' + (r.kind === 'toggle' && r.get() ? ' yes' : '') }, val)));
    });
  }
  function paintOn() { [...list.children].forEach((b, i) => b.classList.toggle('on', i === fi)); }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'settings';
      root.hidden = !on;
      if (on) { fi = 0; render(); requestAnimationFrame(() => root.classList.add('shown')); } else root.classList.remove('shown');
    } else if (state.overlay === 'settings' && (keys.has('settings') || keys.has('fullscreen') || keys.has('refreshing') || keys.has('components'))) render();
  });

  return {
    command(cmd) {
      if (cmd === 'up') { fi = (fi + rows.length - 1) % rows.length; paintOn(); }
      else if (cmd === 'down') { fi = (fi + 1) % rows.length; paintOn(); }
      else if (cmd === 'accept') rows[fi].run();
      else if (cmd === 'back' || cmd === 'settings') set({ overlay: null });
      return true;
    },
  };
}
