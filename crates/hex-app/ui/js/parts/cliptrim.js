// "Trim" in the viewer of the gallery (loaded on first use): the clip, a strip of its pictures, a start and an end, one button. A piece can
// begin only at a key frame, because nothing is encoded again; the start moves from one to the next, so what is shown is what is saved.
// The original stays as it is, the piece becomes a new clip beside it.
import { h } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { t, locale } from '../i18n.js';
import { toast } from './toast.js';

const SHORTEST = 1, STEP = 0.5, PICTURES = 12;
const clock = (s) => `${Math.floor(s / 60)}:${(s % 60).toLocaleString(locale(), { minimumIntegerDigits: 2, minimumFractionDigits: 1, maximumFractionDigits: 1 })}`;
const tenth = (s) => Math.round(s * 10) / 10;

/** `info`: { secs, starts } of the backend. `onClose(new)`: closed; `new` = the clip that was made, { name, at, size }, or null. `onHints`: what the keys do has changed. */
export function openTrim(root, it, info, { muted, onClose, onHints }) {
  const starts = info.starts.filter((s) => s <= info.secs - SHORTEST);
  let first = 0, to = info.secs, cur = 0, playing = 0, saving = false, gone = false;
  const from = () => starts[first];
  const whole = () => first === 0 && tenth(to) >= tenth(info.secs);   // nothing is cut off yet: there is nothing to save. By tenths: the mouse sets the end so

  const video = h('video', { class: 'tr-video', playsinline: true, preload: 'auto' });
  video.muted = muted;
  const length = h('span');
  const pictures = Array.from({ length: PICTURES }, () => h('canvas'));
  const grip = (key, n) => h('button', { class: 'tr-grip ringable', type: 'button', tabindex: '-1', role: 'slider', 'aria-label': t(key), 'aria-valuemin': '0', 'aria-valuemax': String(Math.round(info.secs)), onfocus: () => focus(n) });
  const gFrom = grip('tr.start', 0), gTo = grip('tr.end', 1);
  const before = h('i', { class: 'tr-off' }), after = h('i', { class: 'tr-off end' }), head = h('i', { class: 'tr-head', hidden: true });
  const strip = h('div', { class: 'tr-strip' }, h('div', { class: 'tr-film', 'aria-hidden': 'true' }, pictures), before, after, head, gFrom, gTo);
  const what = h('span'), when = h('b'), label = h('span', { class: 'tr-at' }, what, when);   // which end is held, and where it stands
  const save = h('button', { class: 'play ringable tr-save', type: 'button', tabindex: '-1', onclick: () => keep() }, t('tr.save'));
  const el = h('div', { class: 'tr', role: 'dialog', 'aria-label': t('tr.title') },
    h('div', { class: 'tr-top' }, h('b', { role: 'heading', 'aria-level': '1' }, t('tr.title')), length), video,
    h('div', { class: 'tr-edit' }, strip, h('div', { class: 'tr-times' }, label)), save);
  const stops = [gFrom, gTo, save];

  function focus(n) { cur = n; stops.forEach((b, i) => b.classList.toggle('is-focus', i === n)); place(); onHints(); }
  /** The label under the grip that is marked, never past the ends of the strip. */
  function place() {
    label.hidden = cur > 1;
    if (cur > 1) return;
    const s = cur === 0 ? from() : to;
    what.textContent = t(cur === 0 ? 'tr.start' : 'tr.end'); when.textContent = clock(s);
    const room = strip.clientWidth, w = label.offsetWidth;
    label.style.transform = `translateX(${Math.max(0, Math.min(room - w, s / info.secs * room - w / 2))}px)`;
  }
  window.addEventListener('resize', place);
  function paint() {
    const a = from() / info.secs * 100, b = to / info.secs * 100;
    before.style.width = a + '%'; after.style.width = 100 - b + '%';
    gFrom.style.left = a + '%'; gTo.style.left = b + '%';
    place();
    for (const [g, s] of [[gFrom, from()], [gTo, to]]) { g.setAttribute('aria-valuenow', String(tenth(s))); g.setAttribute('aria-valuetext', clock(s)); }
    length.textContent = t('tr.length', { n: clock(to - from()) });
    save.setAttribute('aria-disabled', String(whole()));
  }

  // one seek at a time: a held stick asks for more than a decoder can do
  let want = null;
  function show(s) { want = Math.min(s, info.secs - 0.05); if (!video.seeking) { video.currentTime = want; want = null; } }
  video.addEventListener('seeked', () => { if (want != null) show(want); });
  video.addEventListener('error', () => { if (!gone) { toast(t('md.brokenVideo'), 5000); close(null); } });

  function stop() {
    if (!playing) return;
    cancelAnimationFrame(playing); playing = 0;
    video.pause(); head.hidden = true;
    show(cur === 1 ? to : from());
    onHints();
  }
  function play() {
    if (playing) { stop(); return; }
    want = null;
    video.currentTime = from();
    head.hidden = false;
    video.play().catch(() => stop());
    const tick = () => {
      if (!playing) return;
      if (video.ended || (!video.seeking && video.currentTime >= to)) { stop(); return; }
      head.style.transform = `translateX(${video.currentTime / info.secs * strip.clientWidth}px)`;
      playing = requestAnimationFrame(tick);
    };
    playing = requestAnimationFrame(tick);
    onHints();
  }

  function setFrom(n) {
    n = Math.max(0, Math.min(starts.length - 1, n));
    while (n > 0 && starts[n] > to - SHORTEST) n--;
    stop();
    if (n !== first) { first = n; paint(); }
    show(from());
  }
  function setTo(s) { stop(); to = Math.min(info.secs, Math.max(from() + SHORTEST, s)); paint(); show(to); }
  function move(steps) { if (saving) return; if (cur === 0) setFrom(first + steps); else if (cur === 1) setTo((to === info.secs && steps < 0 ? Math.ceil(to / STEP) * STEP : to) + steps * STEP); }

  async function keep() {
    if (saving || whole()) return;
    stop();
    saving = true;
    save.textContent = t('tr.saving');
    save.setAttribute('aria-disabled', 'true');
    let made = null;
    try { made = await api.mediaTrim(it.path, from(), to); } catch (e) { const why = { full: 'tr.full', folder: 'tr.folder' }[e]; if (!why) console.error(e); if (!gone) toast(t(why || 'tr.fail'), 5000); }
    saving = false;
    if (made) toast(t('tr.saved'));
    if (gone) return;
    if (made) { close(made); return; }
    save.textContent = t('tr.save');
    paint();
  }

  function close(made = null) {
    if (gone || saving) return;
    dispose();
    onClose(made);
  }
  const drop = (v) => { v.pause(); v.removeAttribute('src'); v.load(); };
  function dispose() { gone = true; window.removeEventListener('resize', place); cancelAnimationFrame(playing); playing = 0; drop(video); el.remove(); }

  /** The strip fills from left to right; a second decoder does it and is given back. */
  async function film() {
    const v = document.createElement('video');
    v.muted = true; v.preload = 'auto';
    const once = (ev) => new Promise((ok, no) => { v.addEventListener(ev, ok, { once: true }); v.addEventListener('error', no, { once: true }); });
    try {
      const ready = once('loadeddata');
      v.src = imgUrl(it.path);
      await ready;
      for (const [i, c] of pictures.entries()) {
        if (gone) break;
        const there = once('seeked');
        v.currentTime = Math.min(info.secs - 0.05, (i + 0.5) / PICTURES * info.secs);
        await there;
        const k = devicePixelRatio || 1, w = c.width = Math.max(1, Math.round(c.clientWidth * k)), hh = c.height = Math.max(1, Math.round(c.clientHeight * k));
        const s = Math.max(w / v.videoWidth, hh / v.videoHeight);
        c.getContext('2d').drawImage(v, (w - v.videoWidth * s) / 2, (hh - v.videoHeight * s) / 2, v.videoWidth * s, v.videoHeight * s);
      }
    } catch (e) { console.warn('strip', e); }
    drop(v);
  }

  // ---- mouse and touch: the nearer end follows
  const at = (e) => { const r = strip.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * info.secs; };
  const nearest = (s) => starts.reduce((best, x, i) => (Math.abs(x - s) < Math.abs(starts[best] - s) ? i : best), 0);
  const drag = (e) => { if (cur === 0) setFrom(nearest(at(e))); else setTo(tenth(at(e))); };
  strip.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || saving) return;
    e.preventDefault();
    const s = at(e);
    focus(e.target === gFrom ? 0 : e.target === gTo ? 1 : Math.abs(s - from()) <= Math.abs(s - to) ? 0 : 1);
    strip.setPointerCapture(e.pointerId);
    if (!e.target.closest('.tr-grip')) drag(e);
  });
  strip.addEventListener('pointermove', (e) => { if (strip.hasPointerCapture(e.pointerId) && cur < 2) drag(e); });
  video.addEventListener('click', () => { if (!saving) play(); });
  save.addEventListener('pointerenter', () => focus(2));

  root.append(el);
  video.src = imgUrl(it.path);
  paint();
  focus(starts.length > 1 ? 0 : 1);
  show(from());
  film();

  return {
    dispose,
    hints: () => (cur < 2 ? [['sides', 'tr.h.move'], ['updown', 'tr.h.ends'], ['accept', playing ? 'tr.h.stop' : 'tr.h.play'], ['back', 'hint.back']] : [...(whole() ? [] : [['accept', 'hint.select']]), ['back', 'hint.back']]),
    command(cmd) {
      switch (cmd) {
        case 'left': move(-1); break;
        case 'right': move(1); break;
        case 'pageLeft': move(-10); break;
        case 'pageRight': move(10); break;
        case 'up': focus(Math.max(0, cur - 1)); break;
        case 'down': focus(Math.min(2, cur + 1)); break;
        case 'accept': if (cur === 2) keep(); else if (!saving) play(); break;
        case 'back': close(null); break;
        default:
      }
    },
  };
}
