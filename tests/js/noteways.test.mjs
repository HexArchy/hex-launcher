// Where a message leads: an installed game to its page (F2 or the button), a note to what it is about. Run: npm test (node only, no browser).
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { setInterval: every, setTimeout: once } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
globalThis.setTimeout = (...a) => { const x = once(...a); x.unref?.(); return x; };
const ui = '../../crates/hex-app/ui/js/';
const { api } = await import(ui + 'ipc.js');
const { state, set } = await import(ui + 'state.js');
const { tellDone, tellDamaged, dataText, noteText, openNote, openTold } = await import(ui + 'system.js');
const { offerUndo, canGoNext, goToNext } = await import(ui + 'undo.js');
const { currentHints } = await import(ui + 'parts/hints.js');
const { t } = await import(ui + 'i18n.js');

const bar = document.createElement('div');
document.getElementById = (id) => (id === 'toast' ? bar : null);
document.querySelector = () => null;
const game = (n) => ({ id: 'steam:' + n, source: 'steam', title: 'Game ' + n, installed: true });
const done = (more) => ({ id: 'steam:1', title: 'Game 1', kind: 'install', more: 0, ...more });

beforeEach(() => Object.assign(state, { games: [game(1), game(2)], screen: 'library', overlay: null, pageId: null, pageOver: null, undo: null, goNext: null, goNextHint: null, sel: null, homeMove: null, running: {} }));

test('an installed game: F2 opens its page while the message stands there', () => {
  tellDone(done());
  assert.ok(bar.textContent.includes('Game 1'));
  assert.ok(canGoNext());
  assert.equal(Object.fromEntries(currentHints()).filters, 'nx.openHint');
  assert.ok(goToNext());
  assert.deepEqual([state.screen, state.pageId, state.pageFrom, state.goNext], ['page', 'steam:1', 'library', null]);
});

test('its button is not called like the one to the next game', () => {
  offerUndo('x', null, 'steam:2');
  assert.equal(Object.fromEntries(currentHints()).filters, 'nx.goHint');
  assert.notEqual(t('nx.openHint'), t('nx.goHint'));
});

test('every other message only tells', () => {
  const says = (m, patch = {}) => { set({ goNext: null, screen: 'library', pageId: null, overlay: null, undo: null, ...patch }); bar.textContent = ''; tellDone(m); assert.ok(bar.textContent.length > 5); return state.goNext; };
  assert.equal(says(done({ kind: 'update' })), null);
  assert.equal(says(done({ kind: 'move' })), null);
  assert.equal(says(done({ more: 2 })), null, 'several games: no single page');
  assert.equal(says(done({ id: '', title: '' })), null, 'a hidden game has no name');
  assert.equal(says(done({ id: 'steam:9' })), null, 'not in the library');
  assert.equal(says(done(), { overlay: 'search' }), null);
  assert.equal(says(done(), { screen: 'page', pageId: 'steam:1' }), null, 'its page is open already');
  assert.equal(says(done(), { screen: 'page', pageId: 'steam:2' }), 'steam:1');
});

test('a change that can be taken back keeps its way', () => {
  const how = { token: 1 };
  offerUndo('changed', how);
  tellDone(done());
  assert.equal(state.undo, how);
  assert.equal(state.goNext, null);
});

const signin = { id: 6, kind: 'signin', key: 'epic', title: 'Epic', body: '', at: 1, read: true };

test('a store that wants a new sign-in: its row among the accounts, and Back to where the note was', async () => {
  assert.match(noteText(signin), /^Epic: \S/);
  const jumps = [];
  set({ overlay: 'settings' });
  await openNote(signin, (...a) => jumps.push(a));
  assert.deepEqual(jumps, [['stores', 'nav-store-epic']], 'from the list of notes: a page further in the same settings');
  set({ overlay: null });
  await openNote(signin);
  assert.equal(state.overlay, 'settings');
  assert.deepEqual(state.overlayAt, { page: 'stores', key: 'nav-store-epic', out: { overlay: null, at: null } });
});

test('damaged data: one message about the worst of it, a note for each in plain words, and the note leads to the backups', async () => {
  const was = api.getDataNotices;
  api.getDataNotices = async () => [{ kind: 'restored', file: 'library.json' }, { kind: 'reset', file: 'settings.json' }];
  bar.textContent = '';
  await tellDamaged(); await new Promise((r) => { once(r, 700); });
  api.getDataNotices = was;
  assert.equal(bar.textContent, t('notice.settings.reset'));
  for (const [kind, file] of [['reset', 'settings.json'], ['restored', 'settings.json'], ['reset', 'library.json'], ['restored', 'library.json'], ['mended', 'library.json'], ['undone', 'restore-replaced/1'], ['undoLost', 'restore-undo/1']]) {
    const s = dataText(kind, file);
    assert.ok(!/notice\.|\.json|corrupt|restore-|\{/.test(s), s);
  }
  const jumps = [], note = { id: 9, kind: 'data', key: 'settings.json', title: 'reset', body: '', at: 1, read: true };
  assert.equal(noteText(note), t('notice.settings.reset'));
  set({ overlay: 'settings' });
  await openNote(note, (...a) => jumps.push(a));
  assert.deepEqual(jumps, [['backups']]);
  set({ overlay: null });
});

test('a click on a system notification opens its note, one that is gone only brings Hex forward', async () => {
  const [note] = (await api.notesList()).items.filter((n) => n.kind === 'free');
  await openTold(note.id);
  assert.deepEqual([state.screen, state.storeTab], ['store', 'free']);
  set({ screen: 'library' });
  await openTold(987654);
  assert.deepEqual([state.screen, state.overlay], ['library', null]);
  set({ overlay: 'wizard' });
  await openTold(note.id);
  assert.deepEqual([state.screen, state.overlay], ['library', 'wizard'], 'the first start is left alone');
});
