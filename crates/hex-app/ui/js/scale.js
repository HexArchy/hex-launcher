// Interface size: one design unit (--u) in CSS px. The CSS and this file must agree (see css/base.css).
export const UI_SCALES = [80, 90, 100, 110];   // larger steps overflow the 2560x1440 layout
const FLOOR = 0.48;           // px per unit: below this, text of 28u would drop under ~13 px
let pct = 100;

export function setUiScale(p) {
  const v = Math.min(150, Math.max(80, Math.round(p) || 100));
  if (v === pct && document.documentElement.style.getPropertyValue('--ui')) return;
  pct = v;
  document.documentElement.style.setProperty('--ui', String(v / 100));
  window.dispatchEvent(new Event('resize'));   // things measured in px (tab underline, logos) re-measure
}
export const uiScale = () => pct;
/** CSS px of one design unit. */
export const unitPx = () => Math.max(FLOOR, Math.min(innerWidth / 2560, innerHeight / 1440) * pct / 100);
