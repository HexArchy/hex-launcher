#!/usr/bin/env node
// Puts the texts of all i18n<area>.js into i18n.js: some thirty files less to ask for at every start (docs/performance.md, "The texts in one file").
//   node tools/fold-i18n.mjs --check         says what would happen
//   node tools/fold-i18n.mjs --out <dir>     writes a copy of the interface with the texts folded, to measure or to look at
//   node tools/fold-i18n.mjs                 does it here: i18n.js, the tests that read an area by itself, and the area files are gone
// Every area keeps its name as an export of i18n.js, so `(await import('…/i18n.js')).dlwake` is what `i18ndlwake.js` was.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const UI = path.join(ROOT, 'crates/hex-app/ui'), TESTS = path.join(ROOT, 'tests/js');
const args = process.argv.slice(2), check = args.includes('--check'), out = args.includes('--out') && path.resolve(args[args.indexOf('--out') + 1] || '');
const read = (f) => fs.readFileSync(f, 'utf8');
const fail = (m) => { console.error(m); process.exit(1); };

/** i18n.js with every area in it as a constant of its own scope, and the files that are then not needed. */
function fold(js) {
  const src = read(path.join(js, 'i18n.js')), nl = src.includes('\r\n') ? '\r\n' : '\n', areas = [], blocks = [];
  const rest = src.replaceAll('\r\n', '\n').replace(/^import \* as (\w+) from '\.\/(i18n\w+)\.js';\n/gm, (_, name, file) => { areas.push({ name, file: file + '.js' }); return '\0'; });
  if (!areas.length) fail('nothing to fold: i18n.js imports no i18n<area>.js');
  const taken = new Set(areas.map((a) => a.file));
  const loose = fs.readdirSync(js).filter((f) => /^i18n\w+\.js$/.test(f) && !taken.has(f));
  if (loose.length) fail('not read by i18n.js, so not folded: ' + loose.join(', '));
  for (const { name, file } of areas) {
    const text = read(path.join(js, file)).replaceAll('\r\n', '\n').trimEnd();
    if (/^import\b|^export (?!const \w)/m.test(text)) fail(file + ': has an import, or an export that is not a constant');
    const names = [...text.matchAll(/^export const (\w+)/gm)].map((m) => m[1]);
    blocks.push(`// ==== ${name}\nexport const ${name} = (() => {\n${text.replace(/^export const/gm, 'const')}\nreturn { ${names.join(', ')} };\n})();\n`);
  }
  const at = rest.indexOf('\0');
  const text = rest.slice(0, at) + blocks.join('\n') + '\n// ==== everything else\n' + rest.slice(at).replaceAll('\0', '');
  return { text: text.replaceAll('\n', nl), areas };
}

const js = path.join(UI, 'js'), { text, areas } = fold(js);
// a test that reads one area by itself
const tests = fs.readdirSync(TESTS).filter((f) => f.endsWith('.mjs')).map((f) => {
  const file = path.join(TESTS, f), old = read(file);
  const now = old.replace(/await import\(((?:new URL\()?['"][^'"]*?)(i18n\w+\.js)(['"][^)\n]*\)?)\)/g, (all, a, area, z) => { const of = areas.find((x) => x.file === area); return of ? `(await import(${a}i18n.js${z})).${of.name}` : all; });
  return { file, old, now };
}).filter((x) => x.old !== x.now);

if (check) {
  console.log(`${areas.length} files into i18n.js (${Math.round(Buffer.byteLength(text) / 1024)} KB); tests to change: ${tests.map((x) => path.basename(x.file)).join(', ') || 'none'}`);
} else {
  if (out) fs.cpSync(UI, out, { recursive: true });
  const to = out ? path.join(out, 'js') : js;
  fs.writeFileSync(path.join(to, 'i18n.js'), text);
  for (const { file } of areas) fs.rmSync(path.join(to, file));
  if (!out) for (const x of tests) fs.writeFileSync(x.file, x.now);
  const { i18nGaps, i18nTables } = await import(pathToFileURL(path.join(to, 'i18n.js')).href), gaps = i18nGaps();
  if (gaps.missingInEn.length || gaps.missingInRu.length) fail('texts in one language only: ' + JSON.stringify(gaps));
  console.log(`${areas.length} files folded, ${Object.keys(i18nTables().en).length} texts${out ? ' in ' + out : ''}. Next: npx eslint . && npm test && node tools/i18n.mjs --strict`);
}
