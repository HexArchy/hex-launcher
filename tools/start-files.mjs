// The files the interface loads at its start: every module main.js reaches through static imports, largest first, and through which
// one it came in (`node tools/start-files.mjs`). tests/js/startfiles.test.mjs keeps an eye on the number and the size.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const UI = path.join(path.dirname(fileURLToPath(import.meta.url)), '../crates/hex-app/ui');
const IMPORT = /^\s*(?:import|export)\s(?:[^'"();]*?\sfrom\s*)?['"](\.[^'"]+)['"]/gm;

/** [{ file, bytes, from }], in the order in which the imports are met. Line ends do not count, they differ between checkouts. */
export function startModules(ui = UI, entry = 'js/main.js') {
  const seen = new Map();
  const visit = (file, from) => {
    if (seen.has(file)) return;
    const text = fs.readFileSync(path.join(ui, file), 'utf8').replaceAll('\r\n', '\n');
    seen.set(file, { file, bytes: Buffer.byteLength(text), from });
    for (const m of text.matchAll(IMPORT)) visit(path.posix.join(path.posix.dirname(file), m[1]), file);
  };
  visit(entry, null);
  return [...seen.values()];
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  const list = startModules(), kb = (n) => (n / 1024).toFixed(0) + ' KB';
  for (const m of [...list].sort((a, b) => b.bytes - a.bytes)) console.log(kb(m.bytes).padStart(7), m.file, m.from ? `<- ${m.from}` : '');
  console.log(`${list.length} modules, ${kb(list.reduce((n, m) => n + m.bytes, 0))}`);
}
