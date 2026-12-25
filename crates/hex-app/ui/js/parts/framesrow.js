// The switch "How games run" (src/frames.rs) in Settings. Off from the start; not there on a system that cannot tell, nor for a child.
// Windows lets an account see frames only when it is in one of its groups. Hex asks for that when the switch is turned on and at no other time,
// says what it means, and the same row takes it back.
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
    try { v = await ask(); } catch (e) { console.error(e); toast(t(e === 'declined' ? 'ran.declined' : 'toast.saveFail')); }
    busy = false; rerender();
  }
  const save = (on) => change(() => api.framesSet(on)), allow = (on) => change(() => api.framesAllow(on));
  const cancel = { label: t('ask.cancel'), run: () => {} };

  function run() {
    if (busy) return;
    const at = rl.el('frames');
    if (!v.on && v.access === 'missing') openMenu(at, [cancel, { label: t('ran.allow'), run: () => allow(true) }], { title: t('ran.allowAsk'), note: t('ran.allowNote'), full: true });
    else if (v.given) openMenu(at, [cancel, { label: t(v.on ? 'ran.off' : 'ran.on'), run: () => save(!v.on) }, { label: t('ran.takeBack'), run: () => allow(false) }], { title: t('ran.row'), note: t('ran.takeBackNote'), full: true });
    else save(!v.on);
  }

  return {
    load: async () => { v = await api.framesView(); },
    rows: () => (v && v.available ? [{ key: 'frames', kind: 'toggle', on: v.on, run, desc: t(!v.on || v.access === 'given' ? 'ran.rowHint' : v.access === 'afterSignIn' ? 'ran.rowSoon' : 'ran.noRight') }] : []),
  };
}
