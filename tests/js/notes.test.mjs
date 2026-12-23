// The few lines of the release notes on the update card. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { shortNotes } from '../../crates/hex-app/ui/js/notes.js';
import { faults, section } from '../../tools/release-notes.mjs';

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

const both = '### In short\n- Calm updates\n- Prices from more stores\n\n### Коротко\n- Спокойные обновления\n- Цены из новых магазинов\n\n### Added\n- **A long story.** Details.\n';

test('the news is in the language of the user or not there at all', () => {
  assert.deepEqual(shortNotes(both, 'en').items, ['Calm updates', 'Prices from more stores']);
  assert.deepEqual(shortNotes(both, 'ru').items, ['Спокойные обновления', 'Цены из новых магазинов']);
  // a release without the blocks: English has the section itself, Russian has nothing
  const old = 'One line.\n\n### Added\n- **A long story.** Details.\n';
  assert.deepEqual(shortNotes(old, 'ru'), { intro: '', items: [] });
  assert.deepEqual(shortNotes(old, 'en'), { intro: 'One line.', items: ['A long story'] });
  // only the Russian block: English does not get Russian words
  assert.deepEqual(shortNotes('### Коротко\n- Слова\n\n### Added\n- Words\n', 'en').items, ['Words']);
});

test('a release without the news in both languages is refused', () => {
  const log = `# Changelog\n\n## [Unreleased]\n\n## [1.2.0] - 2030-01-01\n\n${both}\n## [1.1.0]\n- x\n`;
  assert.deepEqual(faults(section(log, '1.2.0')), []);
  assert.ok(!section(log, '1.2.0').includes('## [1.1.0]') && section(log, '1.2.0').includes('A long story'));
  assert.equal(section(log, '9.9.9'), '');
  assert.equal(faults(section(log, '1.1.0')).length, 2);
  assert.match(faults(both.replace('- Цены из новых магазинов\n', '')).join(), /2 points in English, 1 in Russian/);
  assert.match(faults(both.replace('Цены из новых магазинов', 'Prices')).join(), /not in the language/);
  assert.match(faults(both.replace('Calm updates', 'x'.repeat(91))).join(), /too long/);
});
