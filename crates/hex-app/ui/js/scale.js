// Interface size: one design unit (--u) in CSS px. The CSS and this file must agree (see css/base.css).
export const UI_SCALES = [80, 90, 100];   // larger steps overflow the 2560x1440 layout
/** Text size (settings.textSize): the factor of --text. Text only, tiles and margins keep their size; "auto" follows Windows (Environment.textScale). */
export const TEXT_SIZES = { standard: 1, large: 1.12, largest: 1.25 };
const FLOOR = 0.46;   // px per unit: below this, 28u text would drop under ~13 px
let pct = 100, text = 1;

export function setUiScale(p) {
  const v = Math.min(100, Math.max(80, Math.round(p) || 100));
  if (v === pct && document.documentElement.style.getPropertyValue('--ui')) return;
  pct = v;
  document.documentElement.style.setProperty('--ui', String(v / 100));
  window.dispatchEvent(new Event('resize'));   // whatever is measured in px re-measures
}
/** `size`: a key of TEXT_SIZES or "auto"; `system`: the text size of the OS in percent. */
export function setTextSize(size, system = 100) {
  const v = TEXT_SIZES[size] || (system >= 120 ? TEXT_SIZES.largest : system >= 108 ? TEXT_SIZES.large : 1);
  if (v === text) return;
  text = v;
  document.documentElement.style.setProperty('--text', String(v));
  document.documentElement.classList.toggle('big-text', v > 1);   // where the layout has to give way: css/access.css
  window.dispatchEvent(new Event('resize'));   // row heights and trimmed titles are measured again
}
export const textScale = () => text;
export const uiScale = () => pct;
/** CSS px of one design unit. */
export const unitPx = () => Math.max(FLOOR, Math.min(innerWidth / 2560, innerHeight / 1440) * pct / 100);
