// Quiet glass card: time played, last launch, size.
import { h } from '../dom.js';
import { fmtPlaytime, fmtLastPlayed, fmtSize } from '../util.js';

export function createInfoCard() {
  const v = { time: h('b'), last: h('b'), size: h('b') };
  const cell = (label, b) => h('div', { class: 'k' }, h('span', null, label), b);
  const el = h('div', { class: 'card' }, cell('Время в игре', v.time), cell('Последний запуск', v.last), cell('Размер', v.size));
  function update(g) {
    if (!g) return;
    v.time.textContent = fmtPlaytime(g.playtimeSecs);
    v.last.textContent = fmtLastPlayed(g.lastPlayed);
    v.size.textContent = fmtSize(g.sizeBytes) || (g.installed ? '—' : 'Не установлена');
  }
  return { el, update };
}
