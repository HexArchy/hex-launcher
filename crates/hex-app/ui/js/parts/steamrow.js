// The one row "Hex in your Steam library" (Settings > Connections and add-ons). It is there only when Steam is, and asks before it closes a running Steam.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { toast } from './toast.js';

const ERR = { 'game-running': 'sw.err.game', 'shutdown-timeout': 'sw.err.timeout', 'shutdown-failed': 'sw.err.timeout', 'start-failed': 'sw.err.start', busy: 'se.err.busy', unreadable: 'se.err.file' };

export function createSteamRow({ rl, rerender, confirm }) {
  let view = null, busy = false;
  const load = async () => {
    try { view = await api.steamEntryStatus(); } catch (e) { console.warn('steam entry', e); view = null; }
    rerender();
  };
  const set = async (on) => {
    if (busy) return;
    busy = true; rerender();
    try { view = await api.steamEntrySet(on); toast(t(on ? 'se.added' : 'se.removed')); }
    catch (e) { console.error(e); toast(t(ERR[String(e)] || 'se.err.other')); }
    busy = false;
    await load();
  };
  const flip = async () => {
    if (busy) return;
    await load();   // Steam may have been opened or closed since
    if (!view || !view.available) return;
    const on = !view.installed;
    if (view.running) confirm(rl.el('steamentry'), t('se.ask'), t(on ? 'se.add' : 'se.remove'), () => set(on));
    else set(on);
  };
  return {
    load,
    rows: () => (view && view.available ? [{ key: 'steamentry', kind: 'toggle', label: t('se.row'), desc: t(busy ? 'set.d.working' : 'se.hint'), on: view.installed, run: flip }] : []),
  };
}
