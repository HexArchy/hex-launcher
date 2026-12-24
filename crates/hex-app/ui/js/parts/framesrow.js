// The switch "How games run" (src/frames.rs) in Settings. Off from the start; not there on a system that cannot tell, nor for a child.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { toast } from './toast.js';

/** `rerender` draws the page again. */
export function framesRow(rerender) {
  let v = null, busy = false;

  async function save(on) {
    busy = true; rerender();
    try { v = await api.framesSet(on); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    busy = false; rerender();
  }
  function run() {
    if (busy) return;
    if (!v.on && v.access === 'missing') { toast(t('ran.noRight'), 6000); return; }
    save(!v.on);
  }

  return {
    load: async () => { v = await api.framesView(); },
    rows: () => (v && v.available ? [{ key: 'frames', kind: 'toggle', on: v.on, run, desc: t(!v.on || v.access === 'given' ? 'ran.rowHint' : v.access === 'afterSignIn' ? 'ran.rowSoon' : 'ran.noRight') }] : []),
  };
}
