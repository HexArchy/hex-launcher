// Correcting a session Hex counted wrong (the PC was left on): shorter, out, or its real length again. In the history and on the game's second screen.
// `s`: { copy, title, start, secs: how long it counts, full: how long it was }. The backend never makes one longer than it was.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { fmtDur } from '../util.js';
import { isChild } from '../state.js';
import { openMenu } from './menu.js';
import { askPin } from './pinpad.js';
import { offerUndo } from '../undo.js';
import { toast } from './toast.js';
import { sessionWhen, titleOf } from '../views/history.js';

const STEPS = [15, 30, 60, 120, 180, 240, 360, 480, 720].map((m) => m * 60);

/** Sets the length; the message has the way back, which asks for no second PIN. */
async function fix(s, secs, done) {
  const send = (to, pin) => api.sessionFix(s.copy, s.start, to, pin);
  let pin = null;
  try {
    if (isChild()) {
      pin = await askPin({ title: t('pin.parent'), hint: t('sf.pin'), run: async (p) => { await send(secs, p); return p; } });
      if (pin == null) return;
    } else await send(secs, null);
  } catch (e) { console.error(e); toast(t('sf.fail')); return; }
  const name = { t: titleOf(s) };
  offerUndo(secs === 0 ? t('sf.gone', name) : t(secs >= s.full ? 'sf.back' : 'sf.shortened', { ...name, d: fmtDur(secs) }), { run: async () => { await send(s.secs, pin); done(); } });
  done();
}

/** `open`: the way to the game's page, where the row had one. */
export function sessionMenu(anchor, s, { at, open, done, align } = {}) {
  const title = `${titleOf(s)}, ${sessionWhen(s)}`, how = { at, align };
  const cut = s.full > s.secs, steps = STEPS.filter((n) => n < s.secs - 60).slice(-6);
  openMenu(anchor, [
    ...(open ? [{ label: t('sf.open'), run: open }] : []),
    ...(steps.length ? [{ label: t('sf.short') + '…', run: () => openMenu(anchor, steps.map((n) => ({ label: fmtDur(n), run: () => fix(s, n, done) })), { ...how, title: t('sf.shortTo'), note: title }) }] : []),
    ...(cut ? [{ label: t('sf.whole', { d: fmtDur(s.full) }), run: () => fix(s, s.full, done) }] : []),
    { label: t('sf.out'), run: () => fix(s, 0, done) },
  ], { ...how, title, note: cut ? t('sf.was', { d: fmtDur(s.full) }) : fmtDur(s.secs) });
}

/** The sessions that were taken out: choosing one brings it back. */
export function removedMenu(anchor, list, { at, done, align } = {}) {
  openMenu(anchor, list.map((s) => ({ label: titleOf(s), desc: `${sessionWhen(s)}, ${fmtDur(s.full)}`, run: () => fix(s, s.full, done) })), { at, align, title: t('sf.removedAsk') });
}
