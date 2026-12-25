// Window buttons in the top-right corner; they fade in only when the pointer is near the top edge.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set } from '../state.js';
import { t, IS_MAC } from '../i18n.js';
import { openCouch } from './couch.js';

// macOS: the system traffic lights (titleBarStyle Overlay, set in main.rs) replace the buttons, only the drag strip stays.
const MAC = IS_MAC;

export function mountWinctl(root) {
  // the pointer's way into the system menu from screens without the top bar's clock
  const sys = h('button', { class: 'wbtn', type: 'button', tabindex: '-1', 'aria-label': t('couch.title'), title: t('couch.title'), onclick: () => openCouch() }, ico('power'));
  const nearTop = () => {
    const el = document.documentElement;
    window.addEventListener('pointermove', (e) => el.classList.toggle('near-top', e.clientY < 60), { passive: true });
    document.addEventListener('pointerleave', () => el.classList.remove('near-top'));
  };
  if (MAC) {
    root.append(h('div', { class: 'drag', 'data-tauri-drag-region': '' }), h('div', { class: 'wbtns' }, sys));
    nearTop();
    document.documentElement.classList.add('mac');
    return () => {};
  }
  const max = h('button', { class: 'wbtn', type: 'button', tabindex: '-1', 'aria-label': t('win.max'), onclick: async () => {
    try { set({ maximized: await api.windowToggleMaximize() }); } catch { /* ignore */ }
  } }, ico('max'));
  root.append(
    h('div', { class: 'drag', 'data-tauri-drag-region': '', ondblclick: () => max.click() }),
    h('div', { class: 'wbtns' },
      sys,
      h('button', { class: 'wbtn', type: 'button', tabindex: '-1', 'aria-label': t('win.min'), onclick: () => api.windowMinimize().catch(() => {}) }, ico('min')),
      max,
      h('button', { class: 'wbtn', type: 'button', tabindex: '-1', 'aria-label': t('win.close'), onclick: () => api.windowClose().catch(() => {}) }, ico('close')),
    ),
  );
  nearTop();
  api.windowIsMaximized().then((v) => set({ maximized: v })).catch(() => {});
  return () => { max.firstChild.innerHTML = ico(state.maximized ? 'restore' : 'max').innerHTML; max.setAttribute('aria-label', state.maximized ? t('win.restore') : t('win.max')); };
}
