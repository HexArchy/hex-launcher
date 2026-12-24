// The lists of others that Hex carries: where they come from, under which licence, how old they are, and how to renew them.
// Hex never fetches them itself. Look at this before a release (docs/will-it-run.md); tools/release-notes.mjs warns after 60 days.
//   node tools/data.mjs                       how old every list is
//   node tools/data.mjs --renew [name ...]    fetches them (one or two requests each) and writes the files; then look at the diff
//   node tools/data.mjs --renew cards --from pci.ids                     from a file that was downloaded by hand
//   node tools/data.mjs --renew anticheat --from games.json --day <YYYY-MM-DD: the day of its last commit>
// Afterwards: cargo test -p hex-shop fit
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const at = (f) => path.join(ROOT, f);
export const OLD = 60;   // days

async function get(url, json) {
  const r = await fetch(url, { signal: AbortSignal.timeout(60_000) });
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return json ? r.json() : r.text();
}

/** The games of Steam whose anti-cheat blocks them under Proton. */
export function anticheat(games) {
  const rows = new Map();
  for (const g of JSON.parse(games)) {
    const id = String((g.storeIds || {}).steam || ''), kind = { Denied: 'D', Broken: 'B' }[g.status], day = /^\d{4}-\d\d/.exec(g.dateChanged || '');
    if (!/^\d+$/.test(id) || !kind || !day || g.native) continue;
    rows.set(+id, `${id} ${kind} ${day[0]}`);
  }
  return [...rows].sort((a, b) => a[0] - b[0]).map((r) => r[1]);
}

/** The names of graphics cards, as `pci_name` in crates/hex-platform/src/hardware.rs reads them on Linux, without those for workstations and the
 *  GeForce cards from before 2014 (three digits up to 799). */
export function cards(ids) {
  const MAKERS = { '10de': 'NVIDIA', 1002: 'AMD', 8086: 'Intel' }, names = new Set();
  let maker = '';
  for (const l of ids.split(/\r?\n/)) {
    if (/^[0-9a-f]{4} {2}/.test(l)) maker = MAKERS[l.slice(0, 4)] || '';
    const name = maker && /^\t[0-9a-f]{4} {2}.*\[([^[\]]+)\][^[\]]*$/.exec(l);
    if (!name || !/GeForce (GTX|RTX|GT|MX)|Radeon RX|Radeon \d+M\b|\bArc\b/.test(name[1]) || /audio|usb/i.test(l)) continue;
    if (/GeForce \w+ [1-7]\d\d(?!\d)|Arc Pro|Engineering/.test(name[1])) continue;
    names.add(`${maker} ${name[1].replace(new RegExp('^' + maker + ' '), '').replace(/\s+/g, ' ').trim()}`);
  }
  return [...names].sort((a, b) => (a < b ? -1 : 1));
}

const AWACY = 'AreWeAntiCheatYet/AreWeAntiCheatYet';
export const LISTS = [
  {
    name: 'anticheat', file: 'crates/hex-shop/src/fit/anticheat.txt', source: `https://github.com/${AWACY}`, licence: 'MIT', make: anticheat,
    what: ['Games of Steam whose anti-cheat blocks them under Proton: app number, D (refused by the developer) or B (does not work), last change.',
      `From https://github.com/${AWACY}, MIT licence, Copyright (c) 2021 Starz0r, Curve.`],
    async load() {
      const [last] = await get(`https://api.github.com/repos/${AWACY}/commits?path=games.json&per_page=1`, true);
      return { text: await get(`https://raw.githubusercontent.com/${AWACY}/${last.sha}/games.json`), day: last.commit.committer.date.slice(0, 10) };
    },
    /** The notices name its day. */
    also: ['THIRD-PARTY-NOTICES.txt', 'tools/gen-notices.ps1'],
  },
  {
    name: 'cards', file: 'crates/hex-shop/tests/fixtures/cards.txt', source: 'https://pci-ids.ucw.cz', licence: 'BSD-3-Clause (or GPL-2.0-or-later)', make: cards,
    what: ['Names of graphics cards for players, from 2014 on. Only a test reads them: it says which ones the table in src/fit/gpu.rs does not know. Not a part of Hex.',
      'From https://pci-ids.ucw.cz (pci.ids), 3-clause BSD licence, maintained by Albert Pool, Martin Mares and other volunteers.'],
    load: async () => ({ text: await get('https://pci-ids.ucw.cz/v2.2/pci.ids') }),
    dayIn: (text) => /^#\s+Date:\s+(\d{4}-\d\d-\d\d)/m.exec(text)?.[1],
  },
];

/** A list as it is in the repository: { day: of the source, checked: when somebody last looked for a newer one, rows }. */
export function read(list) {
  const lines = fs.readFileSync(at(list.file), 'utf8').split(/\r?\n/).filter(Boolean), head = lines.filter((l) => l.startsWith('#'));
  return { day: /^# (\d{4}-\d\d-\d\d)$/.exec(head[0])?.[1], checked: /\blooked on (\d{4}-\d\d-\d\d)/.exec(head.join('\n'))?.[1], rows: lines.slice(head.length) };
}

/** One sentence for every list nobody has renewed for OLD days. */
export function stale(now = Date.now(), lists = LISTS.map((l) => ({ ...l, ...read(l) }))) {
  const age = (l) => Math.floor((now - Date.parse(l.checked)) / 86_400_000);
  return lists.filter((l) => !(age(l) <= OLD)).map((l) => `the list "${l.name}" was last renewed ${l.checked ? `${age(l)} days ago` : 'at an unknown time'}: node tools/data.mjs --renew ${l.name}`);
}

const today = () => new Date().toISOString().slice(0, 10);
const inWords = (day) => new Date(day).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });

async function renew(list, from, day) {
  const got = from ? { text: fs.readFileSync(from, 'utf8'), day } : await list.load();
  got.day ||= list.dayIn?.(got.text);
  if (!/^\d{4}-\d\d-\d\d$/.test(got.day || '')) throw new Error(`${list.name}: of which day is it? (--day)`);
  const rows = list.make(got.text), old = read(list);
  // a source that changed its form gives few rows or none: the old list is better than that
  if (rows.length < old.rows.length * 0.8) throw new Error(`${list.name}: only ${rows.length} rows, there were ${old.rows.length}. Has the source changed its form?`);
  fs.writeFileSync(at(list.file), [`# ${got.day}`, ...list.what.map((l) => '# ' + l), `# Made by tools/data.mjs, looked on ${today()}.`, ...rows].join('\n') + '\n');
  for (const f of list.also || []) {
    const text = fs.readFileSync(at(f), 'utf8'), next = text.replace(/(community list of )\d+ \w+ \d{4}/, `$1${inWords(got.day)}`);
    if (!/community list of \d+ \w+ \d{4}/.test(text)) throw new Error(`${f} does not name the day of the list any more`);
    if (next !== text) fs.writeFileSync(at(f), next);
  }
  const was = new Set(old.rows), is = new Set(rows);
  console.log(`${list.name}: ${rows.length} rows of ${got.day}, ${rows.filter((r) => !was.has(r)).length} new or changed, ${old.rows.filter((r) => !is.has(r)).length} gone`);
}

async function main(args) {
  const opt = (k) => { const i = args.indexOf('--' + k); return i < 0 ? '' : args.splice(i, 2)[1] || ''; };
  const from = opt('from'), day = opt('day');
  if (args[0] !== '--renew') {
    for (const l of LISTS) { const r = read(l); console.log(`${l.name}: ${r.rows.length} rows of ${r.day}, looked for a newer one on ${r.checked}. ${l.source}, ${l.licence}`); }
    for (const s of stale()) console.log(s);
    return;
  }
  const names = args.slice(1), unknown = names.filter((n) => !LISTS.some((l) => l.name === n));
  if (unknown.length || from && names.length !== 1) throw new Error(`which list? ${LISTS.map((l) => l.name).join(', ')}`);
  for (const l of LISTS.filter((x) => !names.length || names.includes(x.name))) await renew(l, from, day);
  console.log('Now: git diff, cargo test -p hex-shop fit');
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2)).catch((e) => { console.error(String(e.message || e)); process.exit(1); });
