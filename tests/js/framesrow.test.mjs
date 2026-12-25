// The switch "How games run" and the permission of Windows behind it: nothing happens without a yes, and the same row undoes it.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { api, state, open, rows, keys, wait } = await settings('#settings&framesask');
const { t, setLang } = await import('../../crates/hex-app/ui/js/i18n.js');
setLang('ru');
const layer = Object.assign(document.createElement('div'), { after() {} }), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : byId(id));
const asked = [];
for (const k of ['framesSet', 'framesAllow']) { const real = api[k]; api[k] = (on) => { asked.push([k, on]); return real(on); }; }

const press = async () => { rows().find((r) => r.dataset.key === 'frames').click(); await wait(20); };
const items = () => layer.querySelectorAll('.menu-item');
const choose = async (label) => { items().find((x) => x.textContent.includes(label)).click(); await wait(50); };

test('without the permission a menu asks first, names both facts, and Cancel changes nothing', async () => {
  await open('screen');
  await press();
  assert.equal(items()[0].textContent, t('ask.cancel'));
  const note = layer.querySelector('.menu-note').textContent;
  assert.match(note, /любая программа/); assert.match(note, /после следующего входа/);
  await choose(t('ask.cancel'));
  assert.deepEqual(asked, []);
});

test('a yes switches it on, and the same row takes the permission back', async () => {
  await press(); await choose(t('ran.allow'));
  assert.deepEqual(asked.splice(0), [['framesAllow', true]]);
  assert.match(rows().find((r) => r.dataset.key === 'frames').textContent, new RegExp(t('ran.rowSoon')));
  await press(); await choose(t('ran.takeBack'));
  assert.deepEqual(asked.splice(0), [['framesAllow', false]]);
});

test('a system that cannot tell has no such row', async () => {
  const { platform } = state;
  state.platform = { ...platform, features: { ...platform.features, frames: false } };
  await open('screen');
  assert.ok(!keys().includes('frames'));
  state.platform = platform;
});
