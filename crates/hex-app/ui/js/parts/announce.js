// The focus of this UI is a class, not the browser's own focus, so a screen reader would stay silent while the arrows move it.
// After a key press the name (and the state) of the marked element goes into one polite live region. Nothing runs without a keyboard.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { state } from '../state.js';

const MARKED = '.menu-item.on, .st-row.on, .stt-tab.on, .stt-game.on, .stt-retry.on, .tro-r.on, .gtro-r.on, .fr-row.on, .fr-act.on, .is-focus, .focus';
const shown = (el) => el.offsetParent && !el.closest('[inert], [hidden]');

/** The element that carries the visible focus: in the menu, else in the open overlay, else on the screen. */
function current() {
  const roots = [document.querySelector('#menu:not([hidden])'), state.overlay && document.getElementById(state.overlay), document.querySelector('.screen.active')];
  for (const root of roots.filter(Boolean)) {
    const el = [...root.querySelectorAll(MARKED)].find(shown);
    if (el) return el;
  }
  return null;
}

function nameOf(el) {
  const parts = [el.getAttribute('aria-label') || [...el.querySelectorAll('.st-l, .st-d, .st-v')].filter((x) => !x.hidden).map((x) => x.textContent).join(', ') || el.textContent.replace(/\s+/g, ' ').trim()];
  const on = el.getAttribute('aria-checked');
  if (on) parts.push(t(on === 'true' ? 'a11y.on' : 'a11y.off'));
  return parts.filter(Boolean).join(', ').slice(0, 240);
}

export function mountAnnounce(root) {
  const live = h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' });
  root.append(live);
  let timer = 0;
  window.addEventListener('keydown', () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const a = document.activeElement;
      if (a && a !== document.body) return;   // real browser focus: the reader speaks by itself
      const el = current();
      const text = el ? nameOf(el) : '';
      if (text && live.textContent !== text) live.textContent = text;
    }, 150);
  }, true);
}
