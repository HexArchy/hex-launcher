// A list of folders for places where the system has no dialog (Steam Deck's Game Mode, a desktop without portals): a menu per folder,
// so a controller is enough. The backend (src/dialogs.rs) asks with `pick-path` and waits for the answer; a closed menu is "cancelled".
import { api, onPickPath } from '../ipc.js';
import { openMenu } from './menu.js';
import { t } from '../i18n.js';

const short = (p, n = 56) => (p.length <= n ? p : '…' + p.slice(-(n - 1)));

async function show(ask, dir, byItself = false) {
  let l;
  try { l = await api.pathList(dir); } catch (e) { console.error(e); api.pathPicked(null).catch(() => {}); return; }
  let went = false;
  const go = (run) => () => { went = true; run(); };
  const open = (p) => go(() => show(ask, p));
  const pick = (p) => go(() => api.pathPicked(p).catch((e) => console.error(e)));
  const items = [
    ...(ask.folder && l.path ? [{ label: t('pick.here'), run: pick(l.path) }] : []),
    ...(l.path ? [{ label: t('pick.up'), run: open(l.parent) }] : []),
    ...l.files.map((f, i) => ({ label: f.name, sep: i === 0, run: pick(f.path) })),
    ...l.folders.map((f, i) => ({ label: f.name + (l.path ? ' ›' : ''), sep: i === 0, run: open(f.path) })),
  ];
  if (!items.length) items.push({ label: t('ask.cancel'), run: () => {} });
  // choosing an item closes the menu first, so "cancelled" is known a moment later
  openMenu(null, items, { byItself, title: l.path ? short(l.path) : ask.title, onclose: () => setTimeout(() => { if (!went) api.pathPicked(null).catch(() => {}); }, 0) });
}

export function mountPathPicker() {
  // the menu that asked closes first
  onPickPath((ask) => setTimeout(() => show(ask, null, true), 0)).catch(() => {});
}
