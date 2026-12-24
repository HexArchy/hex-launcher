// The text size a first start picks for a small built-in screen. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';

const { sizeForPanel } = await import('../../crates/hex-app/ui/js/scale.js');
const inch = (n) => n * 25.4;

test('screens held in the hands', () => {
  for (const [name, d, w, h, want] of [
    ['Steam Deck LCD', 7, 1280, 800, 'largest'], ['the same, upright', 7, 800, 1280, 'largest'], ['Steam Deck OLED', 7.4, 1280, 800, 'largest'],
    ['ROG Ally', 7, 1920, 1080, 'largest'], ['ROG Ally at 150 %', 7, 1280, 720, 'largest'], ['Legion Go S', 8, 1920, 1200, 'large'],
    ['Legion Go', 8.8, 2560, 1600, null], ['laptop', 13.3, 1920, 1200, null], ['big laptop', 16, 2560, 1600, null],
  ]) assert.equal(sizeForPanel(inch(d), w, h), want, name);
});

test('never smaller than the system asks for, and nothing without a size', () => {
  assert.equal(sizeForPanel(inch(8), 1920, 1200, 125), null);
  assert.equal(sizeForPanel(inch(7), 1280, 800, 125), 'largest');
  assert.equal(sizeForPanel(undefined, 1280, 800), null);
  assert.equal(sizeForPanel(178, 0, 0), null);
});
