// What the filters know about the games besides the library itself: genres, systems, hours, what a game is good for. Read at the start (Home may need
// it); the filters and their sheet (libfilter.js) come with the Library.
import { api } from './ipc.js';
import { state, set, filterNeedsData, onMac, isChild } from './state.js';
import { steamLang as storeLang } from './i18n.js';
import { needsData } from './rules.js';

/** Same games with the same genre ids (cheap: no serialising of the whole map). */
const sameGenres = (a, b) => {
  const ka = Object.keys(a || {}), kb = Object.keys(b || {});
  return ka.length === kb.length && ka.every((k) => b[k] && b[k].length === a[k].length && b[k].every((x, i) => x.id === a[k][i].id && x.name === a[k][i].name));
};

/** Read the genres that are on disk (cheap, no network; what runs where only on macOS, nobody else asks) and ask the backend to fetch the missing ones slowly in the background. */
const samePlatforms = (a, b) => {
  const ka = Object.keys(a || {}), kb = Object.keys(b || {});
  return ka.length === kb.length && ka.every((k) => b[k] && b[k].mac === a[k].mac && b[k].windows === a[k].windows && b[k].linux === a[k].linux && b[k].wine === a[k].wine);
};

export async function loadGenres({ warm = false } = {}) {
  try {
    const [g, p] = await Promise.all([api.libraryGenres(storeLang()), onMac() ? api.libraryPlatforms(storeLang()).catch(() => ({})) : state.platforms]);
    const patch = {};
    if (!sameGenres(g, state.genres)) { patch.genres = g; if (homeNeedsData()) patch.libVer = state.libVer + 1; }
    // Home on macOS is built from the platforms: a change re-lists it (libVer)
    if (!samePlatforms(p, state.platforms)) {
      // what can run here: native, or a Windows build that runs well under Wine (shown once CrossOver is installed)
      const macIds = (m) => Object.keys(m || {}).filter((k) => m[k].mac || m[k].wine === 'platinum' || m[k].wine === 'gold').sort().join('|');
      if (macIds(p) !== macIds(state.platforms)) patch.libVer = state.libVer + 1;   // only a change of what runs here re-lists Home
      patch.platforms = p;
    }
    if (Object.keys(patch).length) set(patch);
  } catch (e) { console.error(e); }
  loadGoodFor();
  if (warm) api.warmGenres(storeLang()).catch(() => {});
  loadHours(warm && (filterNeedsData() || homeNeedsData()));
}

/** A smart collection on Home depends on genres or hours, so Home is listed again when they arrive. */
export const homeNeedsData = () => state.smart.some((x) => needsData(x.rules));

/** Hours to beat that are on disk; `warm` also looks a few missing ones up in the background (only with the switch on). */
export async function loadHours(warm = false) {
  if (isChild()) return;
  try {
    const r = await api.libraryHltb(warm);
    const same = JSON.stringify(r.hours) === JSON.stringify(state.hours);
    set({ hltbOn: r.enabled, ...(same ? {} : { hours: r.hours, ...(homeNeedsData() ? { libVer: state.libVer + 1 } : {}) }) });
  } catch (e) { console.error(e); }
}

let goodAsked = false;   // the sheet was opened: its count needs them
const goodWanted = () => goodAsked || state.offline || state.libFilter.goodFor != null || state.smart.some((x) => x.rules.goodFor != null);
/** What the games are good for, from the same data on disk as the genres. Read only once something needs it. */
export async function loadGoodFor(ask = false) {
  goodAsked ||= ask;
  if (!goodWanted()) return;
  try {
    const r = await api.libraryGoodFor(storeLang());
    if (JSON.stringify(r) === JSON.stringify(state.goodFor)) return;
    set({ goodFor: r, ...(state.smart.some((x) => x.rules.goodFor != null) ? { libVer: state.libVer + 1 } : {}) });
  } catch (e) { console.error(e); }
}
