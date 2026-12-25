// The switch "How games run" and the permission of Windows behind it: nothing happens without a yes, a no changes nothing, and switching
// off offers to give the permission back.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { settings } from './helpers/settings.mjs';

const { api, state, open, rows, keys, wait } = await settings('#settings&framesask');
const { t, setLang } = await import('../../crates/hex-app/ui/js/i18n.js');
setLang('ru');
const layer = Object.assign(document.createElement('div'), { after() {} }), said = document.createElement('div'), byId = document.getElementById;
document.getElementById = (id) => (id === 'menu' ? layer : id === 'toast' ? said : byId(id));
const asked = [];
for (const k of ['framesSet', 'framesAllow']) { const real = api[k]; api[k] = (on) => { asked.push([k, on]); return real(on); }; }

const row = () => rows().find((r) => r.dataset.key === 'frames');
const isOn = async () => (await api.framesView()).on;
const press = async () => { row().click(); await wait(20); };
const items = () => layer.querySelectorAll('.menu-item');
const labels = () => items().map((x) => x.textContent);
const choose = async (label) => { items().find((x) => x.textContent === t(label)).click(); await wait(50); };

test('off from the start; without the permission one sentence comes first, and Cancel changes nothing', async () => {
  await open('screen');
  assert.equal(await isOn(), false);
  await press();
  assert.deepEqual(labels(), [t('ask.cancel'), t('ran.allow')]);
  const note = layer.querySelector('.menu-note').textContent;
  assert.match(note, /другие ваши программы/); assert.match(note, /выйти из Windows/);
  for (const lang of ['ru', 'en']) { setLang(lang); assert.equal(t('ran.allowNote').match(/\./g).length, 1, 'one sentence'); }
  setLang('ru');
  await choose('ask.cancel');
  assert.deepEqual(asked, []);
});

test('a no to Windows, or a PC that does not allow it, leaves the switch off and says so', async () => {
  const real = api.framesAllow;
  for (const [answer, says] of [['declined', 'ran.declined'], ['cannot', 'ran.cannot']]) {
    api.framesAllow = async () => { throw answer; };
    await press(); await choose('ran.allow');
    assert.equal(await isOn(), false);
    assert.match(t(says), /осталось как было/);
    assert.equal(said.textContent, t(says));
  }
  api.framesAllow = real;
});

test('a yes switches it on; switching off offers to give the permission back', async () => {
  await press(); await choose('ran.allow');
  assert.deepEqual(asked.splice(0), [['framesAllow', true]]);
  assert.match(row().textContent, new RegExp(t('ran.rowSoon')));
  await press();
  assert.deepEqual(labels(), [t('ran.off'), t('ran.takeBack'), t('ask.cancel')]);
  await choose('ran.off');
  assert.deepEqual(asked.splice(0), [['framesSet', false]]);
  // the permission is still there: nothing to ask
  await press();
  assert.deepEqual(asked.splice(0), [['framesSet', true]]);
  await press(); await choose('ran.takeBack');
  assert.deepEqual(asked.splice(0), [['framesAllow', false]]);
  assert.equal(await isOn(), false);
});

test('a permission that is gone while the switch is on: asked again, or off', async () => {
  await api.framesSet(true); asked.length = 0;
  await open('screen');
  assert.match(row().textContent, new RegExp(t('ran.noRight')));
  await press();
  assert.deepEqual(labels(), [t('ask.cancel'), t('ran.allow'), t('ran.off')]);
  await choose('ran.off');
  assert.deepEqual(asked.splice(0), [['framesSet', false]]);
});

test('a system that cannot tell has no such row', async () => {
  const { platform } = state;
  state.platform = { ...platform, features: { ...platform.features, frames: false } };
  await open('screen');
  assert.ok(!keys().includes('frames'));
  state.platform = platform;
});
