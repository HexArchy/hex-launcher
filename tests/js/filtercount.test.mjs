// How many filters of the store are set: choices, not the fields behind them. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const { filtersCount, defaultQuery } = await import('../../crates/hex-app/ui/js/catalog.js');

test('one choice counts once', () => {
  const n = (patch) => filtersCount({ ...defaultQuery(), ...patch });
  assert.equal(n({}), 0);
  assert.equal(n({ comingSoon: true, releasedOnly: false }), 1, 'coming soon');
  assert.equal(n({ releasedOnly: false }), 1, 'any release');
  assert.equal(n({ comingSoon: true, releasedOnly: false, freeToPlay: true }), 2);
  assert.equal(n({ tags: [122] }), 1);
  assert.equal(n({ tags: [122, 9], maxPrice: 200000 }), 3, 'as many as the summary names');
});
