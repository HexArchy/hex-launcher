// The end of a discount on a wished game. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';
const UI = '../../crates/hex-app/ui/js/';
const { setLang } = await import(UI + 'i18n.js');
const { saleEnd } = await import(UI + 'views/store.js');

test('a sale names its end where nothing else stands, and beside a verdict only its last hours', () => {
  setLang('en');
  const now = new Date(2026, 11, 20, 12).getTime() / 1000, H = 3600;
  const p = (hours, discountPercent = 50) => ({ discountPercent, endsAt: now + hours * H });
  assert.equal(saleEnd(p(200), null, now), 'until Dec 28');
  assert.equal(saleEnd(p(20), null, now), 'until Dec 21 · 20 h left');
  assert.equal(saleEnd(p(200), 'Good price', now), 'Good price');
  assert.equal(saleEnd(p(20), 'Good price', now), 'Good price · 20 h left');
  for (const none of [null, { discountPercent: 50 }, p(20, 0), p(-1)]) {
    assert.equal(saleEnd(none, null, now), null);
    assert.equal(saleEnd(none, 'Good price', now), 'Good price');
  }
});
