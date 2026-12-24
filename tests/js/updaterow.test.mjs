// The last row of the menu says which Hex this is and whether there is a newer one (js/parts/update.js). Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/';
const { state } = await import(ui + 'js/state.js');
const { t } = await import(ui + 'js/i18n.js');
const { updateRows } = await import(ui + 'js/parts/update.js');
const row = (phase, version = '') => { state.updCheck = { phase, version }; return updateRows()[0]; };
state.env = { version: '0.4.9' };

test('every answer of the check has its own words, and only a newer version changes the name of the row', () => {
  const said = new Set();
  for (const p of ['idle', 'newest', 'offline', 'failed']) { const r = row(p); assert.equal(r.label, t('upd.check')); assert.match(r.desc, /0\.4\.9/); said.add(r.desc); }
  assert.equal(said.size, 4);
  assert.equal(row('checking').value, t('upd.checking'));
  for (const p of ['found', 'later']) assert.equal(row(p, '0.5.0').label, t('upd.to', { v: '0.5.0' }));
});

test('a program without updates, and a child, only see the version', () => {
  assert.equal(row('none').kind, 'info');
  state.family = { child: true };
  const r = row('found', '0.5.0');
  assert.equal(r.kind, 'info'); assert.equal(r.label, t('set.about', { v: '0.4.9' }));
  state.family = null;
});
