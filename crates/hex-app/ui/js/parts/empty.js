// A page with nothing to show, one that could not be read and one that still loads: a title, at most one line, one button in the middle.
// The same everywhere (css/base.css, "a page with nothing on it"). The line says what to do; a second button only where both really help.
import { h, emptyState } from '../dom.js';
export { emptyState };

/** The same in place of a whole page: show(state) puts it where `cover` was, show(null) brings that back. It keeps its own focus. */
export function emptyPage(root, cover) {
  const box = h('div', { class: 'empty-page', hidden: true });
  let btns = [], acts = [], at = 0, sig = '';
  root.append(box);
  const paint = () => btns.forEach((b, i) => b.classList.toggle('is-focus', i === at));
  return {
    /** The button in focus: a menu opens beside it. */
    get btn() { return btns[at] || null; },
    get shown() { return !box.hidden; },
    show(s) {
      box.hidden = !s;
      cover.hidden = !!s;
      if (!s) { sig = ''; return; }
      acts = s.acts || [];
      const next = JSON.stringify([s.title, s.hint, s.wait, acts.map((a) => a.label)]);
      if (next === sig) return;   // drawn again with the same words: a press on the button is not lost
      sig = next; at = 0;
      const e = emptyState({ ...s, acts: acts.map((a, i) => ({ label: a.label, run: () => acts[i].run() })) });
      btns = e.btns;
      btns.forEach((b, i) => b.addEventListener('pointerenter', () => { at = i; paint(); }));
      box.replaceChildren(e.el);
      paint();
    },
    /** True when the command was for it. */
    command(cmd) {
      if (box.hidden || !['up', 'down', 'left', 'right', 'first', 'last', 'pageLeft', 'pageRight', 'accept', 'menu'].includes(cmd)) return false;
      if (cmd === 'accept') { if (btns[at]) btns[at].click(); }
      else if (cmd === 'left' || cmd === 'right') { at = Math.max(0, Math.min(btns.length - 1, at + (cmd === 'left' ? -1 : 1))); paint(); }
      return true;
    },
  };
}
