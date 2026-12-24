// "When everything is downloaded" in the actions of Downloads. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { app } from './helpers/dom.mjs';

const { setInterval: every } = globalThis;
globalThis.setInterval = (...a) => every(...a).unref();
const ui = '../../crates/hex-app/ui/js/';
const { api } = await import(ui + 'ipc.js');
const { t } = await import(ui + 'i18n.js');
const { whenDone } = await import(ui + 'parts/whendone.js');
Object.getPrototypeOf(app).animate = () => ({});
const layer = Object.assign(document.createElement('div'), { after() {} });
const box = document.createElement('div');
document.getElementById = (id) => (id === 'menu' ? layer : id === 'toast' ? box : null);

const all = { sleep: true, restart: true, shutdown: true };
async function ask(later, power = all) {
  layer.textContent = '';
  api.couchStatus = async () => ({ later, power });
  await whenDone(null);
  return layer.querySelectorAll('.menu-item').map((x) => [x.querySelector('.menu-lbl').textContent, x.getAttribute('aria-checked')]);
}

test('nothing, sleep, shut down, with the plan checked', async () => {
  const [none, sleep, off] = ['nothing', 'sleep', 'shutdown'].map((k) => t('dl.after.' + k));
  assert.deepEqual(await ask({ available: true, action: null, at: null }), [[none, 'true'], [sleep, 'false'], [off, 'false']]);
  assert.deepEqual(await ask({ available: true, action: 'shutdown', at: null }), [[none, 'false'], [sleep, 'false'], [off, 'true']]);
  assert.deepEqual(await ask({ available: true, action: null, at: null }, { ...all, sleep: false }), [[none, 'true'], [off, 'false']], 'this computer cannot sleep');
  assert.deepEqual((await ask({ available: true, action: 'sleep', at: 1 })).map((x) => x[1]), ['false', 'false', 'false'], 'the sleep timer is another plan');
  assert.deepEqual(await ask({ available: false, action: null, at: null }), [], 'nothing downloads');
});
