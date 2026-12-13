// One quiet row of three columns: time played, last launch, size (on macOS a fourth: how the game runs on this Mac).
// Tinted with the art's dark colour.
import { h, enter } from '../dom.js';
import { playtimeInfo, fmtLast, fmtSize } from '../util.js';
import { t } from '../i18n.js';
import { onMac, macRun } from '../state.js';

export function createInfoCard() {
  const v = { time: h('b'), last: h('b'), size: h('b'), mac: h('b') };
  const cell = (label, b) => h('div', { class: 'k' }, h('span', null, label), b);
  const timeLabel = h('span', null, t('info.time'));
  const timeCell = h('div', { class: 'k' }, timeLabel, v.time);
  const lastCell = cell(t('info.last'), v.last);
  const macCell = cell(t('info.mac'), v.mac);
  macCell.hidden = true;
  const el = h('div', { class: 'card' }, timeCell, lastCell, cell(t('info.size'), v.size), macCell);
  let curId = null;
  function update(g, { animate = false } = {}) {
    if (!g) return;
    const pt = playtimeInfo(g);
    timeLabel.textContent = pt.label;
    v.time.textContent = pt.text;
    timeCell.hidden = !pt.text;
    v.last.textContent = fmtLast(g);
    lastCell.hidden = !v.last.textContent;   // no date known (played elsewhere / imported): no row rather than "Unknown"
    v.size.textContent = fmtSize(g.sizeBytes) || (g.installed ? '—' : t('info.notInstalled'));
    const run = onMac() ? macRun(g) : null;
    macCell.hidden = !run;
    if (run) v.mac.textContent = t('mac.' + run);
    if (g.id !== curId) { curId = g.id; if (animate) enter([el], 2); }
  }
  return { el, update };
}
