// The way out with the arrows and one button: Left where nothing stands further left leads to the arrow at the top left that every page shows,
// and on to the two sections of Start beside it. "Yes" presses it, any other arrow goes back into the page. Only the mark is moved here;
// parts/a11y.js lets the focus of the browser, and with it the voice, follow.
import { state, subscribe } from './state.js';

const HEAD = '.st-back, .st-tab';
let at = null;
const free = (e) => { const r = e.getBoundingClientRect(), x = r.width && document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return !!x && e.contains(x); };   // nothing lies over it: a viewer, a question
const mark = (e) => { if (at) at.classList.remove('is-focus'); at = e; if (e) e.classList.add('is-focus'); };

export const isInHead = () => !!at;
/** Left moved nothing in `layer`: false where there is no arrow, or while something is being carried to another place. */
export function enterHead(layer) {
  if (at || layer.matches('.moving')) return false;
  const back = [...layer.querySelectorAll('.st-back')].find(free);
  if (back) mark(back);
  return !!back;
}
/** A command while the arrow or a section is marked; false: it is for the page. */
export function headCommand(cmd, layer) {
  if (!at) return false;
  const e = at;
  if (!layer || !layer.contains(e) || !free(e)) { mark(null); return false; }
  if (cmd === 'up') return true;
  if (cmd === 'left' || cmd === 'right') {
    const all = [...layer.querySelectorAll(HEAD)].filter(free), to = all[all.indexOf(e) + (cmd === 'left' ? -1 : 1)];
    if (to || cmd === 'right') mark(to || null);
    return true;
  }
  mark(null);
  if (cmd === 'accept') { e.click(); return true; }
  return ['down', 'first', 'last', 'pageLeft', 'pageRight'].includes(cmd);
}
subscribe((keys) => { if (at && (keys.has('overlay') || keys.has('screen') || keys.has('input') && state.input === 'mouse')) mark(null); });
