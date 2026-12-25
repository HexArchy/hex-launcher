// The interface is tested on its mocks. Does a mock take and answer what the real command does? Compares three sides:
//   Rust     the #[tauri::command] functions, their serde types and the events (tools/contract/rust.mjs, shape.mjs)
//   api.js   every `call('name', { ... })`, and how the pages call it
//   mock*.js runs every command and holds the answers and events against the Rust types (tools/contract/mocks.mjs)
//   node tools/contract.mjs                 what is wrong; exit code 1 if anything is
//   node tools/contract.mjs --hash=a&b      the mocks with these design switches only
//   node tools/contract.mjs --sweep         every design switch of the mocks one by one (about a minute)
//   node tools/contract.mjs --cmd=get_stats the type of a command and what the mock answers
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import os from 'node:os';
import { closing, lex, pieces, readRust, split } from './contract/rust.mjs';
import { check } from './contract/shape.mjs';
import { ask } from './contract/mocks.mjs';
import { ALLOWED, EVENTS, HASHES, RAW, inOrder, samples } from './contract/known.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..'), UI = join(ROOT, 'crates/hex-app/ui');
const arg = (k) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.slice(k.length + 3) || true : null; };

const uiFiles = () => { const out = []; const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (p.endsWith('.js')) out.push(p); } }; walk(UI); return out; };

/** JavaScript with comments and the inside of strings blanked, same offsets. Templates and regular expressions count as strings. */
export function lexJs(s) {
  const out = s.split(''), blank = (a, b) => { for (let i = a; i < b; i++) if (out[i] !== '\n') out[i] = ' '; };
  const tmpl = []; let last = '';
  for (let i = 0; i < s.length;) {
    const c = s[i];
    if (s.startsWith('//', i)) { let e = s.indexOf('\n', i); if (e < 0) e = s.length; blank(i, e); i = e; continue; }
    if (s.startsWith('/*', i)) { const e = s.indexOf('*/', i + 2) + 2; blank(i, e); i = e; continue; }
    if (c === "'" || c === '"') { let e = i + 1; while (s[e] !== c && s[e] !== '\n' && e < s.length) e += s[e] === '\\' ? 2 : 1; blank(i + 1, e); i = e + 1; last = c; continue; }
    if (c === '`' || (c === '}' && tmpl.at(-1) === 0)) {
      if (c === '}') tmpl.pop();
      let e = i + 1; while (e < s.length && s[e] !== '`' && !s.startsWith('${', e)) e += s[e] === '\\' ? 2 : 1;
      blank(c === '}' ? i : i + 1, e); if (s[e] === '`') i = e + 1; else { blank(e, e + 2); tmpl.push(0); i = e + 2; } last = '`'; continue;
    }
    if (c === '/' && (/[=(,:?&|!{};[\n>]/.test(last || '\n') || /\b(return|typeof|case)\s*$/.test(s.slice(Math.max(0, i - 10), i)))) { let e = i + 1, k = false; while (e < s.length && s[e] !== '\n' && (k || s[e] !== '/')) { if (s[e] === '[') k = true; else if (s[e] === ']') k = false; e += s[e] === '\\' ? 2 : 1; } blank(i + 1, e); i = e + 1; last = '/'; continue; }
    if (tmpl.length) { if (c === '{') tmpl[tmpl.length - 1]++; else if (c === '}') tmpl[tmpl.length - 1]--; }
    if (!/\s/.test(c)) last = c;
    i++;
  }
  return out.join('');
}

const jsPieces = (code, bare) => { const o = []; let d = 0, f = 0; for (let i = 0; i <= bare.length; i++) { const c = bare[i]; if (c === undefined || (c === ',' && !d)) { if (code.slice(f, i).trim()) o.push([code.slice(f, i).trim(), bare.slice(f, i).trim()]); f = i + 1; } else if ('([{'.includes(c)) d++; else if (')]}'.includes(c)) d--; } return o; };

/** Every function of `api`: `{ fn, params, cmd, keys: [{ key, value }], spreads }`. */
export function readApi(src) {
  const bare = lexJs(src), list = [];
  for (const m of src.matchAll(/\bcall\(\s*'([a-z0-9_]+)'/g)) {
    if (bare[m.index] === ' ') continue;
    const o = m.index + 4, e = closing(bare, o), [, a] = jsPieces(src.slice(o + 1, e), bare.slice(o + 1, e));
    const from = src.lastIndexOf('\n', m.index) + 1, h = /^ {2}(\w+): (?:async )?\((.*?)\) =>/.exec(src.slice(from, m.index)) || /^ {2}(\w+): (?:async )?()\(\) =>/.exec(src.slice(from, m.index));
    const it = { cmd: m[1], fn: h?.[1], params: [], keys: [], spreads: [] };
    if (h) it.params = jsPieces(h[2], lexJs(h[2])).map(([p]) => { const [n, d] = p.split(/\s*=\s*(.*)/s); return { name: n, optional: d !== undefined }; });
    if (a) for (const [c] of jsPieces(a[0].slice(1, -1), a[1].slice(1, -1))) {
      if (c.startsWith('...')) { it.spreads.push(c.slice(3)); if (c.startsWith('...zoneArgs')) it.keys.push({ key: 'tzOffsetMin', value: '0' }, { key: 'zones', value: '[]' }); continue; }
      const k = /^(\w+)\s*(?::\s*([\s\S]+))?$/.exec(c); it.keys.push({ key: k[1], value: k[2] || k[1] });
    }
    list.push(it);
  }
  return list;
}

const problems = [], once = new Set();
/** `tail` says under which address it was seen; the same thing under another one is not told again. */
const say = (where, what, tail = '') => { const line = `${where}: ${what}`, key = line.replace(/[\d.]+ here$/, ''); if (!ALLOWED.some((a) => a.at.test(line) && (a.used = true)) && !once.has(key)) { once.add(key); problems.push(line + tail); } };

const rust = readRust(ROOT), api = readApi(readFileSync(join(UI, 'api.js'), 'utf8')), isOption = (t) => split(t).head === 'Option';
const code = uiFiles().map((p) => { const src = readFileSync(p, 'utf8'); return { rel: relative(UI, p).split(sep).join('/'), src, bare: lexJs(src) }; }), pages = code.filter((f) => !/^mock/.test(f.rel));

// 1. what the page sends
for (const a of api) {
  const c = rust.commands.get(a.cmd);
  if (!c || !rust.handled.has(a.cmd)) { say(`api.${a.fn}`, `${a.cmd} is not in generate_handler!`); continue; }
  for (const k of a.keys) if (!c.args.some((x) => x.name === k.key)) say(`api.${a.fn}`, `${a.cmd} takes no "${k.key}" (${c.args.map((x) => x.name).join(', ')})`);
  for (const x of c.args) {
    const k = a.keys.find((y) => y.key === x.name);
    if (!k) { if (!isOption(x.type)) say(`api.${a.fn}`, `${a.cmd} needs "${x.name}" (${x.type})`); continue; }
    if (isOption(x.type) || /^(serde_json::)?Value$/.test(x.type)) continue;
    if (/(\|\||\?\?|:)\s*null\s*$|^null$/.test(k.value)) say(`api.${a.fn}`, `sends null as "${x.name}", ${a.cmd} wants ${x.type}`);
    // a parameter handed on as it came: every caller has to give it
    const i = a.params.findIndex((p) => p.name === k.value); if (i < 0 || a.params[i].optional) continue;
    for (const f of pages) for (const m of f.src.matchAll(new RegExp(`\\bapi\\.${a.fn}\\(`, 'g'))) {
      if (f.bare[m.index] === ' ') continue;
      const o = m.index + m[0].length - 1, e = closing(f.bare, o), given = jsPieces(f.src.slice(o + 1, e), f.bare.slice(o + 1, e)), at = `${f.rel}:${f.src.slice(0, m.index).split('\n').length}`;
      if (given.some((g) => g[0].startsWith('...'))) continue;
      if (!given[i]) say(at, `api.${a.fn} without "${x.name}": ${a.cmd} wants ${x.type}`);
      else if (/(\|\||\?\?|:)\s*(null|undefined)\s*$|^(null|undefined)$/.test(given[i][0])) say(at, `api.${a.fn} may give null as "${x.name}": ${a.cmd} wants ${x.type}`);
    }
  }
  for (const s of a.spreads) if (/^\w+$/.test(s)) for (const f of pages) for (const m of f.src.matchAll(new RegExp(`\\bapi\\.${a.fn}\\(\\{`, 'g'))) {
    const o = m.index + m[0].length - 1, e = closing(f.bare, o);
    for (const [p] of jsPieces(f.src.slice(o + 1, e), f.bare.slice(o + 1, e))) { const k = /^(\w+)/.exec(p); if (k && !c.args.some((x) => x.name === k[1])) say(`${f.rel}:${f.src.slice(0, m.index).split('\n').length}`, `${a.cmd} takes no "${k[1]}"`); }
  }
}
for (const c of rust.handled) if (!api.some((a) => a.cmd === c) && !RAW.includes(c)) say('main.rs', `${c}: nobody calls it`);

// 2. events: who sends, who listens
const sent = new Map();
for (const f of rust.files.filter((x) => x.crate === 'hex_app')) for (const m of f.bare.matchAll(/(?:\.emit(?:_to|_str)?|Emitter::emit)\(/g)) {
  const o = m.index + m[0].length - 1, e = closing(f.bare, o), p = pieces(f.code.slice(o + 1, e), f.bare.slice(o + 1, e)).map((x) => x[0].trim());
  const n = p[/_to\($/.test(m[0]) || /Emitter::emit\($/.test(m[0]) ? 1 : 0], lit = /^"([^"]+)"$/.exec(n); if (!n || p.length < 2) continue;
  let name = lit?.[1];
  if (!name) { const parts = n.split('::'), last = parts.at(-1), via = f.uses.get(last), mod = parts.length > 1 ? parts.slice(0, -1).filter((x) => x !== 'crate') : via?.slice(1, -1);
    name = (mod ? null : f.consts.get(last)) || rust.files.find((g) => g.crate === 'hex_app' && g.consts.has(last) && (!mod || g.mod.join('/').endsWith(mod.join('/'))))?.consts.get(last) || rust.files.find((g) => g.consts.has(last))?.consts.get(last); }
  if (!name) { if (!/^(event|name)$/.test(n)) say(f.rel, `an event whose name could not be read: ${n}`); continue; }
  sent.set(name, f.rel);
  const j = /json!\s*\(\s*\{([\s\S]*)\}\s*\)$/.exec(p.at(-1)), ty = EVENTS[name];
  if (!ty) say(f.rel, `sends "${name}", which tools/contract/known.mjs does not describe`);
  else if (j && Array.isArray(ty)) for (const [x] of pieces(j[1], lex(j[1]).bare)) { const k = /^\s*"(\w+)"/.exec(x)?.[1]; if (k && !ty.some((t) => k in t)) say(f.rel, `"${name}" carries "${k}", which tools/contract/known.mjs does not know`); }
}
const heard = new Map();
for (const f of pages) {
  for (const m of f.src.matchAll(/(?:\.listen|onBackendEvent)\('([a-z-]+)'(?=,)/g)) heard.set(m[1], f.rel);
  for (const m of f.src.matchAll(/onPhone\('([a-z]+)'/g)) heard.set('phone-' + m[1], f.rel);
}
for (const [n, f] of heard) if (!sent.has(n)) say(f, `listens to "${n}", which nobody sends`);
for (const [n, f] of sent) if (!heard.has(n)) say(f, `sends "${n}", which no page listens to`);
for (const n of Object.keys(EVENTS)) if (!sent.has(n)) say('known.mjs', `describes "${n}", which nobody sends`);

// 3. what the mocks answer
const mockText = code.filter((f) => /^mock/.test(f.rel)), emitted = new Set();
for (const f of mockText) for (const m of f.src.matchAll(/\bemit\??\.?\(\s*'([a-z-]+)'/g)) { emitted.add(m[1]); if (!sent.has(m[1])) say(f.rel, `sends "${m[1]}", which Rust never does`); }
const calls = [];
for (const n of inOrder(api.map((a) => a.cmd).filter((n, i, all) => rust.commands.has(n) && all.indexOf(n) === i))) { const c = rust.commands.get(n); for (const args of samples(c, rust)) calls.push({ cmd: n, args }); }
const plan = { calls: arg('cmd') ? calls.filter((c) => c.cmd === arg('cmd')) : calls, events: [...emitted] };
const one = arg('hash');
let hashes = typeof one === 'string' ? [one] : HASHES;
if (arg('sweep')) {
  const flags = new Set();
  for (const f of mockText) {
    for (const m of f.src.matchAll(/(?:includes|flag|on|has)\('&?([\w=]+)'\)/g)) flags.add(m[1]);
    for (const m of f.src.matchAll(/\[&#\]([\w=]+)/g)) flags.add(m[1].endsWith('=') ? m[1] + '1' : m[1]);
  }
  hashes = [...HASHES, ...flags]; console.log(`${flags.size} switches`);
}
/** null, missing or left out: the same to a page, unless it looks for one of them by name. */
const strict = new Map(), minds = (k) => { if (!strict.has(k)) strict.set(k, pages.find((f) => new RegExp(`\\.${k}\\s*[!=]==\\s*(null|undefined)\\b|'${k}' in |[{,]\\s*${k}(: \\w+)? = `).test(f.src))?.rel || ''); return strict.get(k); };
const tell = (where, d, tail) => { if (!d.soft) return say(where, d.path + ' ' + d.what, tail); const by = minds(d.path.split('.').pop().replace(/[^\w].*/, '')); if (by) say(where, `${d.path} ${d.what}, and ${by} tells them apart`, tail); };
const refused = new Map(), answered = new Set(), errors = new Map(), base = lex(rust.files.map((f) => f.code).join('\n')).code;
function judge(h, { answers, events }) {
  const tail = h ? ` (#${h})` : '';
  for (const a of answers) {
    const c = rust.commands.get(a.cmd);
    if ('error' in a) { refused.set(a.cmd, JSON.stringify(a.error)?.slice(0, 120)); if (typeof a.error === 'string') { if (!errors.has(a.error)) errors.set(a.error, a.cmd); } if (/^JS: /.test(a.error)) say(`mock ${a.cmd}`, `${JSON.stringify(a.args)} ${a.error}`); if (arg('cmd')) console.log(h, a.args, a.error); continue; }
    answered.add(a.cmd);
    if (arg('cmd')) console.log(h, a.args, JSON.stringify(a.value, null, 1).slice(0, 4000));
    if (/ipc::Response$/.test(split(c.returns).args[0] || '')) check(rust, a.value, 'hex_core::LibraryPayload', c.file).forEach((d) => tell(`mock ${a.cmd}`, d, tail));
    else check(rust, a.value, c.returns, c.file).forEach((d) => tell(`mock ${a.cmd}`, d, tail));
  }
  for (const e of events) {
    const ty = EVENTS[e.name]; if (!ty) continue;
    if (!e.envelope) say('mock event', `${e.name} is sent bare, not as { payload }`);
    if (typeof ty === 'string') check(rust, e.payload, ty, rust.files.find((f) => f.rel === 'crates/hex-app/src/main.rs')).forEach((d) => tell(`mock event ${e.name}`, d, tail));
    else { const keys = Object.keys(e.payload || {}); if (!ty.some((t) => keys.every((k) => k in t && t[k].includes(e.payload[k] === null ? 'null' : Array.isArray(e.payload[k]) ? 'array' : typeof e.payload[k])) && Object.keys(t).every((k) => k in e.payload || t[k].includes('missing')))) say(`mock event ${e.name}`, `${JSON.stringify(e.payload)} is none of the forms Rust sends`, tail); }
  }
}
// several addresses at once, told in their order: the same words every time
const queue = [...hashes.keys()], got = new Map(); let next = 0;
await Promise.all(Array.from({ length: Math.min(queue.length, Math.max(2, Math.min(6, os.availableParallelism() >> 1))) }, async () => {
  for (let i; (i = queue.shift()) !== undefined;) { got.set(i, await ask(ROOT, hashes[i], plan)); for (; got.has(next); next++) { judge(hashes[next], got.get(next)); got.delete(next); } }
}));
// 4. a code the page looks up by name needs its sentence: t('sync.e.' + (ERRORS.includes(k) ? k : 'failed'))
const texts = pages.filter((f) => /^js\/i18n\w*\.js$/.test(f.rel)).map((f) => f.src).join('\n');
for (const f of pages) for (const m of f.src.matchAll(/\bt\('([\w.]+\.)' \+ \(([A-Z]+)\.includes\(/g)) {
  const list = new RegExp(`const ${m[2]} = \\[([^\\]]*)\\]`).exec(f.src);
  for (const [, k] of list?.[1].matchAll(/'([\w-]+)'/g) || []) if (!texts.includes(`'${m[1]}${k}'`)) say(f.rel, `knows the code "${k}" and has no text "${m[1]}${k}"`);
}

if (!arg('cmd') && !one) {
  for (const c of new Set(calls.map((x) => x.cmd))) if (!answered.has(c) && !/^\(\)$/.test(rust.commands.get(c).returns.replace(/^\w*Result<(.*?)(,.*)?>$/, '$1'))) say(`mock ${c}`, `never answered: give it better arguments in tools/contract/known.mjs (${refused.get(c)})`);
  for (const [e, c] of errors) if (!/^(JS: |HUNG|mock: failed)/.test(e) && !base.includes(e)) say(`mock ${c}`, `throws "${e}", which Rust never says`);
  for (const a of ALLOWED) if (!a.used) problems.push(`known.mjs: the exception ${a.at} is not needed any more`);
}
if (problems.length) { console.error(problems.sort().join('\n')); console.error(`${problems.length} differences`); process.exitCode = 1; }
else console.log(`contract: ${rust.handled.size} commands, ${sent.size} events, ${calls.length} answers of the mock hold`);
