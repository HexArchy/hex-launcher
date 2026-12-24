// The time of day: one look everywhere, as the system wants it.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';

const UI = new URL('../../crates/hex-app/ui/', import.meta.url);
globalThis.document ||= { documentElement: {} };
const i18n = await import(new URL('js/i18n.js', UI)), { clockText, clockOpts, setClock } = await import(new URL('js/util.js', UI));
const at = (h, m) => new Date(2026, 11, 24, h, m), plain = (s) => s.replace(/\s/g, ' ');
const look = async (lang, clock) => { await i18n.loadLang(lang); setClock(clock); return [at(8, 5), at(0, 0), at(21, 40)].map((d) => plain(clockText(d))).join(' '); };

test('the system decides, else its locale, else the language of Hex', async () => {
  const h23 = '08:05 00:00 21:40', h12 = '8:05 AM 12:00 AM 9:40 PM';
  assert.equal(await look('en', 'h23'), h23);
  assert.equal(await look('en', 'h12'), h12);
  assert.equal(await look('en', 'en-DE'), h23, 'English in Germany');
  assert.equal(await look('en', 'en-US'), h12);
  assert.equal(await look('en', ''), h12);
  assert.equal(await look('en', 'not a locale'), h12);
  assert.equal(await look('ru', ''), h23);
  assert.equal(await look('es', ''), h23);
  assert.match(await look('ru', 'h12'), /^8:05 /);
});

test('a date with its time looks like the clock', async () => {
  await i18n.loadLang('en');
  setClock('h23');
  assert.match(at(8, 5).toLocaleString(i18n.locale(), { day: 'numeric', month: 'short', ...clockOpts() }), /08:05$/);
  setClock('h12');
  assert.match(plain(at(8, 5).toLocaleString(i18n.locale(), { day: 'numeric', month: 'short', ...clockOpts() })), / 8:05 AM$/);
});

test('nothing writes a time by itself', () => {
  const dir = fileURLToPath(new URL('js/', UI));
  const own = fs.readdirSync(dir, { recursive: true }).filter((f) => f.endsWith('.js') && f !== 'util.js' && /toLocaleTimeString|timeStyle|\bhour: ?'/.test(fs.readFileSync(dir + f, 'utf8')));
  assert.deepEqual(own, []);
});
