// Is this JSON what serde writes for that Rust type (`out`), or something serde would read as it (`in`)? Answers with the differences.
import { find, split } from './rust.mjs';

const INT = /^(u|i)(8|16|32|64|128|size)$/;
const kind = (v) => (v === null ? 'null' : Array.isArray(v) ? 'array' : typeof v);
const show = (v) => { const s = JSON.stringify(v); return s && s.length > 60 ? s.slice(0, 57) + '...' : s; };

export function check(rust, value, type, file, way = 'out', path = '', out = [], bound = new Map()) {
  const bad = (what) => { out.push({ path: path || '.', what }); return out; };
  const go = (v, t, p, f = file, b = bound) => check(rust, v, t, f, way, path + p, out, b);
  const { head, args } = split(type), short = head.split('::').at(-1);
  if (bound.has(head)) { const b = bound.get(head); return check(rust, value, b.type, b.file, way, path, out, b.bound); }
  switch (short) {
    case '()': if (!args.length) return value == null ? out : bad(`nothing in Rust, ${show(value)} here`);
      if (!Array.isArray(value) || value.length !== args.length) return bad(`a tuple of ${args.length} in Rust, ${show(value)} here`);
      args.forEach((a, i) => go(value[i], a, `[${i}]`)); return out;
    case 'Option': return value == null ? out : go(value, args[0], '');
    case 'Box': case 'Arc': case 'Rc': case 'Cow': return go(value, args[0], '');
    case 'Result': case 'CmdResult': return go(value, args[0], '');
    case 'Vec': case 'HashSet': case 'BTreeSet': case 'VecDeque': case 'IndexSet':
      if (!Array.isArray(value)) return bad(`a list in Rust, ${show(value)} here`);
      value.slice(0, 200).forEach((v) => go(v, args[0], '[]')); return out;
    case 'HashMap': case 'BTreeMap': case 'IndexMap':
      if (kind(value) !== 'object') return bad(`a map in Rust, ${show(value)} here`);
      Object.values(value).slice(0, 200).forEach((v) => go(v, args[1], '{}')); return out;
    case 'String': case 'str': case 'PathBuf': case 'Path': case 'char': return typeof value === 'string' ? out : bad(`text in Rust, ${show(value)} here`);
    case 'bool': return typeof value === 'boolean' ? out : bad(`true or false in Rust, ${show(value)} here`);
    case 'f32': case 'f64': return typeof value === 'number' || (way === 'out' && value === null) ? out : bad(`a number in Rust, ${show(value)} here`);
    case 'Value': return out;
    case 'Map': return kind(value) === 'object' ? out : bad(`an object in Rust, ${show(value)} here`);
    default:
  }
  if (INT.test(short)) {
    if (typeof value !== 'number') return bad(`a number in Rust, ${show(value)} here`);
    if (!Number.isInteger(value)) return bad(`a whole number (${short}) in Rust, ${show(value)} here`);
    const [, sign, bits] = INT.exec(short);
    if (sign === 'u' && value < 0) return bad(`${short} in Rust, ${value} here`);
    if (+bits <= 32 && Math.abs(value) >= 2 ** (+bits - (sign === 'i' ? 1 : 0))) return bad(`${short} in Rust, ${value} does not fit`);
    if (!Number.isSafeInteger(value)) return bad(`${value} loses digits in JavaScript`);
    return out;
  }
  const t = find(rust, head, file), b = new Map(t.generics.map((g, i) => [g, { type: args[i], file, bound }]));
  if (t.file.own?.has(t.name)) return out;   // writes itself
  if (t.kind === 'alias') return go(value, t.type, '', t.file, b);
  if (t.serde.transparent || t.kind === 'tuple') { if (t.kind === 'struct') return go(value, t.fields[0].type, '', t.file, b); if (t.types.length === 1) return go(value, t.types[0], '', t.file, b); return go(value, `(${t.types.join(', ')})`, '', t.file, b); }
  if (t.kind === 'unit') return value === null ? out : bad(`null in Rust, ${show(value)} here`);
  if (t.kind === 'struct') return object(value, t.fields, t, b, []);
  return choice(value, t, b);

  function fields(list, f, b2) {   // with the flattened ones among them; `loose`: a map or a free value takes the rest
    const all = []; let loose = false;
    for (const x of list) {
      if (way === 'out' ? x.skip : x.noRead) continue;
      if (!x.flatten) { all.push({ ...x, file: f, bound: b2 }); continue; }
      let ty = x.type, opt = false; const s = split(ty); if (s.head === 'Option') { opt = true; ty = s.args[0]; }
      const h = split(ty).head.split('::').at(-1);
      if (/^(Value|Map|HashMap|BTreeMap)$/.test(h)) { loose = true; continue; }
      const inner = find(rust, split(ty).head, f);
      if (inner.kind !== 'struct') { loose = true; continue; }
      const r = fields(inner.fields, inner.file, new Map()); loose ||= r.loose;
      for (const y of r.all) all.push(opt || x.hasDefault ? { ...y, skipIf: true, hasDefault: true } : y);
      if (inner.serde.default) for (const y of all) y.hasDefault = true;
    }
    return { all, loose };
  }
  function object(v, list, owner, b2, also) {
    if (kind(v) !== 'object') return bad(`${owner.name} (an object) in Rust, ${show(v)} here`);
    const { all, loose } = fields(list, owner.file, b2), names = new Set(all.flatMap((x) => [x.name, x.alias]).concat(also));
    if (!loose) for (const k of Object.keys(v)) if (!names.has(k)) out.push({ path: `${path}.${k}`, what: `${owner.name} has no such field`, extra: true });
    for (const x of all) {
      const has = x.name in v || (x.alias && x.alias in v), y = x.name in v ? v[x.name] : v[x.alias], opt = split(x.type).head === 'Option', p = `.${x.name}`;
      if (!has) { if (way === 'out' ? !x.skipIf : !(x.hasDefault || owner.serde.default || opt)) out.push({ path: path + p, what: `missing: ${owner.name} always has it${opt ? ' (or null)' : ''}`, missing: true, soft: way === 'out' && opt }); continue; }
      if (way === 'out' && y === null && x.skipIf && opt) { out.push({ path: path + p, what: `null here, left out in Rust (${owner.name})`, soft: true }); continue; }
      if (way === 'out' ? x.any : x.readAny) continue;
      check(rust, y, x.type, x.file, way, path + p, out, x.bound);
    }
    return out;
  }
  function choice(v, e, b2) {
    const live = e.variants.filter((x) => !x.skip), s = e.serde;
    if (s.untagged) { const tries = live.map((x) => inside(v, x, [], [])); return tries.some((r) => !r.length) ? out : bad(`none of the forms of ${e.name}: ${show(v)}`); }
    let tag = v, body, also = [];
    if (s.tag) {
      if (kind(v) !== 'object') return bad(`${e.name} (an object with ${s.tag}) in Rust, ${show(v)} here`);
      tag = v[s.tag]; also = [s.tag]; body = s.content ? v[s.content] : v;
    } else if (kind(v) === 'object') { const k = Object.keys(v); if (k.length !== 1) return bad(`one form of ${e.name} in Rust, ${show(v)} here`); [tag] = k; body = v[tag]; }
    const x = live.find((y) => y.name === tag || (way === 'in' && y.alias === tag));
    if (!x) return way === 'in' && live.some((y) => y.other) ? out : bad(`${show(tag)} is not in ${e.name} (${live.map((y) => y.name).join(', ')})`);
    if (x.fields || x.types) { if (body === undefined) return bad(`${e.name}.${x.rust} carries more than a name`); out.push(...inside(body, x, s.content ? [] : also, [], s.tag && !s.content ? '' : '.' + (s.content || x.name))); }
    else if (!s.tag && kind(v) === 'object') bad(`${e.name}.${x.rust} is only a name in Rust, ${show(v)} here`);
    return out;
    function inside(val, x2, more, into, sub = '') {
      if (x2.fields) { const keep = [out.length, path]; path += sub; object(val, x2.fields, { name: `${e.name}.${x2.rust}`, serde: {}, file: e.file }, b2, more); path = keep[1]; into.push(...out.splice(keep[0])); return into; }
      if (!x2.types) return val === null ? into : [{ path, what: 'null expected' }];
      const r = check(rust, val, x2.types.length === 1 ? x2.types[0] : `(${x2.types.join(', ')})`, e.file, way, path + sub, into, b2);
      return more.length ? r.filter((d) => !(d.extra && more.some((k) => d.path.endsWith('.' + k)))) : r;
    }
  }
}
