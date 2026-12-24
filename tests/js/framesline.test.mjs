// "How games run": the line on a game's page and the cards behind it. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import './helpers/dom.mjs';

const ui = '../../crates/hex-app/ui/js/';
const { lineParts, cardsOf } = await import(ui + 'parts/framesline.js');
const { t, i18nTables } = await import(ui + 'i18n.js');

test('no stutter is said in words, a tiny share is no zero, and every number has its name', () => {
  const r = { word: 'smooth', secs: 3600, fps: 59.7, low: 51.2, stutters: 0, lost: 0 };
  assert.deepEqual(lineParts(r), [t('ran.w.smooth'), t('ran.none')]);
  assert.match(lineParts({ ...r, stutters: 1, lost: 0.0002 })[1], /0[.,]1/);
  assert.equal(cardsOf(r).length, 4);
  assert.ok(cardsOf(r).every(([label, value]) => label && value && !/NaN|undefined/.test(value)));
});

test('unknown gives its reason and no number', () => {
  const { ru, en } = i18nTables();
  for (const why of ['short', 'away', 'noFrames', 'generated', 'lost', 'noRight', 'guarded', 'failed']) {
    assert.ok(['ran.y.', 'ran.why.'].every((k) => ru[k + why] && en[k + why]), why);
    const cards = cardsOf({ why, secs: 10, stutters: 0, lost: 0 });
    assert.equal(cards.length, 1);
    assert.doesNotMatch(cards[0][1], /\d/);
  }
});
