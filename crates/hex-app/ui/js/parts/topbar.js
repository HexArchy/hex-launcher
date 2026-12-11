// Top line: PS5-style text tabs (Все, Steam, ...) on Home with a gliding underline, heading on Library,
// search / fullscreen / settings buttons, clock.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, tabLaunchers } from '../state.js';
import { sourceShort, clockText } from '../util.js';
import { t } from '../i18n.js';

export function toggleFullscreen(force) {
  const f = typeof force === 'boolean' ? force : !state.fullscreen;
  set({ fullscreen: f });
  api.windowSetFullscreen(f).catch(() => {});
}

export function mountTopbar(root) {
  const line = h('i', { class: 'tab-line' });
  const tabs = h('nav', { class: 'tabs', 'aria-label': t('top.launchers') }, line);
  const heading = h('h1', { class: 'heading' }, t('lib.title'));
  const clock = h('div', { class: 'clock' }, clockText());
  const fsBtn = h('button', { class: 'round-btn', type: 'button', onclick: () => toggleFullscreen() }, ico('fullscreen'));
  const right = h('div', { class: 'top-right' },
    h('button', { class: 'round-btn', type: 'button', 'aria-label': t('top.search'), onclick: () => set({ overlay: 'search' }) }, ico('search')),
    fsBtn,
    h('button', { class: 'round-btn', type: 'button', 'aria-label': t('top.settings'), onclick: () => set({ overlay: 'settings' }) }, ico('settings')),
    clock);
  root.append(tabs, heading, right);

  let sig = '';
  function moveLine() {
    const a = tabs.querySelector('.tab.active');
    if (!a || !tabs.offsetWidth) { line.style.opacity = 0; return; }
    const u = Math.min(innerWidth / 2560, innerHeight / 1440);
    const w = 56 * u;
    line.style.opacity = 1;
    line.style.transform = `translate3d(${a.offsetLeft + a.offsetWidth / 2 - w / 2}px, 0, 0)`;
  }
  function render() {
    const list = [{ source: null, label: t('tab.all') }, ...tabLaunchers().map((l) => ({ source: l.source, label: sourceShort(l.source) }))];
    const key = list.map((x) => x.source).join(',');
    if (key !== sig) {
      sig = key;
      for (const b of [...tabs.querySelectorAll('.tab')]) b.remove();
      for (const x of list) {
        tabs.append(h('button', { class: 'tab', type: 'button', dataset: { source: x.source || '' }, onclick: () => set({ tab: x.source }) }, x.label));
      }
    }
    for (const b of tabs.querySelectorAll('.tab')) {
      const on = (b.dataset.source || null) === state.tab;
      b.classList.toggle('active', on);
      b.setAttribute('aria-current', on ? 'true' : 'false');
    }
    fsBtn.setAttribute('aria-label', state.fullscreen ? t('top.window') : t('top.fullscreen'));
    fsBtn.firstChild.innerHTML = ico(state.fullscreen ? 'windowed' : 'fullscreen').innerHTML;
    tabs.inert = state.screen !== 'home';
    heading.inert = true;
    right.inert = state.screen === 'page';
    requestAnimationFrame(moveLine);
  }
  setInterval(() => { clock.textContent = clockText(); }, 15000);
  window.addEventListener('resize', () => requestAnimationFrame(moveLine));
  document.fonts && document.fonts.ready.then(moveLine);
  render();
  return render;
}
