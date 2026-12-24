// Custom ("сторонние") games: the "Добавить игру" flow (file picker, add, picture lookup, pick screen when ambiguous),
// file drops onto the window, edit and remove.
import { api, onCustomDrop } from './ipc.js';
import { state, gameById } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { openArtPick } from './open.js';
import { openMenu } from './parts/menu.js';

/** May the names of games go to the search of Steam, Microsoft and PlayStation (two switches in Settings, Pictures)? */
export const artByTitle = () => !state.settings || (state.settings.downloadArt !== false && state.settings.artByTitle !== false);

/** Picture lookup for a game that was just added: an exact title match is linked silently; otherwise the pick screen opens. */
async function findArt(id) {
  if (!artByTitle()) return;
  try {
    const r = await api.artCandidates(id, null, true);
    if (r.linked != null) return;
    if (r.offline) { toast(t('cg.artOffline')); return; }
    if (!r.candidates.length) { toast(t('cg.artNone')); return; }
    if (state.overlay) { toast(t('cg.artNone')); return; }   // never replace an open screen (Settings, Stats...)
    openArtPick(id, r);
  } catch (e) { console.error(e); }
}

function say(list) {
  const fresh = list.filter((r) => !r.existing);
  const asks = fresh.length && artByTitle() ? '. ' + t('cg.artAsk') : '';
  if (list.length === 1) toast(t(fresh.length ? 'cg.added' : 'cg.exists', { title: list[0].title }) + asks);
  else if (list.length) toast(t('cg.addedMany', { n: fresh.length }) + asks);
}

async function afterAdd(list) {
  say(list);
  const first = list.find((r) => !r.existing);
  if (first) await findArt(first.id);
}

/** A shortcut with arguments: show exactly what it will run before it is added (the arguments are invisible in Explorer). */
function confirmCommand(pv) {
  return new Promise((resolve) => {
    let done = false;
    const end = (v) => { if (!done) { done = true; resolve(v); } };
    openMenu(null, [{ label: t('ask.cancel'), run: () => end(false) }, { label: t('cg.confirmAdd'), run: () => end(true) }],
      { byItself: true, full: true, title: t('cg.confirmAsk', { title: pv.title, cmd: pv.target + ' ' + pv.args }), onclose: () => setTimeout(() => end(false), 0) });
  });
}

/** "Добавить игру…": the Windows file picker, then the same path as a drop. */
export async function addGameFlow() {
  let path;
  try { path = await api.pickGameFile(t('cg.pickTitle'), t('cg.pickFilter')); } catch (e) { console.error(e); toast(t('cg.fail')); return; }
  if (!path) return;
  try {
    const pv = await api.previewCustomGame(path);
    if (pv.args && pv.args.trim() && !(await confirmCommand(pv))) return;
    await afterAdd([await api.addCustomGame(path)]);
  }
  catch (e) { console.error(e); toast(t('cg.fail') + ': ' + t('cg.err.' + reason(e))); }
}

const reason = (e) => { const s = String(e); return /not found/.test(s) ? 'missing' : /game link|Internet shortcut|pick an/.test(s) ? 'kind' : /shortcut/.test(s) ? 'lnk' : 'other'; };

export function mountCustomDrop() {
  onCustomDrop((r) => {
    if (state.overlay === 'wizard') return;
    for (const pv of r.confirm || []) confirmCommand(pv).then((ok) => ok && api.addCustomGame(pv.path).then((x) => afterAdd([x])).catch((e) => { console.error(e); toast(t('cg.fail')); }));
    if (r.added.length) afterAdd(r.added);
    else if (r.rejected) toast(t('cg.dropRejected'));
  }).catch(() => {});
}

export async function changeGameFile(id, path) {
  try { await api.updateCustomGame(id, null, path); toast(t('cg.saved')); } catch (e) { console.error(e); toast(t('cg.fail') + ': ' + t('cg.err.' + reason(e))); }
}
export async function removeGame(id) {
  const g = gameById(id);
  try { await api.removeCustomGame(id); if (g) toast(t('cg.removed', { title: g.title })); return true; }
  catch (e) { console.error(e); toast(String(e).includes('running') ? t('cg.running') : t('cg.fail')); return false; }
}
