// Collections of the library as the user meets them: opening one, and smart ones (saved filters): save, rename, change, delete.
import { api } from './ipc.js';
import { state, set, NO_FILTER, persistView, smartById, smartGames, smartRowGames, collectionGames, registerHomeRows } from './state.js';
import { t, numbered } from './i18n.js';
import { askText } from './parts/ask.js';
import { toast } from './parts/toast.js';
import { openSub } from './parts/menu.js';
import { splitRules, rulesOf } from './rules.js';
import { rulesText, editRules, currentRules } from './libfilter.js';
import { loadHours, loadGoodFor } from './libdata.js';

// each may be a row on Home (off until switched on in "Arrange Home")
registerHomeRows(() => state.smart.map((s) => ({ id: 'smart:' + s.id, label: s.name, games: () => smartRowGames(s.id),
  get hint() { const n = smartRowGames(s.id).length; return t('set.h.smart') + '  ·  ' + (n ? numbered('u.game', n) : t('set.h.empty')); } })));

/** Show one collection in the library: every other filter goes, the tab becomes the widest one. */
export function openCollection(filter) {
  const all = state.games.some((g) => !g.installed);
  set({ segment: all ? 'all' : 'installed', launcher: null, libFilter: { ...NO_FILTER(), ...filter }, libFocusId: null, screen: 'library' });
  persistView();
}

const failed = (e) => { console.error(e); const s = String(e); toast(t(/name taken/.test(s) ? 'sc.taken' : /too many/.test(s) ? 'sc.tooMany' : /newer version/.test(s) ? 'sc.newer' : 'toast.collFail')); };

/** Ask for a name and save `rules` (default: what narrows the library now) as a smart collection, then show it. */
export async function saveSmart(rules = currentRules()) {
  if (!Object.keys(rules).length) { toast(t('sc.nothing')); return; }
  const name = await askText({ title: t('coll.newTitle'), hint: rulesText(rules), placeholder: t('coll.placeholder'), okLabel: t('lo.save'), maxLength: 40 });
  if (!name) return;
  try {
    const s = await api.saveSmartCollection(null, name, rules);
    // the event with the new list may come after the answer
    if (!smartById(s.id)) set({ smart: [...state.smart, s] });
    openCollection({ smart: s.id });
    toast(t('sc.saved', { c: s.name }));
    if (rules.timeToBeat) loadHours(true);
    if (rules.goodFor) loadGoodFor();
  } catch (e) { failed(e); }
}

async function rename(s) {
  const name = await askText({ title: t('sc.rename'), placeholder: s.name, value: s.name, okLabel: t('lo.save'), maxLength: 40 });
  if (!name || name === s.name) return;
  try { await api.saveSmartCollection(s.id, name, s.rules); } catch (e) { failed(e); }
}

function change(s) {
  const { known, unknown } = splitRules(s.rules);
  editRules(s.name, known, Object.keys(unknown).length > 0, async (draft) => {
    const rules = { ...unknown, ...rulesOf(draft) };
    try { await api.saveSmartCollection(s.id, s.name, rules); toast(t('sc.changed', { c: s.name })); if (rules.timeToBeat) loadHours(true); } catch (e) { failed(e); }
  });
}

function confirmDelete(s) {
  openSub([{ label: t('ask.cancel'), run: () => {} }, { label: t('coll.deleteDo'), run: async () => {
    try { await api.deleteSmartCollection(s.id); toast(t('toast.collRemoved', { c: s.name })); } catch (e) { failed(e); }
  } }], t('coll.deleteAsk', { c: s.name }));
}

export const smartMenu = (s) => openSub([{ label: t('sc.change'), run: () => change(s) }, { label: t('sc.rename') + '…', run: () => rename(s) }, { label: t('sc.delete'), run: () => confirmDelete(s) }], s.name);

/** Every collection with its size: ordinary ones first, then the smart ones. */
export function collectionsMenu() {
  const f = state.libFilter, row = (name, n, on, run) => ({ label: `${name}  ·  ${n}`, check: on, run });
  const smart = state.smart.map((s) => row(s.name, smartGames(s.id).length, f.smart === s.id, () => openCollection({ smart: s.id })));
  if (smart.length && state.collections.length) smart[0].sep = true;
  openSub([...state.collections.map((c) => row(c, collectionGames(c).length, f.collection === c, () => openCollection({ collection: c }))), ...smart], t('menu.collections'));
}
