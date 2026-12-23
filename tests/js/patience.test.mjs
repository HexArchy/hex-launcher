// Which commands get a time limit, and what happens when it runs out. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

const { limitOf, readNames, within } = await import('../../crates/hex-app/ui/js/patience.js');

test('only existing commands have a limit', () => {
  const src = fs.readFileSync(new URL('../../crates/hex-app/ui/api.js', import.meta.url), 'utf8');
  for (const n of readNames()) assert.ok(src.includes(`call('${n}'`), n);
});

test('nothing that changes something, or that a person answers, has a limit', () => {
  const acts = /^(set|install|remove|cancel|sign|sync|open|pick|add_|import|export|send|play|quit|clear|delete|create|join|separate|update|undo|save_|window|stage|refresh|start|haptic$)|_(set|pick|choose|create|restore|remove|install|request|switch|delete|cancel|answer|sign_in|import_\w+)$/;
  assert.deepEqual(readNames().filter((n) => acts.test(n) && !['play_history', 'sync_status', 'signin_share_status'].includes(n)), []);
  for (const n of ['install', 'play', 'sign_in', 'downloads_request', 'folder_pick', 'saves_restore', 'backup_restore', 'refresh', 'get_library', 'get_settings', 'steam_switch', 'saves_pick_folder', 'sync_now', 'sync_choose', 'sync_enable', 'signin_share_ask', 'signin_share_give', 'signin_share_folder']) assert.equal(limitOf(n), 0, n);
});

test('a silent command becomes a failure, an answer in time stays an answer', async () => {
  await assert.rejects(within(new Promise(() => {}), 5, 'x'), /no answer in time: x/);
  assert.equal(await within(Promise.resolve(1), 1000), 1);
  await assert.rejects(within(Promise.reject(new Error('own')), 1000), /own/);
});
