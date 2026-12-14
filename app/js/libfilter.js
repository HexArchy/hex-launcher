// Library filters: genre (from Steam appdetails that are already cached), play status, collection, title text.
// One sheet (parts/filtersheet.js with a custom spec), one short summary on the screen, one reset. No DOM here except the sheet spec.
import { api } from './ipc.js';
import { state, set, NO_FILTER, filtersActive, knownGenres, STATUSES, tabLaunchers, persistView, onMac } from './state.js';
import { sourceShort } from './util.js';
import { lang, t } from './i18n.js';
import { openFilters } from './parts/filtersheet.js';
import { askText } from './parts/ask.js';

const storeLang = () => (lang() === 'ru' ? 'russian' : 'english');

/** Same games with the same genre ids (cheap: no serialising of the whole map). */
const sameGenres = (a, b) => {
  const ka = Object.keys(a || {}), kb = Object.keys(b || {});
  return ka.length === kb.length && ka.every((k) => b[k] && b[k].length === a[k].length && b[k].every((x, i) => x.id === a[k][i].id && x.name === a[k][i].name));
};

/** Read the genres that are on disk (cheap, no network) and ask the backend to fetch the missing ones slowly in the background. */
const samePlatforms = (a, b) => {
  const ka = Object.keys(a || {}), kb = Object.keys(b || {});
  return ka.length === kb.length && ka.every((k) => b[k] && b[k].mac === a[k].mac && b[k].windows === a[k].windows && b[k].linux === a[k].linux && b[k].wine === a[k].wine);
};

export async function loadGenres({ warm = false } = {}) {
  try {
    const [g, p] = await Promise.all([api.libraryGenres(storeLang()), api.libraryPlatforms(storeLang()).catch(() => ({}))]);
    const patch = {};
    if (!sameGenres(g, state.genres)) patch.genres = g;
    // Home on macOS is built from the platforms: a change re-lists it (libVer)
    if (!samePlatforms(p, state.platforms)) {
      // what can run here: native, or a Windows build that runs well under Wine (shown once CrossOver is installed)
      const macIds = (m) => Object.keys(m || {}).filter((k) => m[k].mac || m[k].wine === 'platinum' || m[k].wine === 'gold').sort().join('|');
      if (onMac() && macIds(p) !== macIds(state.platforms)) patch.libVer = state.libVer + 1;   // only a change of what runs here re-lists Home
      patch.platforms = p;
    }
    if (Object.keys(patch).length) set(patch);
  } catch (e) { console.error(e); }
  if (warm) api.warmGenres(storeLang()).catch(() => {});
}

export function setFilter(patch) { set({ libFilter: { ...state.libFilter, ...patch }, libFocusId: null }); }
/** Something narrows the library besides the tab: a filter or a launcher. */
export const libraryFiltersActive = () => filtersActive() || !!state.launcher;
export function resetLibraryFilters() { set({ libFilter: NO_FILTER(), launcher: null, libFocusId: null }); }

export const statusLabel = (s) => t('st.' + s);

/** How many filters narrow the library right now (the badge on the Фильтры button). */
export const filterCount = (f = state.libFilter) => (state.launcher ? 1 : 0) + (f.genre != null ? 1 : 0) + (f.status ? 1 : 0) + (f.collection ? 1 : 0) + (f.text.trim() ? 1 : 0);

/** "«dark» · Экшены · Играю" (at most three parts, then "+N"). */
export function filterSummary(f = state.libFilter) {
  const parts = [];
  if (f.text.trim()) parts.push('«' + f.text.trim() + '»');   // the query first: it is what gets cut last
  if (state.launcher) parts.push(sourceShort(state.launcher));
  if (f.genre != null) { const g = knownGenres().find((x) => x.id === f.genre); parts.push(g ? g.name : '#' + f.genre); }
  if (f.status) parts.push(statusLabel(f.status));
  if (f.collection) parts.push(f.collection);
  return parts.length > 3 ? [...parts.slice(0, 3), '+' + (parts.length - 3)].join(' · ') : parts.join(' · ');
}

const spec = {
  get title() { return t('lf.title'); },
  get hint() { return t('lf.hint'); },
  defaults: () => ({ ...NO_FILTER(), launcher: null }),
  rows(draft, { choice }) {
    const genres = knownGenres();
    return [
      choice('launcher', t('lib.source'), [null, ...tabLaunchers().map((l) => l.source)], () => draft.launcher, (v) => { draft.launcher = v; }, (v) => (v ? sourceShort(v) : t('lib.allLaunchers'))),
      choice('genre', t('lf.genre'), [null, ...genres.map((g) => g.id)], () => draft.genre, (v) => { draft.genre = v; },
        (v) => (v == null ? t('lf.any') : (genres.find((g) => g.id === v) || { name: '#' + v }).name)),
      choice('status', t('lf.status'), [null, ...STATUSES], () => draft.status, (v) => { draft.status = v; }, (v) => (v ? statusLabel(v) : t('lf.any'))),
      choice('collection', t('lf.collection'), [null, ...state.collections], () => draft.collection, (v) => { draft.collection = v; }, (v) => v || t('lf.anyF')),
      { id: 'text', label: t('lf.text'), kind: 'text', value: () => (draft.text.trim() ? '«' + draft.text.trim() + '»' : t('lf.unset')),
        edit: async (refresh) => { const v = await askText({ title: t('lf.textAsk'), placeholder: draft.text, okLabel: t('ask.ok'), maxLength: 60 }); if (v != null) { draft.text = v; refresh(); } } },
    ];
  },
};

/** The one filters sheet of the library. Applies when it closes. */
export function openLibraryFilters() {
  loadGenres({ warm: true });
  openFilters({ ...state.libFilter, launcher: state.launcher }, null, (q) => {
    const { launcher, ...f } = q;
    set({ libFilter: { ...NO_FILTER(), ...f }, launcher: launcher || null, libFocusId: null });
    persistView();
  }, spec);
}
