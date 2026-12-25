// The one row "Proton version" among the launch options of a game (src/proton.rs). It is there only for Windows games that Steam plays through Proton.
// The choice is Steam's own setting: Hex asks before it closes a running Steam, and where Steam has to stay up (Game Mode) the row leads to Steam.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { toast } from './toast.js';
import { openMenu } from './menu.js';

const ERR = { 'game-running': 'sw.err.game', 'shutdown-timeout': 'sw.err.timeout', 'shutdown-failed': 'sw.err.timeout', 'start-failed': 'sw.err.start', busy: 'se.err.busy', unreadable: 'pt.err.file', gone: 'pt.err.gone' };

/** `el()`: the row on the page; `shown(id)`: this game's page is still open. */
export function createProtonRow({ el, rerender, shown }) {
  let info = null, id = null, busy = false;
  const label = (name) => (name == null ? t('pt.steam') : (info.tools.find((x) => x.name === name) || { label: name }).label);

  async function load(game) {
    if (id !== game) info = null;
    id = game;
    let r = null;
    try { r = await api.protonInfo(game); } catch (e) { console.error(e); }
    if (id !== game) return;
    info = r;
    if (shown(game)) rerender();
  }
  async function change(game, tool, anyway = false) {
    if (busy) return;
    busy = true; rerender();
    let ask = false;
    try {
      const r = await api.protonSet(game, tool, anyway);
      if (id === game) info = r.info;
      toast(t(r.saved ? 'pt.saved' : 'pt.done'));
    } catch (e) {
      console.warn('proton', e);
      if (String(e) === 'saves' && shown(game)) ask = true; else toast(t(ERR[String(e)] || 'pt.err.other'));
    }
    busy = false;
    if (!shown(game)) return;
    rerender();
    if (ask) openMenu(el(), [{ label: t('ask.cancel'), run: () => {} }, { label: t('pt.anyway'), run: () => change(game, tool, true) }], { title: t('pt.noCopy'), align: 'right' });
    else load(game);
  }
  function choose(game, tool) {
    if (tool === info.current) return;
    if (info.running) openMenu(el(), [{ label: t('ask.cancel'), run: () => {} }, { label: t('pt.do'), run: () => change(game, tool) }], { title: t('pt.ask'), align: 'right' });
    else change(game, tool);
  }
  async function pick() {
    if (busy) return;
    const game = id;
    await load(game);   // Steam may have been opened, closed or told otherwise since
    if (!info || !shown(game)) return;
    if (!info.canSet) { toast(t('mg.opening', { app: 'Steam' })); api.protonOpen(game).catch((e) => { console.error(e); toast(t('pt.err.other')); }); return; }
    const names = [null, ...info.tools.map((x) => x.name), ...(info.current && !info.tools.some((x) => x.name === info.current) ? [info.current] : [])];
    const items = names.map((n) => ({ label: label(n), check: n === info.current, run: () => choose(game, n) }));
    openMenu(el(), items, { title: t('pt.row'), note: t('pt.note'), align: 'right', index: Math.max(0, items.findIndex((i) => i.check)) });
  }
  return {
    load,
    /** Something other than Steam's own choice is set. */
    get own() { return !!info && info.current != null; },
    rows: () => (info ? [{ key: 'proton', kind: 'action', ...(info.canSet ? { chev: true } : { mark: 'steam' }), label: t('pt.row'), desc: t(busy ? 'pt.working' : info.canSet ? 'pt.hint' : 'pt.inSteam'), value: label(info.current), run: pick }] : []),
    clear() { info = null; id = null; },
  };
}
