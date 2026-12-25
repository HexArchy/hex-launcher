// The library's sheet: the order is in it but is no filter, and an opened collection is the title and no filter either. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import './helpers/dom.mjs';

const x = (globalThis.hexLib = { sheet: null });
const STUBS = {
  './ipc.js': 'const no = async () => ({}); export const onBackendEvent = () => {}; export const imgUrl = () => null; export const api = new Proxy({}, { get: () => no });',
  './parts/filtersheet.js': 'const x = globalThis.hexLib; export const openFilters = (query, meta, apply, spec) => { x.sheet = { query, apply, spec }; }; export const updateFiltersMeta = () => {}; export const refreshSheet = () => {};',
};
registerHooks({ resolve: (s, ctx, next) => (STUBS[s] && /\/js\/(libfilter|libdata|state)\.js$/.test(ctx.parentURL) ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)) });
const { state, set, NO_FILTER, libraryGames } = await import('../../crates/hex-app/ui/js/state.js');
const { openLibraryFilters, filterCount, filterSummary, openedCollection, currentRules, resetLibraryFilters } = await import('../../crates/hex-app/ui/js/libfilter.js');

const choice = (id, label, list, get, put, text) => ({ id, label, options: list, set: put, value: () => text(get()) });
const filter = (f) => set({ libFilter: { ...NO_FILTER(), ...f }, launcher: null });

test('the order is the first row, and choosing it starts at the top of the list', () => {
  set({ sort: 'recent', libFocusId: 'x' });
  openLibraryFilters();
  const { query, spec, apply } = x.sheet, draft = { ...query };
  const row = spec.rows(draft, { choice })[0];
  assert.deepEqual([row.id, ...row.options], ['sort', 'recent', 'added', 'name', 'time', 'size']);
  row.set('name');
  apply(draft);
  assert.deepEqual([state.sort, state.libFocusId, filterCount(), 'sort' in state.libFilter, 'sort' in currentRules()], ['name', null, 0, false, false]);
});

test('"Reset" leaves the order alone', () => {
  assert.ok(!('sort' in x.sheet.spec.defaults()));
  set({ sort: 'size' });
  resetLibraryFilters();
  assert.equal(state.sort, 'size');
});

test('an opened collection is not counted and not named among the filters', () => {
  set({ collections: ['Evening'], smart: [{ id: 's1', name: 'Short ones', rules: {} }] });
  for (const [f, name] of [[{ collection: 'Evening' }, 'Evening'], [{ smart: 's1' }, 'Short ones']]) {
    filter(f);
    assert.deepEqual([openedCollection(), filterCount(), filterSummary()], [name, 0, '']);
    filter({ ...f, text: 'dark' });
    assert.equal(filterCount(), 1);
    assert.ok(filterSummary().includes('dark') && !filterSummary().includes(name));
  }
  filter({ collection: 'Evening' });
  assert.equal(currentRules().collection, 'Evening', 'saving keeps the collection as a condition');
});

test('a line about Steam data only with a genre', () => {
  const { spec, query } = x.sheet;
  assert.equal(spec.hintText({ ...query, genre: null }), '');
  assert.notEqual(spec.hintText({ ...query, genre: 3 }), '');
});

test('one store: also the games whose other copy starts, and among the installed ones only what that store has installed', () => {
  const { games, segment } = state;
  state.games = [{ id: 'a', title: 'A', source: 'steam', installed: true, collections: [], copies: [{ id: 'a', source: 'steam', installed: true }, { id: 'a2', source: 'gog', installed: false }] }, { id: 'b', title: 'B', source: 'gog', installed: true, collections: [] }];
  const ids = (seg, launcher) => { state.segment = seg; return libraryGames(NO_FILTER(), launcher).map((g) => g.id).sort().join(''); };
  assert.deepEqual([ids('all', null), ids('all', 'gog'), ids('all', 'steam'), ids('all', 'epic'), ids('installed', 'gog')], ['ab', 'ab', 'a', '', 'b']);
  Object.assign(state, { games, segment });
});
