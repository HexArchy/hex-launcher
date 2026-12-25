// "Add a game": the message says that it was added also when no picture is found, and the library shows the new game. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const line = document.createElement('div');
line.attrs.id = 'toast';
app.append(line);

const game = (id, more) => ({ id, source: 'custom', title: id, installed: true, playtimeSecs: 0, lastPlayed: null, hidden: false, collections: [], copies: [], ...more });
const back = { games: [game('steam:1', { source: 'steam' }), game('steam:2', { source: 'steam', installed: false })], art: { linked: null, offline: false, candidates: [] } };
globalThis.__TAURI__ = {
  core: { invoke: async (cmd) => {
    if (cmd === 'pick_game_file') return 'D:\\a.exe';
    if (cmd === 'preview_custom_game') return { path: 'D:\\a.exe', title: 'New one', target: 'D:\\a.exe', args: '' };
    if (cmd === 'art_candidates') return back.art;
    if (cmd !== 'add_custom_game') return null;
    back.games = [...back.games, game('custom:1', { title: 'New one' })];
    fill();
    return { id: 'custom:1', title: 'New one', existing: false };
  } },
  event: { listen: async () => () => {} },
};
const ui = '../../crates/hex-app/ui/js/';
const { state, set, setLibrary, NO_FILTER } = await import(ui + 'state.js');
const { addGameFlow } = await import(ui + 'custom.js');
const { t } = await import(ui + 'i18n.js');
const fill = () => setLibrary({ games: back.games, launchers: [], collections: [], smart: [] });
async function add(patch) {
  back.games = back.games.slice(0, 2); fill();
  set({ screen: 'library', overlay: null, sel: null, segment: 'installed', launcher: null, libFilter: NO_FILTER(), libFocusId: 'steam:1', ...patch });
  await addGameFlow();
}

test('no picture found or no network: the message still names the game that was added', async () => {
  await add();
  assert.ok(line.textContent.includes(t('cg.added', { title: 'New one' })) && line.textContent.includes(t('cg.artNone')), line.textContent);
  back.art = { ...back.art, offline: true };
  await add();
  assert.ok(line.textContent.includes(t('cg.added', { title: 'New one' })) && line.textContent.includes(t('cg.artOffline')), line.textContent);
});

test('the library goes to the new game: in the same tab when it is there, else what hides it gives way', async () => {
  await add({ segment: 'all' });
  assert.deepEqual([state.libFocusId, state.segment], ['custom:1', 'all']);
  await add({ segment: 'favorites', launcher: 'steam' });
  assert.deepEqual([state.libFocusId, state.segment, state.launcher], ['custom:1', 'installed', null]);
  await add({ screen: 'home' });
  assert.equal(state.libFocusId, 'steam:1');
});
