// The opening before the very first screen: the five facets of the mark come together out of the dark, with one soft chord, and the mark
// takes its place on the first page of the setup. Same light, same timing and same sound as the Windows setup program (crates/hex-setup),
// so the two read as one; macOS and Linux begin here. Only main.js calls it, only for a first start: three seconds, any button skips it,
// nothing waits for it. Without motion ("reduce motion") there is no opening at all.
// The sound is made by crates/hex-setup/src/synth.rs (`studio sounds`), not recorded.
import { h } from '../dom.js';
import { state } from '../state.js';
import { t } from '../i18n.js';
import { FACETS, facetMark } from './mark.js';

const LOCK = 1550, GO = 2150, END = 3000;   // ms: the mark is whole (the chord), it leaves for its place, the setup stands
const FAR = 30;                             // how far out the facets start, in units of the mark
const OUT = 'cubic-bezier(.16, .84, .3, 1)', GLIDE = 'cubic-bezier(.6, 0, .2, 1)';

/** `still`: design-time, the picture at that millisecond. */
export function playOpening(wizard, about = {}) {
  try { begin(wizard, about); } catch (e) {
    // an old WebView without one of the calls below: the setup behind the picture must be reachable all the same
    console.warn('opening', e);
    state.opening = null;
    wizard.classList.remove('opening');
    for (const el of document.querySelectorAll('.op')) el.remove();
  }
}

function begin(wizard, { sound = true, still = null }) {
  if (document.documentElement.classList.contains('reduce-motion')) return;
  const white = facetMark('white'), colour = facetMark('colour');
  const mark = h('div', { class: 'op-mark' }, white, colour);
  const light = h('div', { class: 'op-light' }), back = h('div', { class: 'op-back' }, light);
  const root = h('div', { class: 'op', 'aria-hidden': 'true' }, back, mark, h('p', { class: 'op-skip' }, t('open.skip')));
  document.getElementById('app').append(root);
  wizard.classList.add('opening');
  const runs = [];
  const run = (el, frames, delay, duration, easing = 'linear') => runs.push(el.animate(frames, { delay, duration, easing, fill: 'both' }));

  for (const svg of [white, colour]) {
    [...svg.children].forEach((p, i) => {
      const [x, y] = FACETS[i][2], start = 120 + i * 90;
      run(p, [{ transform: `translate(${x * FAR}px, ${y * FAR}px) scale(.86)` }, { transform: 'none' }], start, LOCK - start, OUT);
      run(p, [{ opacity: 0 }, { opacity: 1 }], start, 620, 'ease-out');
    });
  }
  run(colour, [{ opacity: 0.35 }, { opacity: 1, offset: 0.62 }, { opacity: 1, offset: 0.72 }, { opacity: 0 }], 300, GO + 350 - 300, 'ease-in-out');
  run(white, [{ opacity: 0.25 }, { opacity: 1 }], LOCK, 500, 'ease-in-out');
  run(light, [{ opacity: 0, transform: 'scale(.7)' }, { opacity: 0.45, transform: 'scale(.9)', offset: 0.68 }, { opacity: 1, transform: 'scale(1)', offset: 0.76 }, { opacity: 0.4, transform: 'scale(1.12)' }], 0, GO, 'ease-out');
  run(root.lastChild, [{ opacity: 0 }, { opacity: 1, offset: 0.3 }, { opacity: 1, offset: 0.8 }, { opacity: 0 }], 500, GO - 500);

  // the mark of the setup page is where it lands; its size and place are only known when that page stands
  const fixed = runs.length;
  const land = () => {
    // the page slides in by itself; behind the opening it stands still, or the place would be measured on the way
    for (const a of wizard.getAnimations({ subtree: true })) if (a.effect.getComputedTiming().endTime !== Infinity) a.finish();
    const goal = wizard.querySelector('.wz-mark'), a = mark.getBoundingClientRect(), b = goal && goal.getBoundingClientRect();
    if (b && b.width) run(mark, [{ transform: 'none' }, { transform: `translate(${b.left + b.width / 2 - a.left - a.width / 2}px, ${b.top + b.height / 2 - a.top - a.height / 2}px) scale(${b.width / a.width})` }], GO, END - GO - 100, GLIDE);
    else run(mark, [{ opacity: 1 }, { opacity: 0 }], GO, 400);
    run(back, [{ opacity: 1 }, { opacity: 0 }], GO + 150, END - GO - 250, 'ease-in-out');
    const body = wizard.querySelector('.wz-body');
    if (body) run(body, [{ opacity: 0 }, { opacity: 1 }], GO + 400, END - GO - 400, 'ease-out');
  };
  land();
  // the window changed its size on the way (it may go full screen at the start): the place is another one
  const again = () => {
    const at = runs[0].currentTime, old = runs.splice(fixed);
    for (const a of old) a.cancel();
    land();
    for (const a of runs.slice(fixed)) { a.currentTime = at; if (still != null) a.pause(); }
  };
  window.addEventListener('resize', again);

  if (still != null) { for (const r of runs) { r.pause(); r.currentTime = still; } return; }

  let audio = null;
  if (sound) {
    try {   // no device, no decoder, not allowed: the picture does not mind
      audio = new Audio('media/opening.mp3');
      audio.volume = 0.7;
      audio.play()?.catch(() => {});
    } catch { audio = null; }
  }
  let over = false;
  const done = () => {
    if (over) return;
    over = true;
    state.opening = null;
    clearTimeout(timer);
    window.removeEventListener('pointerdown', skip, true);
    window.removeEventListener('resize', again);
    wizard.classList.remove('opening');
    root.remove();
    for (const r of runs) r.cancel();
  };
  /** Any button: a short fade instead of a cut, in the picture and in the sound. */
  const skip = (e) => {
    if (e) { e.preventDefault(); e.stopPropagation(); }
    if (over || state.opening !== skip) return;
    state.opening = () => {};
    root.style.transition = 'opacity 180ms ease';
    root.style.opacity = '0';
    for (const r of runs) if (r.effect.target.classList.contains('wz-body')) r.cancel();
    if (audio) { const a = audio, fade = setInterval(() => { a.volume = Math.max(0, a.volume - 0.07); if (!a.volume) { clearInterval(fade); a.pause(); } }, 20); }
    setTimeout(done, 190);
  };
  const timer = setTimeout(done, END);
  state.opening = skip;   // input.js gives it every command of the keyboard and the gamepad
  window.addEventListener('pointerdown', skip, true);
}
