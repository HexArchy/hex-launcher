// Custom ("сторонние") games: the "Добавить игру" flow (file picker -> add -> picture lookup -> pick screen when ambiguous),
// drag and drop of files onto the window, edit and remove. The backend does the work; this file is the calm user side of it.
import { api, onCustomDrop } from './ipc.js';
import { state, set, gameById } from './state.js';
import { t } from './i18n.js';
import { toast } from './parts/toast.js';
import { openArtPick } from './views/artpick.js';
import { openMenu } from './parts/menu.js';

/** Picture lookup for a game that was just added: an exact title match is linked silently; otherwise the pick screen opens. */
async function findArt(id) {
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
  if (list.length === 1) toast(t(fresh.length ? 'cg.added' : 'cg.exists', { title: list[0].title }));
  else if (list.length) toast(t('cg.addedMany', { n: fresh.length }));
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
      { title: t('cg.confirmAsk', { title: pv.title, cmd: pv.target + ' ' + pv.args }), onclose: () => setTimeout(() => end(false), 0) });
  });
}

/** "Добавить игру…": the Windows file picker, then the same path as a drop. */
export async function addGameFlow() {
  let path = null;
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

export async function renameGame(id, title) {
  try { await api.updateCustomGame(id, title, null); toast(t('cg.saved')); } catch (e) { console.error(e); toast(t('cg.fail')); }
}
export async function changeGameFile(id, path) {
  try { await api.updateCustomGame(id, null, path); toast(t('cg.saved')); } catch (e) { console.error(e); toast(t('cg.fail') + ': ' + t('cg.err.' + reason(e))); }
}
export async function removeGame(id) {
  const g = gameById(id);
  try { await api.removeCustomGame(id); if (g) toast(t('cg.removed', { title: g.title })); return true; }
  catch (e) { console.error(e); toast(String(e).includes('running') ? t('cg.running') : t('cg.fail')); return false; }
}
