// Reads the Rust side of the contract: every `#[tauri::command]`, and the types it takes and gives as serde writes them.
// Not a Rust parser: it knows the shapes this repository uses, and says so (a throw) when it meets something it cannot place.
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';

/** Comments become blanks; `bare` has the inside of strings blanked as well, for counting brackets. Same length, same offsets. */
export function lex(src) {
  const s = src.replace(/\r/g, ' ');
  const code = s.split(''), bare = s.split('');
  const blank = (a, from, to) => { for (let i = from; i < to; i++) if (a[i] !== '\n') a[i] = ' '; };
  for (let i = 0; i < s.length;) {
    if (s.startsWith('//', i)) { let e = s.indexOf('\n', i); if (e < 0) e = s.length; blank(code, i, e); blank(bare, i, e); i = e; continue; }
    if (s.startsWith('/*', i)) { let d = 1, e = i + 2; while (d && e < s.length) { if (s.startsWith('/*', e)) { d++; e += 2; } else if (s.startsWith('*/', e)) { d--; e += 2; } else e++; } blank(code, i, e); blank(bare, i, e); i = e; continue; }
    const raw = /^b?r(#*)"/.exec(s.slice(i, i + 12));
    if (raw && !/\w/.test(s[i - 1] || '')) { const e = s.indexOf('"' + raw[1], i + raw[0].length); blank(bare, i + raw[0].length, e); i = e + 1 + raw[1].length; continue; }
    if (s[i] === '"') { let e = i + 1; while (e < s.length && s[e] !== '"') e += s[e] === '\\' ? 2 : 1; blank(bare, i + 1, e); i = e + 1; continue; }
    if (s[i] === "'") { const c = /^'(\\(u\{[^}]*\}|x..|.)|[^\\'])'/u.exec(s.slice(i, i + 14)); if (c) { blank(bare, i + 1, i + c[0].length - 1); i += c[0].length; continue; } }
    i++;
  }
  return { code: code.join(''), bare: bare.join('') };
}

const CLOSE = { '(': ')', '[': ']', '{': '}' };
/** The offset of the bracket that closes the one at `at`. */
export function closing(bare, at) {
  const o = bare[at], c = CLOSE[o];
  for (let i = at, d = 0; i < bare.length; i++) { if (bare[i] === o) d++; else if (bare[i] === c && --d === 0) return i; }
  throw new Error('no closing ' + c);
}
/** `a, b<c, d>, e` in three pieces, cut at the commas outside of every bracket. */
export function pieces(code, bare) {
  const out = []; let d = 0, from = 0;
  for (let i = 0; i <= bare.length; i++) {
    const c = bare[i];
    if (c === undefined || (c === ',' && d === 0)) { if (code.slice(from, i).trim()) out.push([code.slice(from, i), bare.slice(from, i)]); from = i + 1; }
    else if ('([{'.includes(c) || (c === '<')) d++;
    else if (')]}'.includes(c) || (c === '>' && bare[i - 1] !== '-' && bare[i - 1] !== '=')) d--;
  }
  return out;
}

/** A name as `rename_all` writes it. `field`: snake_case in the source, otherwise a variant in PascalCase. */
export function renamed(name, rule, field) {
  if (!rule) return name;
  const pascal = field ? name.split('_').map((w) => w[0]?.toUpperCase() + w.slice(1)).join('').replace(/undefined/g, '') : name;
  const snake = field ? name : name.replace(/(?!^)([A-Z])/g, '_$1').toLowerCase();
  switch (rule) {
    case 'camelCase': return pascal[0].toLowerCase() + pascal.slice(1);
    case 'PascalCase': return pascal;
    case 'lowercase': return field ? name : name.toLowerCase();
    case 'UPPERCASE': return name.toUpperCase();
    case 'snake_case': return snake;
    case 'SCREAMING_SNAKE_CASE': return snake.toUpperCase();
    case 'kebab-case': return snake.replace(/_/g, '-');
    default: throw new Error('rename_all = ' + rule);
  }
}

/** The attributes in front of an item, and what is left. */
function attributes(code, bare) {
  let i = 0; const list = [];
  for (;;) {
    while (/\s/.test(bare[i] || '')) i++;
    if (bare[i] !== '#') break;
    const o = bare.indexOf('[', i), c = closing(bare, o);
    list.push(code.slice(o + 1, c).trim()); i = c + 1;
  }
  return { list, code: code.slice(i), bare: bare.slice(i) };
}
/** What serde was told: `{ rename_all: 'camelCase', default: true, ... }`. */
function serdeOf(list) {
  const o = {};
  for (const a of list) {
    const m = /^serde\s*\(([\s\S]*)\)$/.exec(a); if (!m) continue;
    for (const p of m[1].matchAll(/(\w+)\s*(?:=\s*"([^"]*)"|\(([^)]*)\))?/g)) {
      if (p[3]) { const s = /serialize\s*=\s*"([^"]*)"/.exec(p[3]); o[p[1]] = s ? s[1] : true; } else o[p[1]] = p[2] ?? true;
    }
  }
  return o;
}

function fieldsOf(code, bare, rule) {
  return pieces(code, bare).map(([c, b]) => {
    const a = attributes(c, b), m = /^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:r#)?(\w+)\s*:\s*([\s\S]+?)\s*$/.exec(a.code);
    if (!m) throw new Error('field: ' + a.code.trim().slice(0, 80));
    const s = serdeOf(a.list);
    return { name: s.rename || renamed(m[1], rule, true), type: m[2].replace(/\s+/g, ' '), skip: !!(s.skip || s.skip_serializing), skipIf: !!s.skip_serializing_if, noRead: !!(s.skip || s.skip_deserializing), hasDefault: !!s.default,
      alias: s.alias, flatten: !!s.flatten, any: !!(s.with || s.serialize_with), readAny: !!(s.with || s.deserialize_with) };
  });
}

/** Everything the tool wants to know of one source file. */
export function readFile(file, root) {
  let { code, bare } = lex(readFileSync(file, 'utf8'));
  // the tests of a file have types of their own
  for (let m; (m = /#\[cfg\((?:all\()?test\b[^\]]*\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{/.exec(bare));) { const e = closing(bare, m.index + m[0].length - 1) + 1; const w = ' '.repeat(e - m.index); code = code.slice(0, m.index) + w + code.slice(e); bare = bare.slice(0, m.index) + w + bare.slice(e); }
  const rel = relative(root, file).split(sep).join('/'), crate = rel.split('/')[1].replace(/-/g, '_');
  const mod = rel.split('/').slice(3).join('/').replace(/\.rs$/, '').replace(/\/?mod$/, '').split('/').filter((x) => x && x !== 'lib' && x !== 'main');
  const f = { rel, crate, mod, code, bare, types: new Map(), uses: new Map(), commands: [], consts: new Map() };

  for (const m of bare.matchAll(/((?:#\[[^\n]*\]\s*)*)(?:pub(?:\s*\([^)]*\))?\s+)?(struct|enum|type)\s+(\w+)\s*(<[^>{(;=]*>)?\s*(?=[{(;=])/g)) {
    const at = m.index + m[0].length, at0 = m.index, attrs = attributes(code.slice(at0, at0 + m[1].length), bare.slice(at0, at0 + m[1].length)).list, serde = serdeOf(attrs);
    const generics = (m[4] || '').replace(/[<>]/g, '').split(',').map((x) => x.trim().split(':')[0]).filter((x) => x && !x.startsWith("'"));
    const t = { name: m[3], file: f, serde, generics, writes: attrs.some((a) => /^derive\(/.test(a) && /\bSerialize\b/.test(a)) };
    if (m[2] === 'type') Object.assign(t, { kind: 'alias', type: code.slice(at + 1, bare.indexOf(';', at)).trim() });
    else if (m[2] === 'struct') {
      if (bare[at] === ';') t.kind = 'unit';
      else {
        const e = closing(bare, at), c = code.slice(at + 1, e), b = bare.slice(at + 1, e);
        try { if (bare[at] === '{') Object.assign(t, { kind: 'struct', fields: fieldsOf(c, b, serde.rename_all) }); else Object.assign(t, { kind: 'tuple', types: pieces(c, b).map(([x, y]) => attributes(x, y).code.replace(/^\s*pub(\s*\([^)]*\))?\s+/, '').trim()) }); }
        catch (x) { if (t.writes) throw new Error(rel + ' ' + t.name + ': ' + x.message, { cause: x }); continue; }
      }
    } else {
      const e = closing(bare, at);
      t.kind = 'enum';
      try {
        t.variants = pieces(code.slice(at + 1, e), bare.slice(at + 1, e)).map(([c, b]) => {
          const a = attributes(c, b), s = serdeOf(a.list), v = /^\s*(\w+)\s*([{(]?)/.exec(a.code);
          const out = { name: s.rename || renamed(v[1], serde.rename_all, false), rust: v[1], skip: !!s.skip, alias: s.alias, other: !!s.other };
          if (v[2]) { const o = a.bare.indexOf(v[2]), q = closing(a.bare, o), ic = a.code.slice(o + 1, q), ib = a.bare.slice(o + 1, q); if (v[2] === '{') out.fields = fieldsOf(ic, ib, s.rename_all || serde.rename_all_fields); else out.types = pieces(ic, ib).map(([x, y]) => attributes(x, y).code.trim()); }
          return out;
        });
      } catch (x) { if (t.writes) throw new Error(rel + ' ' + t.name + ': ' + x.message, { cause: x }); continue; }
    }
    if (!f.types.has(t.name) || (t.writes && !f.types.get(t.name).writes)) f.types.set(t.name, t);
  }
  for (const m of bare.matchAll(/impl\s+(?:serde::)?Serialize\s+for\s+(\w+)/g)) (f.own ||= new Set()).add(m[1]);

  // `use a::{b::C, d as E};`
  const spread = (t, pre) => { for (const [p] of pieces(t, t)) { const s = p.trim(), o = s.indexOf('{'); if (o >= 0) spread(s.slice(o + 1, s.lastIndexOf('}')), pre + s.slice(0, o)); else { const [path, as] = (pre + s).split(/\s+as\s+/), parts = path.split('::').map((x) => x.trim()); if (parts.at(-1) === 'self') parts.pop(); f.uses.set((as || parts.at(-1)).trim(), parts); } } };
  for (const m of bare.matchAll(/(?:^|\n)\s*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]+);/g)) spread(m[1].replace(/\s+/g, ' '), '');
  for (const m of code.matchAll(/const\s+(\w+)\s*:\s*&(?:'static\s+)?str\s*=\s*"([^"]*)"/g)) f.consts.set(m[1], m[2]);

  for (const m of bare.matchAll(/#\[tauri::command[^\]]*\]/g)) {
    const fn = /\bfn\s+(\w+)\s*(?:<[^>]*>)?\s*\(/g; fn.lastIndex = m.index; const h = fn.exec(bare); if (!h) continue;
    const o = h.index + h[0].length - 1, e = closing(bare, o), body = bare.indexOf('{', e);
    const args = pieces(code.slice(o + 1, e), bare.slice(o + 1, e)).map(([c, b]) => { const a = attributes(c, b).code, i = a.indexOf(':'); return { rust: a.slice(0, i).trim(), name: renamed(a.slice(0, i).trim(), 'camelCase', true), type: a.slice(i + 1).trim().replace(/\s+/g, ' ') }; })
      .filter((a) => !/^(tauri::)?(AppHandle|WebviewWindow|Window|State\b|ipc::)/.test(a.type));
    f.commands.push({ name: h[1], file: f, args, returns: bare.slice(e + 1, body).replace(/^\s*->\s*/, '').trim() || '()', async: /\basync\s+fn$/.test(bare.slice(m.index, h.index + 2).trim()), line: bare.slice(0, h.index).split('\n').length });
  }
  return f;
}

export function readRust(root) {
  const files = [];
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else if (e.name.endsWith('.rs')) files.push(readFile(p, root)); } };
  for (const c of readdirSync(join(root, 'crates'))) if (!/^hex-(e2e|perf|mcp-dev|addon-cli|setup)$/.test(c)) try { walk(join(root, 'crates', c, 'src')); } catch (e) { if (e.code !== 'ENOENT') throw e; }
  const byName = new Map(), commands = new Map();
  for (const f of files) { for (const t of f.types.values()) byName.set(t.name, [...(byName.get(t.name) || []), t]); if (f.crate === 'hex_app') for (const c of f.commands) commands.set(c.name, c); }
  const main = files.find((f) => f.rel === 'crates/hex-app/src/main.rs'), at = main.bare.indexOf('generate_handler![');
  const list = main.bare.slice(at + 18, closing(main.bare, at + 17)).split(',').map((x) => x.trim().split('::').pop()).filter((x) => /^\w+$/.test(x));
  return { files, byName, commands, handled: new Set(list) };
}

/** The type a path names, seen from `file`. */
export function find(rust, path, file, depth = 0) {
  const parts = path.split('::'), name = parts.at(-1), all = rust.byName.get(name) || [];
  if (parts.length === 1) {
    if (file.types.has(name)) return file.types.get(name);
    const u = file.uses.get(name); if (u && depth < 6 && u.length > 1) return find(rust, u.join('::'), file, depth + 1);
  } else {
    const q = parts.slice(0, -1).map((x) => x.replace(/-/g, '_')), first = file.uses.get(q[0]);
    if (first && depth < 6 && first.length && !(first.length === 1 && first[0] === q[0])) return find(rust, [...first, ...q.slice(1), name].join('::'), file, depth + 1);
    let where = q, crate = file.crate;
    if (/^hex_/.test(q[0])) { crate = q[0]; where = q.slice(1); } else if (q[0] === 'crate') where = q.slice(1);
    else if (q[0] === 'super') { let m = file.mod; while (where[0] === 'super') { m = m.slice(0, -1); where = where.slice(1); } where = [...m, ...where]; } else if (q[0] === 'self') where = [...file.mod, ...q.slice(1)];
    const inCrate = all.filter((t) => t.file.crate === crate), exact = inCrate.filter((t) => t.file.mod.join('/').endsWith(where.join('/')) && (where.length || t.file.mod.length === 0));
    if (exact.length === 1) return exact[0];
    const near = inCrate.filter((t) => t.file.mod.join('/').startsWith(where.join('/')));   // given out again by a parent module
    if (near.length === 1) return near[0];
    const w = near.filter((t) => t.writes); if (w.length === 1) return w[0];
    const home = rust.files.find((f) => f.crate === crate && f.mod.join('/') === where.join('/')), again = home?.uses.get(name);
    if (again && depth < 6) return find(rust, again.join('::'), home, depth + 1);
    if (inCrate.length === 1) return inCrate[0];
    throw new Error(`${path} in ${file.rel}: ${all.map((t) => t.file.rel).join(', ') || 'not found'}`);
  }
  const same = all.filter((t) => t.file.crate === file.crate);
  if (same.length === 1) return same[0];
  if (all.length === 1) return all[0];
  throw new Error(`${path} in ${file.rel}: ${all.map((t) => t.file.rel).join(', ') || 'not found'}`);
}

/** `Option<Vec<T>>` as { head: 'Option', args: ['Vec<T>'] }. */
export function split(type) {
  let t = type.trim().replace(/^&\s*('\w+\s+)?(mut\s+)?/, '').replace(/^dyn\s+/, '').trim();
  if (t.startsWith('(')) return { head: '()', args: pieces(t.slice(1, -1), t.slice(1, -1)).map((x) => x[0].trim()) };
  if (t.startsWith('[')) { const i = t.slice(1, -1).split(';'); return { head: 'Vec', args: [i[0].trim()] }; }
  const o = t.indexOf('<'); if (o < 0) return { head: t, args: [] };
  const inner = t.slice(o + 1, t.lastIndexOf('>'));
  return { head: t.slice(0, o).trim(), args: pieces(inner, inner).map((x) => x[0].trim()).filter((x) => !/^'\w+$/.test(x)) };
}
