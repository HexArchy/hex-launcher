// The switch "How games run" (src/frames.rs) in Settings. Off from the start; not there on a system that cannot tell, nor for a child.
// Windows lets an account see frames only when it is in one of its groups. Hex asks for that when the switch is turned on and at no other time,
// says what it means, and offers to give it back when the switch is turned off.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { toast } from './toast.js';
import { openMenu } from './menu.js';

/** `rl`: the list of rows of the page, `rerender` draws it again. */
export function framesRow(rl, rerender) {
  let v = null, busy = false;

  async function change(ask) {
    if (busy) return;
    busy = true; rerender();
    try { v = await ask(); } catch (e) { console.error(e); toast(t({ declined: 'ran.declined', cannot: 'ran.cannot' }[e] || 'toast.saveFail')); }
    busy = false; rerender();
  }
  const save = (on) => change(() => api.framesSet(on)), allow = (on) => change(() => api.framesAllow(on));

  function run() {
    if (busy) return;
    const cancel = { label: t('ask.cancel'), run: () => {} }, off = { label: t('ran.off'), run: () => save(false) };
    const ask = (title, note, items) => openMenu(rl.el('frames'), items, { title: t(title), note: t(note), full: true });
    // on without the right: somebody took it away, and nothing is measured until there is a new yes
    if (v.access === 'missing') ask('ran.allowAsk', 'ran.allowNote', [cancel, { label: t('ran.allow'), run: () => allow(true) }, ...(v.on ? [off] : [])]);
    else if (v.on && v.given) ask('ran.row', 'ran.takeBackNote', [off, { label: t('ran.takeBack'), run: () => allow(false) }, cancel]);
    else save(!v.on);
  }

  return {
    load: async () => { v = await api.framesView(); },
    rows: () => (v && v.available ? [{ key: 'frames', kind: 'toggle', on: v.on, run, desc: t(!v.on || v.access === 'given' ? 'ran.rowHint' : v.access === 'afterSignIn' ? 'ran.rowSoon' : 'ran.noRight') }] : []),
  };
}
