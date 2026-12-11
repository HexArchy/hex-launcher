// Top line: PS5-style text tabs (Все, Steam, ...) on Home, heading on Library, search / settings buttons, clock.
import { h, ico } from '../dom.js';
import { state, set, tabLaunchers } from '../state.js';
import { SOURCE_SHORT, clockText } from '../util.js';

export function mountTopbar(root) {
  const tabs = h('nav', { class: 'tabs', 'aria-label': 'Лаунчеры' });
  const heading = h('h1', { class: 'heading' }, 'Библиотека игр');
  const clock = h('div', { class: 'clock' }, clockText());
  const right = h('div', { class: 'top-right' },
    h('button', { class: 'round-btn', type: 'button', 'aria-label': 'Поиск', onclick: () => set({ overlay: 'search' }) }, ico('search')),
    h('button', { class: 'round-btn', type: 'button', 'aria-label': 'Настройки', onclick: () => set({ overlay: 'settings' }) }, ico('settings')),
    clock);
  root.append(tabs, heading, right);

  let sig = '';
  function render() {
    const list = [{ source: null, label: 'Все' }, ...tabLaunchers().map((l) => ({ source: l.source, label: SOURCE_SHORT[l.source] }))];
    const key = list.map((t) => t.source).join(',');
    if (key !== sig) {
      sig = key;
      tabs.textContent = '';
      for (const t of list) {
        tabs.append(h('button', { class: 'tab', type: 'button', dataset: { source: t.source || '' }, onclick: () => set({ tab: t.source }) }, t.label));
      }
    }
    for (const b of tabs.children) {
      const on = (b.dataset.source || null) === state.tab;
      b.classList.toggle('active', on);
      b.setAttribute('aria-current', on ? 'true' : 'false');
    }
    const home = state.screen === 'home';
    tabs.inert = !home;
    heading.inert = true;
    right.inert = state.screen === 'page';
  }
  setInterval(() => { clock.textContent = clockText(); }, 15000);
  render();
  return render;
}
