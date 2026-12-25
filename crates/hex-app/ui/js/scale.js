// Interface size: one design unit (--u) in CSS px. The CSS and this file must agree (see css/base.css).
import { isCjk } from './langs.js';

export const UI_SCALES = [80, 90, 100];   // larger steps overflow the 2560x1440 layout
/** Text size (settings.textSize): the factor of --text. Text only, tiles and margins keep their size; "auto" follows Windows (Environment.textScale). */
export const TEXT_SIZES = { standard: 1, large: 1.12, largest: 1.25 };
let FLOOR = 0.46;   // px per unit: below this, 28u text would drop under ~13 px. The same number stands in css/base.css
/** The public demo goes lower on a phone (site/demo/demo/demo.css), where a screen would not fit otherwise. */
export const setFloor = (px) => { if (px !== FLOOR) { FLOOR = px; globalThis.dispatchEvent?.(new Event('resize')); } };
// A character of 20 strokes needs more pixels than a letter: 28u text stays at 15 px or more in Chinese, Japanese and Korean
const FLOOR_CJK = 0.54;
/** "Screen edges" (settings.screenEdges): the free part on each side, in tenths of a percent (crates/hex-core SCREEN_EDGES_MAX). */
export const EDGE_MAX = 50;
let pct = 100, text = 1, shown = 1, edge = 0;

export function setScreenEdges(tenths) {
  const v = Math.min(EDGE_MAX, Math.max(0, Math.round(tenths) || 0)) / 1000;
  if (v === edge) return;
  edge = v;
  document.documentElement.style.setProperty('--edge', String(v));
  document.documentElement.classList.toggle('edges', v > 0);
  window.dispatchEvent(new Event('resize'));
}
/** CSS px that stay free on the left and right (x), at the top and bottom (y). */
export const edgePx = () => ({ x: innerWidth * edge, y: innerHeight * edge });

export function setUiScale(p) {
  const v = Math.min(100, Math.max(80, Math.round(p) || 100));
  if (v === pct && document.documentElement.style.getPropertyValue('--ui')) return;
  pct = v;
  document.documentElement.style.setProperty('--ui', String(v / 100));
  window.dispatchEvent(new Event('resize'));   // whatever is measured in px re-measures
}
const READABLE_MM = 2;   // height of the smallest text (28u) that is easy to read at arm's length, about 30 to 40 cm
/**
 * Text size for a built-in screen of `mm` diagonal and `w` x `h` CSS px, when the ordinary one would be too small there; else null.
 * Full screen is assumed: that is how a handheld is used. `system`: the text size of the OS in percent, never undercut.
 */
export function sizeForPanel(mm, w, h, system = 100) {
  if (!mm || !w || !h) return null;
  const [a, b] = [Math.max(w, h), Math.min(w, h)];   // some of these panels are built in upright
  const text = 28 * Math.max(FLOOR, Math.min(a / 2560, b / 1440)) * mm / Math.hypot(a, b);
  if (text >= READABLE_MM) return null;
  const size = text * TEXT_SIZES.large >= READABLE_MM ? 'large' : 'largest';
  return size === 'large' && system >= 120 ? null : size;
}
/** `size`: a key of TEXT_SIZES or "auto"; `system`: the text size of the OS in percent. */
export function setTextSize(size, system = 100) {
  const v = TEXT_SIZES[size] || (system >= 120 ? TEXT_SIZES.largest : system >= 108 ? TEXT_SIZES.large : 1);
  text = v;
  if (apply()) window.dispatchEvent(new Event('resize'));   // row heights and trimmed titles are measured again
}
function apply() {
  const v = Math.max(text, isCjk(document.documentElement.lang) ? Math.min(TEXT_SIZES.largest, Math.round(100 * FLOOR_CJK / unitPx()) / 100) : 1);
  if (v === shown) return false;
  shown = v;
  document.documentElement.style.setProperty('--text', String(v));
  document.documentElement.classList.toggle('big-text', v > 1);   // where the layout has to give way: css/access.css
  return true;
}
globalThis.addEventListener?.('resize', apply);   // this module loads before the views: they measure with the new value
export const textScale = () => shown;
export const uiScale = () => pct;
/** How many tiles of `pitch` units stand between the side margins of the window, `gap` being the part of it that is no tile. With `give`
 *  one more comes in when that makes the tiles narrower by no more than this part: a wide tile would leave a wide gap. */
export function columns(pitch, gap, give = 0) {
  const n = (widthU() + gap + 1) / pitch;
  return Math.max(1, Math.min(Math.ceil(n), Math.floor(n / (1 - give))));
}
const SIDE = 230;   // --side in css/base.css
/** Design units between the two side margins: 2100 on a 16:9 screen. */
export const widthU = () => innerWidth * (1 - 2 * edge) / unitPx() - 2 * SIDE;
/** CSS px of one design unit. */
export const unitPx = () => Math.max(FLOOR, Math.min(innerWidth / 2560, innerHeight / 1440) * (1 - 2 * edge) * pct / 100);
