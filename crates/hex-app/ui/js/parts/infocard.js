// One quiet row of three columns: time played, last launch, size. Tinted with the art's dark colour.
import { h, enter } from '../dom.js';
import { fmtPlaytime, fmtLastPlayed, fmtSize } from '../util.js';
import { t } from '../i18n.js';

export function createInfoCard() {
  const v = { time: h('b'), last: h('b'), size: h('b') };
  const cell = (label, b) => h('div', { class: 'k' }, h('span', null, label), b);
  const el = h('div', { class: 'card' }, cell(t('info.time'), v.time), cell(t('info.last'), v.last), cell(t('info.size'), v.size));
  let curId = null;
  function update(g, { animate = false } = {}) {
    if (!g) return;
    v.time.textContent = fmtPlaytime(g.playtimeSecs);
    v.last.textContent = fmtLastPlayed(g.lastPlayed);
    v.size.textContent = fmtSize(g.sizeBytes) || (g.installed ? '—' : t('info.notInstalled'));
    if (g.id !== curId) { curId = g.id; if (animate) enter([el], 2); }
  }
  return { el, update };
}
