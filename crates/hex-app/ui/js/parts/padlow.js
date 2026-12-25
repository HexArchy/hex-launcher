// A word when a pad runs empty or goes away, for somebody on a couch without a taskbar. Loaded by input.js after a press; there is no timer:
// a pad nobody uses needs no message. Nothing here is written to the notes, and nothing rings.
import { api } from '../ipc.js';
import { state } from '../state.js';
import { t } from '../i18n.js';
import { toast, hideToast } from './toast.js';
import { isStageOpen } from './stage.js';
import { isAskOpen } from './ask.js';
import { isPinOpen } from './pinpad.js';
import { isPromptOpen } from './prompt.js';
import { isUpdateOpen } from './update.js';
import { isOskOpen } from './osk.js';

const LOW = 15, FINE = 30;   // per cent: told at the first, may be told again above the second
/** A pad that knows only levels has to say "empty" twice, this far apart: right after connecting the level is not to be trusted. */
export const SURE_MS = 60000;
/** Something was in the way: the next look comes sooner than usual. */
const SOON_MS = 120000;

/** Which pads need a word: `[{ key, name }]`. `told` (Set) and `seenEmpty` (Map key -> when) are kept from look to look and brought up to date. */
export function lowPads(pads, told, seenEmpty, now) {
  const count = {}, out = [], here = new Set();
  for (const p of pads) {
    const key = p.name + '#' + (count[p.name] = (count[p.name] || 0) + 1);
    here.add(key);
    const known = p.percent != null, empty = !known && !p.charging && p.level === 'empty';
    if (p.charging || (known ? p.percent > FINE : p.level === 'medium' || p.level === 'full')) told.delete(key);
    if (!empty) seenEmpty.delete(key); else if (!seenEmpty.has(key)) seenEmpty.set(key, now);
    const low = !p.charging && (known ? p.percent <= LOW : empty && now - seenEmpty.get(key) >= SURE_MS);
    if (low && !told.has(key)) out.push({ key, name: p.name });
  }
  for (const key of seenEmpty.keys()) if (!here.has(key)) seenEmpty.delete(key);
  return out;
}

const playing = () => Object.values(state.running || {}).some((r) => r !== 'closing');
const told = new Set(), seenEmpty = new Map();
const busy = () => document.hidden || playing() || isStageOpen() || !!state.opening || state.overlay === 'wizard'
  || isAskOpen() || isPinOpen() || isOskOpen() || isPromptOpen() || isUpdateOpen() || !!document.getElementById('toast')?.classList.contains('show');

/** One look at the charge. Answers with the ms after which another one is wanted sooner than usual, or 0. */
export async function look() {
  if (busy()) return SOON_MS;
  const pads = (await api.couchStatus()).pads || [], now = performance.now();
  if (busy()) return SOON_MS;
  const low = lowPads(pads, told, seenEmpty, now);
  if (low.length) {
    told.add(low[0].key);
    toast(t('pad.low', { name: low[0].name }));
  }
  return low.length > 1 ? SOON_MS : [...seenEmpty.keys()].some((k) => !told.has(k)) ? SURE_MS : 0;
}

/** Is it worth a word that the pad went away? Not when another one is there, nobody used it lately, or something else has the screen. */
export const goneCounts = ({ others, sinceUsed, hidden, away }) => !others && sinceUsed <= 60000 && !hidden && !away;

let up = false;
/** `others()`: is a pad connected? Asked again after a moment: a pad that changes its cable or is taken over by Steam comes back at once. */
export function padGone(others, sinceUsed) {
  const counts = (since) => goneCounts({ others: others(), sinceUsed: since, hidden: document.hidden, away: playing() || isStageOpen() });
  if (!counts(sinceUsed)) return;
  setTimeout(() => {
    if (!counts(0)) return;
    toast(t('pad.gone'), 5000, { gone: () => { up = false; } });
    up = true;
  }, 2000);
}
/** It is back while the message still stands: only this message goes. */
export const padBack = () => { if (up) hideToast(); };
