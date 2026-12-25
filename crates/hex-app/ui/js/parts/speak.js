// "Read the screen aloud" (Settings > Window, off by default): a voice of the system says what has the focus. parts/a11y.js loads this file
// when the setting is on and calls it with every move. Short on purpose: name, state, position; a longer description only after a pause.
// Voices that send the text away are never used. It keeps quiet while a screen reader runs, behind other windows and under a game.
import { lang, t } from '../i18n.js';
import { state } from '../state.js';
import { api } from '../ipc.js';

const WAIT = 120;       // ms a thing must keep the focus before it is named: holding an arrow says only where it stops
const PAUSE = 700;      // before the description
const MOST = 180;       // characters of one phrase
const synth = window.speechSynthesis || null;
const clean = (s) => String(s || '').replace(/\s+/g, ' ').trim();
const cut = (s) => (s.length > MOST ? s.slice(0, s.lastIndexOf(' ', MOST) > 40 ? s.lastIndexOf(' ', MOST) : MOST) : s);

/** A voice of this computer for the language; the system's own choice first. Null when there is none. */
export function pickVoice(voices, language) {
  const fit = voices.filter((v) => v.localService && String(v.lang).toLowerCase().replace('_', '-').split('-')[0] === language.split('-')[0]);
  return fit.find((v) => v.default) || fit[0] || null;
}

/** Name, value, state, position: only what is there, with pauses between. */
export const phrase = ({ name, value, stateText, pos }) => [cut(clean(name)), cut(clean(value)), stateText, pos ? t('a11y.of', { i: pos[0], n: pos[1] }) : ''].filter(Boolean).join('. ');

function stateOf(el) {
  const a = (k) => el.getAttribute(k), role = a('role');
  if (el.disabled || a('aria-disabled') === 'true') return t('a11y.disabled');
  if (role === 'switch') return t(a('aria-checked') === 'true' ? 'a11y.on' : 'a11y.off');
  if (a('aria-checked') === 'true' || a('aria-pressed') === 'true' || a('aria-current') === 'true') return t('a11y.chosen');
  if (a('aria-expanded')) return t(a('aria-expanded') === 'true' ? 'a11y.open' : 'a11y.closed');
  if (role === 'slider' && a('aria-valuenow') != null) return a('aria-valuenow') + '%';
  return '';
}
function posOf(el) {
  if (el.hasAttribute('aria-posinset')) return [+el.getAttribute('aria-posinset'), +el.getAttribute('aria-setsize')];
  const role = el.getAttribute('role') || '';
  if (!/^(menuitem|tab)/.test(role)) return null;
  const all = [...el.parentElement.children].filter((e) => (e.getAttribute('role') || '').startsWith(role.slice(0, 3)));
  return all.length > 1 ? [all.indexOf(el) + 1, all.length] : null;
}
/** The words a reader would hear: without the signs that are only drawn, and what stands apart on the screen is said apart. */
export function wordsOf(el) {
  const words = (n) => {
    if (n.nodeType !== 1) return n.nodeType === 3 ? n.textContent : '';
    if (n.hidden || n.getAttribute('aria-hidden') === 'true') return ' ';
    const own = [...n.childNodes].map(words).join(''), look = getComputedStyle(n).display;
    return look === 'none' ? ' ' : look === 'inline' ? own : ' ' + own + ' ';
  };
  return clean([...el.childNodes].map(words).join(' '));
}
const nameOf = (el) => el.getAttribute('aria-label') || clean((document.getElementById(el.getAttribute('aria-labelledby')) || {}).textContent) || '';
/** The name of a layer: its own, or that of the menu or the dialog inside it, which is the question it asks. */
export const titleOf = (layer) => { const box = !nameOf(layer) && layer.querySelector('[role=menu], [role=dialog]'); return cut(clean(nameOf(box || layer))); };
/** What is said about an element: at once, and after a pause. */
export function about(el) {
  if (el.matches('.st-row')) {
    const part = (c) => { const e = el.querySelector(c); return e && !e.hidden ? e.textContent : ''; };
    return [phrase({ name: part('.st-l'), value: part('.st-v'), stateText: stateOf(el) }), part('.st-d')];
  }
  const field = el.matches('input, textarea');
  const text = nameOf(el) || (el.matches('[role=dialog], .screen, .overlay') ? '' : wordsOf(el));
  return [phrase({ name: text, value: field ? el.value : '', stateText: stateOf(el), pos: posOf(el) }), el.getAttribute('aria-description') || (el.title && clean(el.title) !== clean(text) ? el.title : '')];   // the clock and the trophies show numbers only
}

let on = false, quiet = false, native = false, voice = null, timer = 0, later = 0, layerNow = null, titleNow = '';
const allowed = () => on && !quiet && !document.hidden && document.hasFocus() && state.stage !== 'play';

function stop() {
  clearTimeout(timer); clearTimeout(later);
  if (synth && (synth.speaking || synth.pending)) synth.cancel();
  if (native && native.busy) { native.busy = false; api.speakAloud('', lang()).catch(() => {}); }
}
function speak(text) {
  if (!text || !allowed()) return;
  if (native) { native.busy = true; api.speakAloud(text, lang()).catch(() => {}); return; }
  if (!voice) return;
  const u = new SpeechSynthesisUtterance(text);
  u.voice = voice; u.lang = voice.lang; u.rate = 1.1;
  synth.speak(u);
}

export function speakFocus(el, layer) {
  stop();
  if (!allowed()) return;
  const named = layer ? titleOf(layer) : '', title = layer !== layerNow || named !== titleNow ? named : '';   // another menu or question in the same place is new too
  timer = setTimeout(() => {
    if (!el.isConnected) return;
    layerNow = layer; titleNow = named;
    const [now, more] = about(el), head = title && title !== now && !now.startsWith(title) ? title + (/[.?!]$/.test(title) ? ' ' : '. ') : '';
    speak(head + now);
    if (more) later = setTimeout(() => speak(cut(clean(more))), PAUSE + (head + now).length * 60);
  }, WAIT);
}
/** A message waits for what is being said and goes with the next move. */
export function speakMessage(text) {
  clearTimeout(later);
  setTimeout(() => speak(cut(clean(text))), WAIT + 40);
}

const voices = () => new Promise((res) => {
  if (!synth) { res([]); return; }
  const now = synth.getVoices();
  if (now.length) { res(now); return; }
  const done = () => { clearTimeout(limit); synth.removeEventListener('voiceschanged', done); res(synth.getVoices()); };
  const limit = setTimeout(done, 1500);
  synth.addEventListener('voiceschanged', done);
});
const readerRuns = () => api.screenReader().then((v) => { quiet = v === true; if (quiet) stop(); }).catch(() => { quiet = false; });
const onBlur = () => stop();

/** False when the system has no voice for the language of Hex. */
export async function startSpeech() {
  on = true;
  window.addEventListener('focus', readerRuns);
  window.addEventListener('blur', onBlur);
  document.addEventListener('visibilitychange', onBlur);
  await readerRuns();
  voice = pickVoice(await voices(), lang());
  native = !voice && (await api.speakAloud('', lang()).catch(() => false)) === true ? { busy: false } : false;
  return !!voice || !!native;
}
export function stopSpeech() {
  stop();
  on = false; layerNow = null;
  window.removeEventListener('focus', readerRuns);
  window.removeEventListener('blur', onBlur);
  document.removeEventListener('visibilitychange', onBlur);
}
