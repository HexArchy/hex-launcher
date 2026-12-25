// "Read the screen aloud" without a voice for the language: the row says why it is silent, for as long as that is true. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const s = await settings('#settings');
const { t } = await import('../../crates/hex-app/ui/js/i18n.js');

test('the switch that reads aloud says that there is no voice, and only while it is on', async () => {
  await s.open('screen');
  const note = () => s.rows().find((r) => r.dataset.key === 'read').querySelector('.st-d').textContent;
  assert.equal(note(), t('set.w.readHint'));
  s.set({ settings: { ...s.state.settings, readAloud: true } }); await s.wait(20);
  assert.equal(note(), t('set.w.readHint'));
  s.set({ noVoice: true }); await s.wait(20);
  assert.equal(note(), t('set.w.readNone'));
  s.set({ settings: { ...s.state.settings, readAloud: false } }); await s.wait(20);
  assert.equal(note(), t('set.w.readHint'));
});
