// Makes crates/hex-shop/src/fit/anticheat.txt from the community list AreWeAntiCheatYet (MIT licence, credited in THIRD-PARTY-NOTICES.txt):
// the games of Steam whose anti-cheat blocks them under Proton. Hex never fetches the list itself. After 18 months without a new one it
// stays silent, so run this before a release now and then, look at the diff and commit it (docs/will-it-run.md).
//   node tools/anticheat.mjs <games.json> <YYYY-MM-DD: the day of its last commit>
// games.json: https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const [file, date] = process.argv.slice(2);
if (!file || !/^\d{4}-\d\d-\d\d$/.test(date || '')) { console.error('node tools/anticheat.mjs <games.json> <YYYY-MM-DD>'); process.exit(2); }
const rows = new Map();
for (const g of JSON.parse(fs.readFileSync(file, 'utf8'))) {
  const id = String((g.storeIds || {}).steam || ''), kind = { Denied: 'D', Broken: 'B' }[g.status], at = /^\d{4}-\d\d/.exec(g.dateChanged || '');
  if (!/^\d+$/.test(id) || !kind || !at || g.native) continue;
  rows.set(+id, `${id} ${kind} ${at[0]}`);
}
const head = [
  `# ${date}`,
  '# Games of Steam whose anti-cheat blocks them under Proton: app number, D (refused by the developer) or B (does not work), last change.',
  '# From https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet, MIT licence, Copyright (c) 2021 Starz0r, Curve. Made by tools/anticheat.mjs.',
];
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '../crates/hex-shop/src/fit/anticheat.txt');
fs.writeFileSync(out, [...head, ...[...rows].sort((a, b) => a[0] - b[0]).map((r) => r[1])].join('\n') + '\n');
console.log(`${rows.size} games`);
