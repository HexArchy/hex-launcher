// The schema that editors use (sdk/hexaddon.schema.json) says the same as Hex: the manifests of crates/hex-addons/tests/manifests.json are
// judged by both (Hex: src/sync.rs). And the test sandbox asks for the permissions the real gate asks for. Run: npm test.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { GATE, RATES, ROOT, samples } from './helpers/sandbox.mjs';

const read = (f) => fs.readFileSync(path.join(ROOT, f), 'utf8');
const schema = JSON.parse(read('sdk/hexaddon.schema.json'));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const KNOWN = ['$schema', '$ref', 'title', 'description', 'definitions', 'type', 'enum', 'const', 'pattern', 'minLength', 'maxLength', 'minimum', 'maximum', 'items', 'contains', 'minItems', 'maxItems', 'uniqueItems',
  'properties', 'required', 'additionalProperties', 'propertyNames', 'minProperties', 'maxProperties', 'oneOf', 'anyOf', 'allOf', 'not', 'if', 'then'];

/** The part of JSON Schema draft-07 our schema uses. */
function valid(s, v) {
  for (const k of Object.keys(s)) assert.ok(KNOWN.includes(k), 'this test does not know the keyword ' + k);
  if (s.$ref) return valid(schema.definitions[s.$ref.split('/').pop()], v);
  const obj = !!v && typeof v === 'object' && !Array.isArray(v), list = Array.isArray(v), str = typeof v === 'string', num = typeof v === 'number';
  if (s.type && !{ object: obj, array: list, string: str, number: num, integer: Number.isInteger(v), boolean: typeof v === 'boolean' }[s.type]) return false;
  if (s.enum && !s.enum.some((x) => same(x, v))) return false;
  if ('const' in s && !same(s.const, v)) return false;
  if (str && ((s.pattern && !new RegExp(s.pattern, 'u').test(v)) || [...v].length < (s.minLength || 0) || [...v].length > (s.maxLength ?? Infinity))) return false;
  if (num && (v < (s.minimum ?? -Infinity) || v > (s.maximum ?? Infinity))) return false;
  if (list && ((s.items && !v.every((x) => valid(s.items, x))) || (s.contains && !v.some((x) => valid(s.contains, x))) || v.length < (s.minItems || 0) || v.length > (s.maxItems ?? Infinity)
    || (s.uniqueItems && new Set(v.map((x) => JSON.stringify(x))).size !== v.length))) return false;
  if (obj) {
    const keys = Object.keys(v), p = s.properties || {};
    if ((s.required || []).some((k) => !(k in v)) || keys.length < (s.minProperties || 0) || keys.length > (s.maxProperties ?? Infinity)) return false;
    for (const k of keys) {
      if (s.propertyNames && !valid(s.propertyNames, k)) return false;
      if (Object.hasOwn(p, k)) { if (!valid(p[k], v[k])) return false; } else if (s.additionalProperties === false || (s.additionalProperties && !valid(s.additionalProperties, v[k]))) return false;
    }
  }
  if (s.not && valid(s.not, v)) return false;
  if (s.allOf && !s.allOf.every((x) => valid(x, v))) return false;
  if (s.anyOf && !s.anyOf.some((x) => valid(x, v))) return false;
  if (s.oneOf && s.oneOf.filter((x) => valid(x, v)).length !== 1) return false;
  return !(s.if && valid(s.if, v) && !valid(s.then, v));
}

function merge(a, patch) {
  if (!patch || typeof patch !== 'object' || Array.isArray(patch)) return patch;
  const out = a && typeof a === 'object' && !Array.isArray(a) ? { ...a } : {};
  for (const [k, v] of Object.entries(patch)) if (v === null) delete out[k]; else out[k] = merge(out[k], v);
  return out;
}

test('the schema and Hex agree on manifests', () => {
  const c = JSON.parse(read('crates/hex-addons/tests/manifests.json'));
  for (const [why, patch] of c.good) assert.ok(valid(schema, merge(c.base, patch)), 'should pass: ' + why);
  for (const [why, patch] of c.bad) assert.ok(!valid(schema, merge(c.base, patch)), 'should be refused: ' + why);
  for (const [why, patch] of c.hexOnly) assert.ok(valid(schema, merge(c.base, patch)), 'the schema can say it now, move it to "bad": ' + why);
});

test('the manifests of the samples pass the schema', () => {
  for (const s of samples()) assert.ok(valid(schema, s.manifest), s.name);
});

test('the test sandbox has the limits of Hex', () => {
  const line = read('crates/hex-addons/src/ratelimit.rs').match(/RATES: Rates = Rates \{(.*)\};/)[1];
  const theirs = Object.fromEntries([...line.matchAll(/(\w+): \((\d+), ([\d.]+)\)/g)].map((m) => [m[1], [+m[2], +m[3]]]));
  delete theirs.log;
  const { none, ...own } = RATES;
  assert.deepEqual(own, theirs);
  assert.ok(none);
});

test('the test sandbox has the gate of Hex', () => {
  const perms = read('crates/hex-addons/src/perms.rs');
  const names = perms.split('pub const METHODS')[1].split('];')[0].match(/"[a-z0-9A-Z.]+"/g).map((x) => x.slice(1, -1));
  assert.deepEqual(Object.keys(GATE).sort(), names.sort());
  const arms = perms.split('pub fn method_need')[1].split('_ => return None')[0].split('\n').filter((l) => l.includes('=>'));
  const need = { 'Need::One(Permission::Storage)': 'storage', 'Need::One(Permission::Notifications)': 'notifications', 'Need::One(Permission::GamesRead)': 'games.read', 'Need::AnyNet': 'net:', 'Need::Nothing': '' };
  for (const l of arms) for (const m of l.split('=>')[0].match(/"[^"]+"/g)) assert.equal(GATE[m.slice(1, -1)], need[l.split('=>')[1].trim().replace(/,$/, '')], m);
});
