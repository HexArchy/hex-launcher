// Starts a game of another PC: looks whether it answers, wakes it when it sleeps, then hands over to Moonlight (or Steam). A calm card
// says what is being waited for; Stop and Back end the wait at once.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { api } from '../ipc.js';
import { play } from '../actions.js';
import { state } from '../state.js';
import { loadStream } from '../stream.js';
import { holdCard } from './prompt.js';
import { toast } from './toast.js';

const SOON = 500;   // a PC that is on answers sooner: no card for it
const clock = (ms) => { const s = Math.floor(ms / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0'); };

const ERRORS = ['noMoonlight', 'notPaired', 'gone'];
/** What went wrong, in one sentence. */
export const streamError = (e, pc) => { const k = String((e && e.message) || e); return t('sm.e.' + (ERRORS.includes(k) ? k : 'failed'), { pc }); };

let run = 0;   // one wait at a time

/** Resolves true when the PC answers, or when the user wants to try all the same. */
export async function reachPc(pc) {
  const my = ++run;
  let card = null, end = null;
  const over = new Promise((r) => { end = r; });
  const stop = () => { if (my === run) run++; api.streamWakeStop().catch(() => {}); if (card) card.close(); end(false); };
  const show = (title, text, buttons) => { if (card) card.close(); card = holdCard({ title, text, buttons, back: stop }); };
  const early = setTimeout(() => { if (my === run) show(t('sm.look', { pc: pc.name }), '', [[t('sm.stop'), stop]]); }, SOON);

  const work = async () => {
    let r = await api.streamReach(pc.id);
    clearTimeout(early);
    if (my !== run) return false;
    if (r === 'asleep') {
      const began = Date.now(), time = h('span', { class: 'wake-time', 'aria-hidden': 'true' }, '0:00');
      show(t('sm.wake', { pc: pc.name }), t('sm.wakeHint'), [[t('sm.stop'), stop]]);
      card.add(time);
      const tick = setInterval(() => { time.textContent = clock(Date.now() - began); }, 1000);
      try { r = await api.streamWake(pc.id); } finally { clearInterval(tick); }
      if (my !== run) return false;
    }
    if (r === 'up') { if (card) card.close(); return true; }
    if (r === 'stopped') { if (card) card.close(); return false; }
    return new Promise((res) => {
      const done = (yes) => () => { run++; card.close(); res(yes); };
      card && card.close();
      card = holdCard({ title: t('sm.silent', { pc: pc.name }), text: t(r === 'late' ? 'sm.lateHint' : 'sm.silentHint'), buttons: [[t('sm.try'), done(true)], [t('launch.close'), done(false)]], focus: 1, back: done(false) });
    });
  };
  try { return await Promise.race([work(), over]); }
  catch (e) { if (my === run) { if (card) card.close(); toast(streamError(e, pc.name), 6000); } return false; }
  finally { clearTimeout(early); }
}

/** `how`: see routeOf in stream.js. */
export async function playFrom(g, pc, how) {
  if (how === 'steam') {
    try { await api.streamStart(pc.id, how, g.id); toast(t('sm.steamHint', { pc: pc.name }), 8000); }
    catch (e) { console.error(e); toast(streamError(e, pc.name), 6000); }
    return;
  }
  if (!(await reachPc(pc))) return;
  // for this start the game counts as installed and has no store here: no Steam account, licence or launcher of this PC is asked about
  await play(g.id, null, { ...g, installed: true, source: 'custom' }, async () => {
    try { await api.streamStart(pc.id, how, g.id); }
    catch (e) { throw /already/i.test(String(e)) ? e : Object.assign(new Error(String(e)), { said: streamError(e, pc.name) }); }
  }, pc.name);
}

/** GeForce NOW: at the game through the user's own shortcut, else the app only. Hex cannot follow such a game, so there is no launch screen. */
export async function playCloud(g) {
  const c = state.streaming.view.cloud;
  try {
    const there = await api.cloudStart(g.id);
    toast(t(there ? 'gfn.starting' : c && c.shortcuts ? 'gfn.openedTip' : 'gfn.opened'), there ? 4000 : 8000);
    if (there !== c.games.includes(g.id)) loadStream();   // a shortcut was made or removed since
  } catch (e) {
    console.error(e);
    const gone = String((e && e.message) || e) === 'noCloud';
    toast(t(gone ? 'gfn.gone' : 'gfn.fail'), 6000);
    if (gone) loadStream();
  }
}

/** From Settings: Hex or the desktop of a PC, without a game. */
export async function openPc(pc, how) {
  if (!(await reachPc(pc))) return;
  try { await api.streamStart(pc.id, how, null); toast(t('sm.opening', { pc: pc.name })); }
  catch (e) { console.error(e); toast(streamError(e, pc.name), 6000); }
}
