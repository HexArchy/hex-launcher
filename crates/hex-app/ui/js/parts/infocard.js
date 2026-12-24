// One row of cells: time played, last launch, size (on macOS also how the game runs on this Mac).
import { h, enter } from '../dom.js';
import { playtimeInfo, fmtLast, fmtSize } from '../util.js';
import { t } from '../i18n.js';
import { updateFact } from '../downloads.js';
import { onMac, macRun, isAway } from '../state.js';

export function createInfoCard() {
  const v = { time: h('b'), last: h('b'), size: h('b'), mac: h('b') };
  const cell = (label, b) => h('div', { class: 'k' }, h('span', null, label), b);
  const timeLabel = h('span', null, t('info.time'));
  const timeCell = h('div', { class: 'k' }, timeLabel, v.time);
  const lastCell = cell(t('info.last'), v.last);
  const sizeCell = cell(t('info.size'), v.size);
  const macCell = cell(t('info.mac'), v.mac);
  macCell.hidden = true;
  const el = h('div', { class: 'card' }, timeCell, lastCell, sizeCell, macCell);
  let curId = null;
  function update(g, { animate = false } = {}) {
    if (!g) return;
    const pt = playtimeInfo(g);
    timeLabel.textContent = pt.label;
    v.time.textContent = pt.text;
    timeCell.hidden = !pt.text;
    v.last.textContent = fmtLast(g);
    lastCell.hidden = !v.last.textContent;   // no date known: hide the cell rather than show "Unknown"
    const upd = updateFact(g);   // before the game can start this matters more than its size
    sizeCell.firstChild.textContent = upd ? upd.label : t('info.size');
    v.size.textContent = upd ? upd.value : fmtSize(g.sizeBytes) || (isAway(g) ? t('emu.away') : g.installed ? '—' : t('info.notInstalled'));
    const run = onMac() ? macRun(g) : null;
    macCell.hidden = !run;
    if (run) v.mac.textContent = t('mac.' + run);
    if (g.id !== curId) { curId = g.id; if (animate) enter([el], 2); }
  }
  return { el, update };
}
