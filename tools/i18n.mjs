#!/usr/bin/env node
// What the languages beside Russian and English lack, and the way to fill it in. For developers and translators; docs/languages.md.
//   node tools/i18n.mjs                      one line per language, then what is wrong; --strict fails when anything is
//   node tools/i18n.mjs de                   every open text of German with its English, its Russian and the place in the code
//   node tools/i18n.mjs de --export f.json   the same as a file to fill in ("text" of each entry); --all takes the finished texts too
//   node tools/i18n.mjs de --apply f.json    puts the texts of such a file into the language's files; also from a .txt with lines
//                                            "area:key = text"
//   node tools/i18n.mjs --accept [de]        English changed, the translations still fit
//   node tools/i18n.mjs --format             writes every file anew in the order of the English one, without keys that are gone
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const at = (...p) => path.join(ROOT, 'crates', ...p);
const read = (f) => fs.readFileSync(f, 'utf8').replaceAll('\r\n', '\n');
const load = (f) => import(pathToFileURL(f).href);
const SEEN = path.join(ROOT, 'tools', 'i18n-seen.txt');
const NSIS = { de: ['German', 'GERMAN'], fr: ['French', 'FRENCH'], es: ['Spanish', 'SPANISH'], 'pt-BR': ['PortugueseBR', 'PORTUGUESEBR'],
  pl: ['Polish', 'POLISH'], tr: ['Turkish', 'TURKISH'], uk: ['Ukrainian', 'UKRAINIAN'],
  'zh-CN': ['SimpChinese', 'SIMPCHINESE'],
  ja: ['Japanese', 'JAPANESE'],
  ko: ['Korean', 'KOREAN'],
};

const { LANGS } = await load(at('hex-app/ui/js/langs.js'));
export const IDS = LANGS.map((l) => l.id).filter((id) => id !== 'ru' && id !== 'en');
const localeOf = (id) => LANGS.find((l) => l.id === id).locale;
const formsOf = (id) => new Intl.PluralRules(localeOf(id)).resolvedOptions().pluralCategories.length;

// ---- the originals: { area: { ru: {}, en: {} } }
function rustTexts(file) {
  const ru = {}, en = {}, str = '"((?:[^"\\\\]|\\\\.)*)"';
  for (const m of read(file).matchAll(new RegExp(`^ {4}(\\w+):\\s*${str},\\s*${str};`, 'gm'))) {
    ru[m[1]] = JSON.parse(`"${m[2]}"`);
    en[m[1]] = JSON.parse(`"${m[3]}"`);
  }
  return { ru, en };
}
const nsisTexts = (file) => Object.fromEntries([...read(file).matchAll(/^LangString (\w+) \S+ "(.*)"$/gm)].map((m) => [m[1], m[2]]));
export async function originals() {
  const i18n = await load(at('hex-app/ui/js/i18n.js')), os = i18n.osTables(), phone = await load(at('hex-phone/web/texts.js'));
  return {
    ui: i18n.i18nTables(), mac: os.mac, linux: os.linux, phone: { ru: phone.ALL.ru, en: phone.ALL.en },
    app: rustTexts(at('hex-app/src/texts.rs')), setup: rustTexts(at('hex-setup/src/text.rs')),
    nsis: { ru: nsisTexts(at('hex-app/installer/Russian.nsh')), en: nsisTexts(at('hex-app/installer/English.nsh')) },
  };
}

// ---- the files of one language
const files = (id) => ({ ui: at('hex-app/ui/js/lang', id + '.js'), phone: at('hex-phone/web/lang', id + '.js'), app: at('hex-app/lang', id + '.txt'), setup: at('hex-setup/lang', id + '.txt'), nsis: at('hex-app/installer', NSIS[id][0] + '.nsh') });
const lines = (file) => Object.fromEntries(read(file).split('\n').filter((l) => l.includes(' = ') && !l.startsWith('#')).map((l) => { const i = l.indexOf(' = '); return [l.slice(0, i).trim(), l.slice(i + 3).replace(/(?<!\$)\\n/g, '\n')]; }));   // $\n is NSIS's own
export async function language(id) {
  const f = files(id), has = (p) => fs.existsSync(p);
  const ui = has(f.ui) ? await load(f.ui) : {};
  return {
    ui: { ...ui.texts }, mac: { ...ui.mac }, linux: { ...ui.linux }, macFix: ui.macFix || [],
    phone: has(f.phone) ? { ...(await load(f.phone)).default } : {}, app: has(f.app) ? lines(f.app) : {}, setup: has(f.setup) ? lines(f.setup) : {}, nsis: has(f.nsis) ? nsisTexts(f.nsis) : {},
  };
}
/** What a language has to have: a text that is empty in English stays empty everywhere. */
// texts only some languages show: the others need not translate them
const ONLY = { 'ui:osk.ime': ['zh-CN', 'ja', 'ko'] };
const wanted = (src, area, id) => Object.entries(src[area].en).filter(([k, en]) => en && (!id || !ONLY[`${area}:${k}`] || ONLY[`${area}:${k}`].includes(id)));
const AREAS = ['ui', 'mac', 'linux', 'phone', 'app', 'setup', 'nsis'];
const quote = (s) => "'" + JSON.stringify(s).slice(1, -1).replaceAll('\\"', '"').replaceAll("'", "\\'") + "'";
const name = (k) => (/^[A-Za-z_]\w*$/.test(k) ? k : quote(k));
function save(id, own, src) {
  const f = files(id), info = LANGS.find((l) => l.id === id);
  const keys = (area) => wanted(src, area, id).map(([k]) => k).filter((k) => own[area][k] != null);
  const obj = (area) => '{\n' + keys(area).map((k) => `  ${name(k)}: ${quote(own[area][k])},\n`).join('') + '}';
  const put = (file, text) => { fs.mkdirSync(path.dirname(file), { recursive: true }); const crlf = fs.existsSync(file) && fs.readFileSync(file, 'utf8').includes('\r\n'); fs.writeFileSync(file, crlf ? text.replaceAll('\n', '\r\n') : text); };
  const fix = own.macFix.map(([re, to]) => `  [${re}, ${quote(to)}],\n`).join('');
  put(f.ui, `// ${info.name}. Loaded only when it is the language in use; a text missing here is shown in English.\n// Change texts here or with tools/i18n.mjs, which also lists what is missing (docs/languages.md).\nexport const texts = ${obj('ui')};\n\n// what macOS and Linux say otherwise\nexport const mac = ${obj('mac')};\nexport const linux = ${obj('linux')};\n// the computer in every other text on macOS\nexport const macFix = [\n${fix}];\n`);
  put(f.phone, `// ${info.name}: the words of the phone page. English and the rules: ../texts.js.\nexport default ${obj('phone')};\n`);
  const txt = (area, head) => head + keys(area).map((k) => `${k} = ${own[area][k].replaceAll('\n', '\\n')}\n`).join('');
  put(f.app, txt('app', '# Tray, notifications, message boxes. Russian and English are in src/texts.rs; docs/languages.md\n'));
  put(f.setup, txt('setup', '# The setup program. Russian and English are in src/text.rs; docs/languages.md\n'));
  put(f.nsis, keys('nsis').map((k) => `LangString ${k} \${LANG_${NSIS[id][1]}} "${own.nsis[k]}"\n`).join(''));
}

// ---- which English a translation was made from: "area:key hash [language=hash ...]", a language only where it is behind
const hash = (s) => createHash('sha256').update(s).digest('hex').slice(0, 6);
function readSeen() {
  const seen = new Map();
  if (fs.existsSync(SEEN)) for (const l of read(SEEN).split('\n')) { const [k, base, ...own] = l.split(' '); if (base) seen.set(k, { base, own: Object.fromEntries(own.map((o) => o.split('='))) }); }
  return seen;
}
const seenOf = (seen, k, id) => { const e = seen.get(k); return e && (e.own[id] || e.base); };
function saveSeen(src, all, fresh) {
  const old = readSeen();
  let out = '';
  for (const area of AREAS) for (const [k, en] of wanted(src, area)) {
    const key = `${area}:${k}`, now = hash(en), own = {};
    for (const id of IDS) if (all[id][area][k] != null) own[id] = fresh(id, area, k) ? now : seenOf(old, key, id) || now;
    if (!Object.keys(own).length) continue;
    const behind = Object.entries(own).filter(([, v]) => v !== now);
    out += [key, now, ...behind.map(([id, v]) => `${id}=${v}`)].join(' ') + '\n';
  }
  fs.writeFileSync(SEEN, out);
}

// ---- checks
export const places = (s) => (s.match(/\{\w+\}|\$\{\w+\}|\{\{\w+\}\}/g) || []).sort().join(' ');
/** Texts with "|": forms of a plural, or a list that keeps its length (the months). */
const isList = (en) => en.split('|').length > 4;
export function faults(id, area, key, en, text) {
  const out = [], n = text.split('|').length;
  if (!text.trim()) out.push('empty');
  if (new Set(places(text).split(' ')).symmetricDifference(new Set(places(en).split(' '))).size) out.push(`places: "${places(en)}" in English, "${places(text)}" here`);
  // Ukrainian is written in Cyrillic too, but these four letters are only Russian
  if ((id === 'uk' ? /[ыэёъ]/i : /[Ѐ-ӿ]/).test(text) && !/[Ѐ-ӿ]/.test(en)) out.push(id === 'uk' ? 'Russian letters' : 'Cyrillic letters');
  if (/^\s|\s$/.test(text) && !/^\s|\s$/.test(en)) out.push('space at an end');
  if (area === 'ui') {
    if (isList(en) ? n !== en.split('|').length : en.includes('|') ? n < Math.min(2, formsOf(id)) || n > formsOf(id) : n > 1 && !en.includes('|')) out.push(`${n} forms`);
  }
  if (area === 'setup' && /[!¡]/.test(text)) out.push('the setup does not shout');
  if (area === 'nsis' && /(^|[^$])"/.test(text.replaceAll('$\\"', ''))) out.push('a bare quote');
  return out;
}

export async function check(id, src) {
  const own = await language(id), seen = readSeen(), r = { id, own, missing: [], changed: [], unknown: [], faults: [], count: 0 };
  for (const area of AREAS) {
    for (const [k, en] of wanted(src, area, id)) {
      r.count++;
      const text = own[area][k];
      if (text == null) { r.missing.push([area, k]); continue; }
      const was = seenOf(seen, `${area}:${k}`, id);
      if (was && was !== hash(en)) r.changed.push([area, k]);
      for (const f of faults(id, area, k, en, text)) r.faults.push([area, k, f]);
    }
    for (const k of Object.keys(own[area])) if (!src[area].en[k]) r.unknown.push([area, k]);
  }
  return r;
}

/** Where a text is used: the first t('key'), else the place that builds the key (t('acc.' + state)), else where it is written. */
function placesInCode() {
  const list = [], walk = (d, ext) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); if (e.isDirectory()) { if (!/^(lang|vendor)$/.test(e.name)) walk(p, ext); } else if (ext.test(e.name)) list.push([path.relative(ROOT, p).replaceAll('\\', '/'), read(p).split('\n')]); } };
  walk(at('hex-app/ui/js'), /\.js$/); walk(at('hex-app/src'), /\.rs$/); walk(at('hex-setup/src'), /\.rs$/); walk(at('hex-phone/web'), /\.js$/);
  const own = (f) => /\/(i18n\w*|texts?)\.(js|rs)$/.test(f);
  const scope = { app: 'crates/hex-app/src', setup: 'crates/hex-setup/src', phone: 'crates/hex-phone/web' };
  const find = (dir, test, defs) => { for (const [f, ls] of list) if (f.startsWith(dir) && own(f) === defs) { const i = ls.findIndex(test); if (i >= 0) return `${f}:${i + 1}`; } return null; };
  return (area, key) => {
    if (area === 'nsis') return 'crates/hex-app/installer/English.nsh';
    const dir = scope[area] || 'crates/hex-app/ui/js', rust = area === 'app' || area === 'setup';
    if (rust) return find(dir, (l) => new RegExp(`T::${key}\\b`).test(l), false) || find(dir, (l) => l.trim().startsWith(key + ':'), true) || '';
    const quoted = [`'${key}'`, `"${key}"`, `\`${key}\``];
    let hit = find(dir, (l) => quoted.some((q) => l.includes(q)), false);
    for (let p = key; !hit && p.includes('.');) { p = p.slice(0, p.lastIndexOf('.')); hit = find(dir, (l) => l.includes(`'${p}.'`) || l.includes(`\`${p}.\${`), false); }
    return hit || find(dir, (l) => l.includes(`'${key}':`) || new RegExp(`\\b${key.replaceAll('.', '\\.')}:`).test(l), true) || '';
  };
}

async function main(args) {
  const flag = (n) => args.includes('--' + n), value = (n) => args[args.indexOf('--' + n) + 1];
  const id = args.find((a) => IDS.includes(a)), src = await originals();
  if (args[0] && !args[0].startsWith('-') && !id) { console.error(`${args[0]}: not a language of langs.js (${IDS.join(', ')})`); return 2; }
  const everyone = async () => Object.fromEntries(await Promise.all(IDS.map(async (l) => [l, await language(l)])));
  if (flag('format') || flag('accept')) {
    const all = await everyone();
    if (flag('format')) for (const l of IDS) save(l, all[l], src);
    saveSeen(src, all, (l) => flag('accept') && (!id || l === id));
    console.log('done');
    return 0;
  }
  if (flag('apply')) {
    const file = value('apply'), all = await everyone(), own = all[id], took = new Set(), bad = [];
    const entries = file.endsWith('.json') ? JSON.parse(read(file)).filter((e) => e.text).map((e) => [e.area, e.key, e.text])
      : Object.entries(lines(file)).map(([k, v]) => [k.slice(0, k.indexOf(':')), k.slice(k.indexOf(':') + 1), v]);
    for (const [area, key, text] of entries) {
      const en = src[area]?.en[key];
      const f = en == null ? ['no such key'] : faults(id, area, key, en, text);
      if (f.length) { bad.push(`${area}:${key}: ${f.join('; ')}`); continue; }
      own[area][key] = text;
      took.add(`${area}:${key}`);
    }
    save(id, own, src);
    if (!flag('later')) saveSeen(src, all, (l, a, k) => l === id && took.has(`${a}:${k}`));
    console.log(`${took.size} texts taken, ${bad.length} refused${bad.map((b) => '\n  ' + b).join('')}`);
    return bad.length ? 1 : 0;
  }
  if (id) {
    const r = await check(id, src), where = placesInCode(), old = new Set(r.changed.map((x) => x.join(':')));
    const open = flag('all') ? AREAS.flatMap((a) => wanted(src, a, id).map(([k]) => [a, k])) : [...r.missing, ...r.changed];
    const entries = open.map(([area, key]) => ({ area, key, en: src[area].en[key], ru: src[area].ru[key], place: where(area, key), ...(old.has(`${area}:${key}`) && { note: 'the English changed' }), text: old.has(`${area}:${key}`) || flag('all') ? r.own[area][key] || '' : '' }));
    if (flag('export')) { fs.writeFileSync(value('export'), JSON.stringify(entries, null, 1)); console.log(`${entries.length} texts written`); return 0; }
    for (const e of entries) console.log(`${e.area}:${e.key}   ${e.place}${e.note ? '   (' + e.note + ')' : ''}\n    en  ${e.en}\n    ru  ${e.ru}${e.text ? `\n    ${id}  ${e.text}` : ''}`);
    for (const [a, k, f] of r.faults) console.log(`${a}:${k}   ${f}`);
    console.log(`${r.missing.length} missing, ${r.changed.length} with changed English, ${r.faults.length} faults`);
    return flag('strict') && entries.length + r.faults.length ? 1 : 0;
  }
  let open = 0;
  for (const l of IDS) {
    const r = await check(l, src);
    open += r.missing.length + r.changed.length + r.unknown.length + r.faults.length;
    console.log(`${l.padEnd(6)} ${r.count - r.missing.length} of ${r.count} texts, ${r.missing.length} missing, ${r.changed.length} with changed English, ${r.unknown.length} no longer used, ${r.faults.length} faults`);
    for (const [a, k, f] of r.faults) console.log(`       ${a}:${k}: ${f}`);
  }
  return flag('strict') && open ? 1 : 0;
}
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) process.exitCode = await main(process.argv.slice(2));
