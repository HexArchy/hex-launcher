// The few lines of the release notes on the update card. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { shortNotes } from '../../crates/hex-app/ui/js/notes.js';

test('a change is its bold opening or its first sentence, details are left out', () => {
  const n = shortNotes('\nOne *calm* line with a [link](https://x.y).\n\n### Added\n- **New thing.** Long story.\n  - a detail\n- Plain words here. And more.\n* `code` is fine\n');
  assert.equal(n.intro, 'One calm line with a link.');
  assert.deepEqual(n.items, ['New thing', 'Plain words here', 'code is fine']);
  assert.deepEqual(shortNotes(null), { intro: '', items: [] });
});

test('every released section of the changelog gives something to show', () => {
  const all = readFileSync(new URL('../../CHANGELOG.md', import.meta.url), 'utf8').split(/^## \[/m).slice(2, 8);
  for (const s of all) {
    const { items } = shortNotes(s.slice(s.indexOf('\n')));
    assert.ok(items.length, s.slice(0, 20));
    for (const i of items) assert.ok(i.length < 260 && !/\*\*|\]\(/.test(i), i);
  }
});
