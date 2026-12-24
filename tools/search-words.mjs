// What a language still lacks for the search: node tools/search-words.mjs de
// Prints each row without everyday words in js/searchlang/<language>.js, its name there and what English calls it.
import { readdirSync } from 'node:fs';

const js = new URL('../crates/hex-app/ui/js/', import.meta.url);
const langs = readdirSync(new URL('searchlang/', js)).map((f) => f.slice(0, -3)).filter((l) => l !== 'ru' && l !== 'en');
const l = process.argv[2];
if (!langs.includes(l)) { console.log('node tools/search-words.mjs ' + langs.join('|')); process.exit(1); }
const { WORDS } = await import(new URL('searchwords.js', js));
const own = (await import(new URL(`searchlang/${l}.js`, js))).default;
const missing = Object.keys(WORDS).filter((k) => !(own.places[k] || '').trim());
for (const k of missing) console.log(`'${k}': '',   // ${(WORDS[k].match(/(?:^|\s)[a-z][a-z_]*/gi) || []).join('').trim()}`);
console.log(`\n${l}: ${missing.length} of ${Object.keys(WORDS).length} rows without words; ${own.same.length} lines of words that mean the same`);
