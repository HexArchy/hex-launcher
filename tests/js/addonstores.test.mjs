// An action started while the last poll of a store is still on its way: its download is followed. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';

// the module's neighbours need a browser: each becomes a few functions of ours
const x = (globalThis.hexStub = { games: new Map(), state: { addonDownloads: [] } });
const STUBS = {
  './ipc.js': 'export const api = { addonsStoreAnswer: async (a, s, what, raw) => raw };',
  './state.js': 'const x = globalThis.hexStub; export const state = x.state; export const set = (p) => Object.assign(x.state, p); export const gameById = (id) => x.games.get(id);',
  './i18n.js': 'export const lang = () => "en"; export const t = (k) => k;',
  './util.js': 'export const fmtSize = String, percent = (n) => n + "%";',
  './parts/toast.js': 'export const toast = () => {};',
  './parts/menu.js': 'export const openMenu = () => {}; export const setStoreMenu = () => {};',
  './addons.js': 'const x = globalThis.hexStub; export const invoke = (...a) => x.invoke(...a); export const loc = (s) => s; export const addonById = () => x.addon; export const hasPerm = () => true; export const assetUrl = () => ""; export const follow = () => {}; export const speaker = (s) => s; export const whyNot = () => ""; export const refreshContent = () => {}; export const note = () => {};',
  './addonevents.js': 'export const emitAddonEvent = () => {};',
};
registerHooks({
  resolve: (s, ctx, next) => (STUBS[s] && ctx.parentURL.endsWith('/addonstores.js') ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[s]), shortCircuit: true } : next(s, ctx)),
});

const until = async (what) => { for (let i = 0; i < 400 && !what(); i++) await new Promise((r) => setTimeout(r, 10)); };

test('an action during the last poll keeps its store watched', async () => {
  x.addon = { id: 'a', name: 'A', enabled: true, hasEntry: true, contributes: { stores: [{ id: 's', name: 'S', capabilities: ['install', 'progress'] }] } };
  x.games.set('addon:a:store:s:1', { id: 'addon:a:store:s:1', title: 'One', addon: { id: 'a', kind: 'store', store: 's', itemId: '1' } });
  let polls = 0, answerFirst;
  x.invoke = (id, what) => {
    if (what === 'store.library') return Promise.resolve([]);
    if (what === 'store.install') return Promise.resolve({});
    polls++;
    if (polls === 1) return new Promise((r) => { answerFirst = () => r([]); });
    return Promise.resolve([{ game: '1', kind: 'install', state: 'done' }]);
  };
  const { storeGames, storeAction } = await import('../../crates/hex-app/ui/js/addonstores.js');
  await storeGames(x.addon);
  await until(() => polls === 1);
  await storeAction('addon:a:store:s:1', 'install');
  answerFirst();   // "nothing under way", asked before the install
  await until(() => x.state.addonDownloads.length);
  assert.equal(polls, 2);
  assert.equal(x.state.addonDownloads[0].state, 'done');
  await new Promise((r) => setTimeout(r, 1200));
  assert.equal(polls, 2, 'nothing under way: no more questions');
});
