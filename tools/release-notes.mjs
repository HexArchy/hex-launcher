// The release notes of one version: its section of CHANGELOG.md, printed. Fails when the news for the update card is missing in a language.
// Warns, on stderr, when a list of others that Hex carries is old (tools/data.mjs): that stops no release.
//   node tools/release-notes.mjs 0.5.0 [CHANGELOG.md]
// The section starts with the same news twice, a few short lines each (the card in Hex reads them with ui/js/notes.js):
//   ### In short
//   - Updates have their own quiet screen
//
//   ### Коротко
//   - У обновлений теперь свой спокойный экран
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { NEWS, shortNotes } from '../crates/hex-app/ui/js/notes.js';
import { stale } from './data.mjs';

const MOST = 6, LONG = 90;

export function section(changelog, version) {
  const lines = changelog.split(/\r?\n/);
  const from = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (from < 0) return '';
  const to = lines.findIndex((l, i) => i > from && l.startsWith('## ['));
  return lines.slice(from + 1, to < 0 ? undefined : to).join('\n').trim();
}

/** What is wrong with the news, one sentence each. */
export function faults(notes) {
  const out = [];
  const has = (lang) => new RegExp(`^###\\s+${NEWS[lang]}\\s*$`, 'm').test(notes);
  const count = {};
  for (const [lang, title] of Object.entries(NEWS)) {
    if (!has(lang)) { out.push(`no "### ${title}" block`); continue; }
    const { items } = shortNotes(notes, lang);
    count[lang] = items.length;
    if (!items.length) out.push(`"### ${title}" has no points`);
    if (items.length > MOST) out.push(`"### ${title}" has ${items.length} points, the card shows ${MOST}`);
    for (const s of items) {
      if ([...s].length > LONG) out.push(`too long for the card (over ${LONG} characters): ${s}`);
      if (/[а-яё]/i.test(s) !== (lang === 'ru')) out.push(`not in the language of "### ${title}": ${s}`);
    }
  }
  if (count.en && count.ru && count.en !== count.ru) out.push(`${count.en} points in English, ${count.ru} in Russian`);
  return out;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [version, file] = process.argv.slice(2);
  const notes = section(fs.readFileSync(file || fileURLToPath(new URL('../CHANGELOG.md', import.meta.url)), 'utf8'), version);
  const bad = notes ? faults(notes) : [`empty or missing section "## [${version}]"`];
  if (bad.length) {
    for (const b of bad) console.error(`CHANGELOG.md, ${version}: ${b}`);
    process.exit(1);
  }
  for (const s of stale()) console.error((process.env.GITHUB_ACTIONS ? '::warning::' : 'warning: ') + s);
  process.stdout.write(notes + '\n');
}
