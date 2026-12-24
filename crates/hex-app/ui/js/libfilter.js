// Library filters: genre (from Steam appdetails that are already cached), play status, collection, title text.
// One sheet (parts/filtersheet.js with a custom spec), one short summary on the screen, one reset. No DOM here except the sheet spec.
import { api } from './ipc.js';
import { state, set, NO_FILTER, SORTS, filtersActive, filterNeedsData, knownGenres, STATUSES, tabLaunchers, persistView, onMac, smartById, libraryGames, isChild, knownSystems, ruleCtx } from './state.js';
import { sourceShort } from './util.js';
import { steamLang as storeLang, t, numbered, quoted } from './i18n.js';
import { openFilters, updateFiltersMeta, refreshSheet } from './parts/filtersheet.js';
import { askText } from './parts/ask.js';
import { rulesOf, needsData, matcher, GOOD_FOR } from './rules.js';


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
    if (!sameGenres(g, state.genres)) { patch.genres = g; if (homeNeedsData()) patch.libVer = state.libVer + 1; }
    // Home on macOS is built from the platforms: a change re-lists it (libVer)
    if (!samePlatforms(p, state.platforms)) {
      // what can run here: native, or a Windows build that runs well under Wine (shown once CrossOver is installed)
      const macIds = (m) => Object.keys(m || {}).filter((k) => m[k].mac || m[k].wine === 'platinum' || m[k].wine === 'gold').sort().join('|');
      if (onMac() && macIds(p) !== macIds(state.platforms)) patch.libVer = state.libVer + 1;   // only a change of what runs here re-lists Home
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
    refreshSheet(sheet);
  } catch (e) { console.error(e); }
}
let sheet = null;   // the sheet of this file that was opened last
/** The line under the rows: how many of `list` could be meant as well, but nothing is known about them. */
function unknownText(list, key) {
  const n = key == null ? 0 : list.filter((g) => (state.goodFor[g.id] || {})[key] === undefined).length;
  return n ? t('lf.goodUnknown', { n }) : null;
}

export function setFilter(patch) { set({ libFilter: { ...state.libFilter, ...patch }, libFocusId: null }); }
/** Something narrows the library besides the tab: a filter or a launcher. */
export const libraryFiltersActive = () => filtersActive() || !!state.launcher;
export function resetLibraryFilters() { set({ libFilter: NO_FILTER(), launcher: null, libFocusId: null }); }

export const statusLabel = (s) => t('st.' + s);

/** The filter sheet's fields plus the launcher, as rules. */
const rules = (f = state.libFilter, launcher = state.launcher) => rulesOf({ ...f, source: launcher });

/** The name of the collection the library shows, or null. It is the title of the screen and not one of the filters. */
export const openedCollection = (f = state.libFilter) => (f.smart ? (smartById(f.smart) || {}).name : f.collection) || null;
/** The filters set on top of the tab and the opened collection. */
const ownRules = () => { const { collection, ...own } = rules(); return own; };   // eslint-disable-line no-unused-vars -- left out
export const filterCount = () => Object.keys(ownRules()).length;

/** Everything that narrows the library now, the tab included: what "save as a collection" saves. */
export function currentRules() {
  const s = smartById(state.libFilter.smart);
  return { ...(s ? s.rules : {}), ...rules(), ...(state.segment === 'installed' ? { installed: true } : state.segment === 'favorites' ? { favorite: true } : {}) };
}

const rangeText = (r, unit) => t(r.min == null ? 'r.to' : r.max == null ? 'r.from' : 'r.span', { a: r.min, b: r.max, n: r.min ?? r.max, u: t(unit) });
const playedText = (v) => (v.never ? t('lf.never') : v.withinDays ? (v.withinDays === 30 ? t('lf.month') : t('lf.within', { n: v.withinDays })) : v.notForDays === 180 ? t('lf.halfYear') : t('lf.notFor', { n: v.notForDays }));
const ratingText = (v) => (v.none ? t('my.none') : v.min === v.max || (v.min === 5 && v.max == null) ? t('lf.rateIs', { n: v.min }) : v.max == null ? t('lf.rateFrom', { n: v.min }) : v.min == null ? t('lf.rateTo', { n: v.max }) : t('lf.rateSpan', { a: v.min, b: v.max }));
const genreName = (id) => (knownGenres().find((x) => x.id === id) || { name: '#' + id }).name;

/** A rule set in words, one part per rule. */
function parts(r) {
  const out = [];
  if (r.text) out.push(quoted(r.text));   // the query first: it is what gets cut last
  if (r.source) out.push(sourceShort(r.source));
  if (r.system) out.push(r.system);
  if (r.genre != null) out.push(genreName(r.genre));
  if (r.goodFor) out.push(t('lf.good.' + r.goodFor));
  if (r.status) out.push(statusLabel(r.status));
  if (r.rating) out.push(ratingText(r.rating));
  if (r.collection) out.push(r.collection);
  if (r.timeToBeat) out.push(rangeText(r.timeToBeat, 'r.hours'));
  if (r.played) out.push(playedText(r.played));
  if (r.size) out.push(rangeText(r.size, 'size.gb'));
  if (r.installed != null) out.push(t(r.installed ? 'lf.instYes' : 'lf.instNo'));
  if (r.favorite) out.push(t('lib.favorites'));
  return out;
}
export const rulesText = (r) => parts(rulesOf(r)).join(' · ');

/** "«dark» · Экшены · Играю". At most `most` entries, whole ones; `+2` stands for the others. */
export function filterSummary(most = 3) {
  const p = parts(ownRules());
  return p.length > most ? [...p.slice(0, most), '+' + (p.length - most)].join(' · ') : p.join(' · ');
}

const HOURS = [{ max: 5 }, { max: 10 }, { min: 10, max: 30 }, { min: 30 }];
const RATED = [{ min: 5 }, { min: 4 }, { min: 3 }, { none: true }];
const PLAYED = [{ never: true }, { withinDays: 30 }, { notForDays: 180 }];
const SIZES = [{ max: 10 }, { min: 10, max: 50 }, { min: 50 }, { min: 100 }];
/** The choices of a row; a value saved by another build that is not among them is offered too. */
const options = (list, cur) => [null, ...list, ...(cur != null && !list.some((x) => JSON.stringify(x) === JSON.stringify(cur)) ? [cur] : [])];

let wide = false;   // the rare filters are shown

/** The rows of the library's sheet, the rare ones behind one row until they are asked for or in use; one in use shows alone. `edit`: the conditions of a smart collection instead of the library's own filter. */
function sheetRows(draft, choice, edit) {
  const systems = knownSystems();
  const row = (id, label, list, text, any = 'lf.any') => choice(id, t(label), options(list, draft[id]), () => draft[id], (v) => { draft[id] = v; }, (v) => (v == null ? t(any) : text(v)));
  // the collection row lists ordinary and smart ones together
  const coll = [null, ...state.collections.map((name) => ({ name })), ...(edit ? [] : state.smart.map((s) => ({ smart: s.id })))];
  const inUse = (k) => !!draft[k] && (k !== 'text' || !!draft.text.trim());
  const rare = [
    row('goodFor', 'lf.good', GOOD_FOR, (v) => t('lf.good.' + v)),
    row('rating', 'lf.rating', RATED, ratingText, 'lf.anyF'),
    ...(state.hltbOn || draft.timeToBeat || Object.keys(state.hours).length ? [row('timeToBeat', 'lf.ttb', HOURS, (v) => rangeText(v, 'r.hours'), 'lf.anyN')] : []),
    row('played', 'lf.played', PLAYED, playedText),
    row('size', 'lf.size', SIZES, (v) => rangeText(v, 'size.gb')),
    { id: 'text', label: t('lf.text'), kind: 'text', value: () => (draft.text.trim() ? quoted(draft.text.trim()) : t('lf.unset')),
      edit: async (refresh) => { const v = await askText({ title: t('lf.textAsk'), placeholder: draft.text, okLabel: t('ask.ok'), maxLength: 60 }); if (v != null) { draft.text = v; refresh(); } } },
  ];
  return [
    row('launcher', 'lib.source', tabLaunchers().map((l) => l.source), sourceShort, 'lib.allLaunchers'),
    ...(systems.length || draft.system ? [row('system', 'emu.system', systems, (v) => v, 'lf.anyF')] : []),
    ...(edit ? [row('installed', 'lf.installed', [true, false], (v) => t(v ? 'lf.instYes' : 'lf.instNo'), 'lf.anyI')] : []),
    row('genre', 'lf.genre', knownGenres().map((g) => g.id), genreName),
    row('status', 'lf.status', ['open', ...STATUSES], statusLabel),
    ...(coll.length < 2 && !draft.collection ? [] : [choice('collection', t('lf.collection'), coll, () => (draft.smart ? { smart: draft.smart } : draft.collection ? { name: draft.collection } : null),
      (v) => { draft.collection = (v && v.name) || null; draft.smart = (v && v.smart) || null; }, (v) => (!v ? t('lf.anyF') : v.name || (smartById(v.smart) || {}).name || ''))]),
    ...(edit ? [{ id: 'favorite', label: t('lf.favOnly'), kind: 'toggle', value: () => '', on: () => draft.favorite === true, flip: () => { draft.favorite = draft.favorite ? null : true; } }] : []),
    ...rare.filter((r) => wide || inUse(r.id)),
    ...(wide || rare.every((r) => inUse(r.id)) ? [] : [{ id: 'more', label: t('lf.more'), kind: 'text', value: () => '', edit: () => { wide = true; updateFiltersMeta(null); } }]),
  ];
}

const spec = {
  get title() { return t('lf.title'); },
  hint: '',
  // a line only where a filter can miss games: nothing is known about some of them
  hintText: ({ launcher, ...f }) => unknownText(f.goodFor ? libraryGames({ ...NO_FILTER(), ...f, goodFor: null }, launcher) : [], f.goodFor) || (f.genre != null ? t('lf.hint') : ''),
  // no order in it: "reset" keeps the order, which is no filter
  defaults: () => ({ ...NO_FILTER(), launcher: null }),
  showText: ({ launcher, ...f }) => { const n = libraryGames({ ...NO_FILTER(), ...f }, launcher).length; return n ? t('sheet.showN', { n: numbered('u.gameSee', n) }) : t('sheet.showNone'); },
  rows: (draft, { choice }) => [choice('sort', t('lf.sort'), Object.keys(SORTS), () => draft.sort, (v) => { draft.sort = v; }, (v) => t('sort.' + v)), ...sheetRows(draft, choice, false)],
};

function applyFilter(q) {
  const { launcher, sort, ...f } = q;
  set({ libFilter: { ...NO_FILTER(), ...f }, launcher: launcher || null, sort, libFocusId: null });   // no id: the new list starts at its top
  persistView();
  if (f.timeToBeat) loadHours(true);
  if (f.goodFor) loadGoodFor();
}

/** The one sheet of the library: the order, then the filters. Applies when it closes. */
export function openLibraryFilters() {
  wide = false;
  sheet = spec;
  loadGoodFor(true);
  loadGenres({ warm: true });
  openFilters({ ...state.libFilter, launcher: state.launcher, sort: state.sort }, null, applyFilter, spec);
}

/** The same sheet for the conditions of a smart collection. `done(draft)` runs when it closes with changes. */
export function editRules(name, known, partly, done) {
  wide = false;
  const { source, ...f } = known, none = () => ({ ...NO_FILTER(), launcher: null, installed: null, favorite: null });
  const hint = t(partly ? 'sc.partly' : 'sc.hint');
  const hintText = ({ launcher, ...q }) => (q.goodFor ? unknownText(state.games.filter((g) => !g.hidden).filter(matcher(rulesOf({ ...q, source: launcher, goodFor: null }), ruleCtx())), q.goodFor) : null) || hint;
  sheet = { title: name, hint, hintText, show: t('lo.save'), defaults: none, rows: (draft, { choice }) => sheetRows(draft, choice, true) };
  loadGoodFor(true);
  openFilters({ ...none(), ...f, launcher: source || null }, null, ({ launcher, ...q }) => done({ ...q, source: launcher }), sheet);
}
