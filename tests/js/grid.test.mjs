// The sizes of text, the levels of white and the corners come from the variables of css/base.css: docs/ui-rules.md, "The grid".
// Where things stand is measured in a browser: node tools/align.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

const DIR = new URL('../../crates/hex-app/ui/css/', import.meta.url);
// first use: a stage of its own with larger type, built apart from the screens of every day
const APART = new Set(['wizard.css', 'stage.css', 'update.css']);
const rules = [];
for (const file of fs.readdirSync(DIR).filter((f) => f.endsWith('.css') && !APART.has(f))) {
  const css = fs.readFileSync(new URL(file, DIR), 'utf8').replace(/\/\*[^]*?\*\//g, (c) => c.replace(/[^\n]/g, ' '));
  for (const m of css.matchAll(/([^{};]+)\{([^{}]*)\}/g)) rules.push({ file, line: css.slice(0, m.index + m[1].search(/\S/)).split('\n').length, sel: m[1].trim().replace(/\s+/g, ' '), body: m[2] });
}
const where = (r, what) => `css/${r.file}:${r.line} ${r.sel.slice(0, 60)}: ${what}`;

// 'file selector': why this one has its own size
const SIZES = {
  'access.css .big-text .stt-big': 'a number that shares its line at larger text',
  'friends.css .fr-marks .lmark': 'a letter inside a mark of 34 units',
  'hints.css .gl': 'a letter drawn on a key',
  'padtest.css .pt-pad text': 'a letter inside the drawing, in units of the drawing',
  'settings.css .st-row[data-kind="card"] .st-thumb.ph': 'the letter in place of a large picture',
  'topbar.css .tab': 'the two words at the top of Home', 'topbar.css .clock': 'the clock beside them',
};

test('text has a size of the table', () => {
  const bad = [], used = new Set();
  for (const r of rules) for (const [, v] of r.body.matchAll(/font-size:\s*([^;]+)/g)) {
    if (/^(var\(--fs-(note|text|ctl|row|head|title|name|big)\)|inherit|0|[\d.]+em)$/.test(v.trim())) continue;
    if (/^calc\((\d+) \* var\(--u\)\)$/.test(v.trim()) && (+/\d+/.exec(v)[0] >= 70 || /\.ph$/.test(r.sel))) continue;   // numbers and titles that are a picture; a name on a drawn cover
    const key = Object.keys(SIZES).find((k) => k === `${r.file} ${r.sel}`);
    if (key) used.add(key); else bad.push(where(r, v.trim()));
  }
  assert.deepEqual(bad, [], 'use var(--fs-…), or name the reason in SIZES');
  assert.deepEqual(Object.keys(SIZES).filter((k) => !used.has(k)), [], 'an exception nobody needs');
});

test('white text has one of three levels, and follows the contrast setting', () => {
  const bad = [];
  for (const r of rules) for (const [, v] of r.body.matchAll(/(?:^|[;\s])color:\s*(rgba\(255, 255, 255,[^;]+)/g)) if (!/, \.06\)$/.test(v.trim())) bad.push(where(r, v.trim()));   // .06: a drawing behind the page
  assert.deepEqual(bad, [], 'use var(--text-soft), var(--text-dim) or var(--text-quiet)');
});

test('weights are 300 to 600', () => {
  assert.deepEqual(rules.flatMap((r) => [...r.body.matchAll(/font-weight:\s*(\d+)/g)].filter((m) => +m[1] > 600).map((m) => where(r, m[1]))), []);
});

test('corners of plates, small pictures and boxes come from the variables', () => {
  assert.deepEqual(rules.flatMap((r) => [...r.body.matchAll(/border-radius:\s*calc\((20|26|36) \* var\(--u\)\)/g)].map((m) => where(r, m[1]))), [], 'var(--r-pic), var(--r-plate), var(--r-box)');
});
