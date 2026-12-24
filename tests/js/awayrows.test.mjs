// What takes something away stands last, under a heading of its own, and names what goes; the question behind it offers "Cancel" first.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import './helpers/dom.mjs';

const ui = new URL('../../crates/hex-app/ui/js/', import.meta.url);
const { state } = await import(new URL('state.js', ui));
const { t } = await import(new URL('i18n.js', ui));
const { awayRows } = await import(new URL('parts/rows.js', ui));
const { accountDetailRows } = await import(new URL('parts/accplat.js', ui));

test('a heading comes first, and every row is marked', () => {
  const rows = awayRows([{ key: 'a', label: 'A' }, { key: 'b', label: 'B' }]);
  assert.deepEqual(rows.map((r) => r.kind), ['head', 'action', 'action']);
  assert.equal(rows[0].label, t('mg.remove'));
  assert.ok(rows[1].danger && rows[2].danger);
});

test('the account names itself in the last row', () => {
  state.accounts = [{ source: 'gog', state: 'signedIn' }];
  const rows = accountDetailRows('gog', { id: 'x', name: 'Hexplayer', web: { state: 'signedIn' } }, { anchor: () => null, done() {} });
  assert.equal(rows.at(-2).kind, 'head');
  assert.match(rows.at(-1).label, /Hexplayer/);
});

/** In a question with one yes, "Cancel" is the first item of the menu. A choice of drives (sep) is no question. */
test('no menu ends with Cancel', () => {
  const bad = [];
  for (const f of fs.readdirSync(ui, { recursive: true }).map(String).filter((x) => x.endsWith('.js') && !x.startsWith('lang'))) {
    const s = fs.readFileSync(new URL(f.replaceAll('\\', '/'), ui), 'utf8');
    for (const m of s.matchAll(/\{ label: t\('(?:ask|acc)\.cancel'\), run: \(\) => (?:\{\}|\w+\([^)]*\)) \},?\s*\]/g)) bad.push(f + ': ' + m[0].slice(0, 60));
  }
  assert.deepEqual(bad, []);
});
