// Hex on the phone: the page's encryption against the recorded greeting the Rust side checks too, its texts, the QR code, and what the
// launcher's page does with a step or a text that comes too late. Run: npm test (node only).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createHash } from 'node:crypto';
import { registerHooks } from 'node:module';

const WEB = '../../crates/hex-phone/web/', UI = '../../crates/hex-app/ui/js/';

test('the page makes the greeting and the message the server knows', async () => {
  const s = await import(WEB + 'secure.js');
  const v = JSON.parse(fs.readFileSync(new URL('../../crates/hex-phone/tests/vectors.json', import.meta.url), 'utf8'));
  const { x25519 } = await import(WEB + 'vendor/noble.js');
  const g = s.greet(x25519.getPublicKey(s.fromHex(v.hostPrivate)), s.PAIR_ID, s.codeKey(v.code), v.text, s.fromHex(v.phonePrivate));
  assert.deepEqual([g.enc, g.sealed, g.device, g.session].map(s.toHex), [v.enc, v.sealed, v.device, v.session]);
  const c = s.channel(g.session, s.fromHex(v.salt), s.fromHex(v.sid));
  assert.equal(s.toHex(c.seal(v.command).body), v.message);
  const next = c.seal(v.command);
  assert.notEqual(s.toHex(next.body), v.message, 'every message has its own number');
  assert.throws(() => next.open(new Uint8Array(40)), 'a made-up answer');
  assert.throws(() => s.greet(new Uint8Array(32), s.PAIR_ID, s.codeKey('A'), ''), 'a host key of small order');
});

test('what people type instead of the code', async () => {
  const { cleanCode } = await import(WEB + 'secure.js');
  assert.equal(cleanCode(' k7m2-xq4d '), 'K7M2XQ4D');
  assert.equal(cleanCode('OIL0 1234'), '01101234');
  assert.equal(cleanCode('oıİ0 1234'), '01101234', 'a Turkish keyboard');
  for (const bad of ['', 'K7M2XQ4', 'K7M2XQ4DD', 'K7M2XQ4U', 'К7М2ХQ4D']) assert.equal(cleanCode(bad), '', bad);
});

test('both languages of the phone page say the same things, and every text it asks for is there', async () => {
  const { ALL, setLang, span } = await import(WEB + 'texts.js');
  assert.deepEqual(Object.keys(ALL.ru), Object.keys(ALL.en));
  for (const l of ['de', 'fr', 'es', 'pt-BR', 'pl', 'tr', 'uk', 'zh-CN', 'ja', 'ko']) assert.deepEqual(Object.keys((await import(WEB + `lang/${l}.js`)).default).sort(), Object.keys(ALL.en).sort(), l);
  const page = ['app.js', 'back.js', 'note.js', 'page.js', 'queue.js', 'sent.js', 'index.html'].map((f) => fs.readFileSync(new URL(WEB + f, import.meta.url), 'utf8')).join('\n');
  for (const [, k] of page.matchAll(/data-(?:t|label|hint)="(\w+)"|\bt\('([\w.]+)'[,)]/g)) if (k) assert.ok(ALL.en[k], k);
  await setLang('en');
  assert.deepEqual([0, 59, 60, 3600, 4385].map(span), ['0 min', '0 min', '1 min', '1 h', '1 h 13 min']);
});

test('the demo on the site has all that the phone page takes from the two files it replaces', () => {
  const read = (p) => fs.readFileSync(new URL(p, import.meta.url), 'utf8');
  const dir = new URL(WEB, import.meta.url);
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith('.js') && !['link.js', 'secure.js'].includes(f))) {
    for (const [, names, from] of read(WEB + f).matchAll(/import \{([^}]+)\} from '\.\/(link|secure)\.js'/g)) {
      const has = read(`../../site/phone/${from}.js`);
      for (const n of names.split(',').map((x) => x.trim())) assert.match(has, new RegExp(`export (async function|function|const|class) ${n}\\b`), `${f}: ${n}`);
    }
  }
});

test('the QR code (this one was read back with a decoder)', async () => {
  const { qrMatrix } = await import(UI + 'qr.js');
  const m = qrMatrix('http://192.168.1.20:47815/#k=K7M2XQ4D');
  assert.equal(m.length, 29);
  assert.ok(m.every((r) => r.length === 29 && r.every((v) => v === 0 || v === 1)));
  assert.equal(createHash('sha256').update(m.flat().join('')).digest('hex').slice(0, 16), '2ffeebb596a366cb');
  qrMatrix('http://255.255.255.255:65535/#k=ABCDEFGH');
  assert.throws(() => qrMatrix('x'.repeat(43)));
});

// ---- js/phone.js with everything around it replaced
const x = (globalThis.hexPhone = { did: [], menu: false, review: false, pin: false, idle: false, woke: [], focus: true, games: new Map(), state: { screen: 'home', overlay: null, focusId: 'a' } });
const G = 'const x = globalThis.hexPhone;', no = (...n) => n.map((k) => `export const ${k} = () => false;`).join('');
const STUBS = {
  './ipc.js': 'export const api = { phoneReport: async () => {} }; export const onPhone = () => {};',
  './state.js': G + 'export const state = x.state; export const set = (s) => Object.assign(x.state, s); export const feature = () => true; export const gameById = (id) => x.games.get(id); export const isChild = () => false;',
  './parts/pinpad.js': G + 'export const isPinOpen = () => x.pin;',
  './i18n.js': 'export const t = (k) => k; export const lang = () => "en";',
  './actions.js': no('play'), './input.js': G + 'export const remoteCommand = (c) => x.did.push(c);', './parts/toast.js': no('toast'),
  './parts/ask.js': G + 'export const isAskOpen = () => x.review; export const isReviewOpen = () => x.review;', './parts/idle.js': G + 'export const idleInput = (ok) => { x.woke.push(!!ok); const was = x.idle; x.idle = false; return was; };', './parts/couch.js': no('isCouchOpen'), './parts/filtersheet.js': no('isSheetOpen'), './parts/joincard.js': no('isJoinFocused'),
  './parts/menu.js': G + 'export const isMenuOpen = () => x.menu;', './parts/osk.js': no('isOskOpen', 'oskTarget', 'closeOsk'), './parts/prompt.js': no('isPromptOpen'), './parts/stage.js': no('isStageOpen'), './parts/update.js': no('isUpdateOpen'),
};
registerHooks({
  resolve: (spec, ctx, next) => (ctx.parentURL?.endsWith('/ui/js/phone.js') && STUBS[spec] ? { url: 'data:text/javascript,' + encodeURIComponent(STUBS[spec]), shortCircuit: true } : next(spec, ctx)),
});
const input = (value) => ({ tagName: 'INPUT', type: 'text', value, maxLength: 20, placeholder: 'Search', getAttribute: () => null, sent: [], dispatchEvent(e) { this.sent.push(e.type + (e.key || '')); } });

test('a step is dropped when the screen it was allowed on is gone', async () => {
  globalThis.document = { hidden: false, hasFocus: () => x.focus, activeElement: null, querySelector: () => null };
  const { onStep, look } = await import(UI + 'phone.js');
  const home = { screen: 'home', overlay: '', layer: '' };
  assert.ok(onStep({ step: 'ok', ...home }));
  x.menu = true; assert.ok(!onStep({ step: 'ok', ...home }), 'a menu opened meanwhile'); x.menu = false;
  x.pin = true; assert.ok(!onStep({ step: 'ok', ...home }), 'a PIN is typed at the screen'); assert.equal(look().layer, 'pin'); x.pin = false;
  x.state.overlay = 'settings'; assert.ok(!onStep({ step: 'ok', ...home })); x.state.overlay = null;
  x.focus = false; assert.ok(!onStep({ step: 'ok', ...home }), 'another window is in front'); x.focus = true;
  assert.ok(!onStep({ step: 'settings', ...home }), 'not a step');
  assert.deepEqual(x.did, ['accept']);
  x.games.set('a', { hidden: true }); assert.equal(look().hidden, true);
  Object.assign(x.state, { screen: 'library', segment: 'hidden' }); assert.equal(look().hidden, true);
  Object.assign(x.state, { screen: 'home', segment: 'all' }); x.games.clear(); assert.equal(look().hidden, false);
});

test('steps sent in a burst do not walk into the hidden games or say yes to a report', async () => {
  const { onStep, look } = await import(UI + 'phone.js');
  x.did.length = 0;
  Object.assign(x.state, { screen: 'library', segment: 'all' });
  const at = { screen: 'library', overlay: '', layer: '' };   // what Rust allowed them on
  assert.ok(onStep({ step: 'right', ...at }));
  x.state.segment = 'hidden';   // the first step went there; the report about it is still on its way
  assert.ok(!onStep({ step: 'down', ...at }) && !onStep({ step: 'ok', ...at }));
  assert.ok(onStep({ step: 'back', ...at }), 'the way out stays');
  assert.deepEqual(x.did, ['right', 'back']);
  Object.assign(x.state, { screen: 'home', segment: 'all' });
  x.review = true;
  assert.equal(look().layer, 'review', 'not a layer policy.rs knows, so only Back');
  assert.ok(!onStep({ step: 'ok', screen: 'home', overlay: '', layer: 'ask' }), 'confirmed on the question before it');
  x.review = false;
});

test('a step while the idle pictures are up only wakes the screen', async () => {
  const { onStep } = await import(UI + 'phone.js');
  const home = { screen: 'home', overlay: '', layer: '' };
  x.did.length = 0; x.woke.length = 0; x.idle = true;
  assert.ok(onStep({ step: 'ok', ...home }));
  assert.deepEqual([x.did, x.woke], [[], [true]], 'nothing is pressed under the picture');
  assert.ok(onStep({ step: 'down', ...home }));
  assert.deepEqual([x.did, x.woke], [['down'], [true, false]], 'and steering counts as being there');
});

test('text goes only into the field it was typed for', async () => {
  globalThis.KeyboardEvent = class extends Event { constructor(t, o) { super(t, o); this.key = o.key; } };
  const { onText, look } = await import(UI + 'phone.js');
  const a = input('old'), b = input('');
  document.activeElement = a;
  const f = look().field;
  assert.deepEqual([f.value, f.max, f.label], ['old', 20, 'Search']);
  assert.ok(onText({ field: f.id, text: 'new', done: false }));
  assert.deepEqual([a.value, a.sent], ['new', ['input']]);
  document.activeElement = b;
  assert.ok(!onText({ field: f.id, text: 'late', done: true }));
  document.activeElement = a;
  assert.notEqual(look().field.id, f.id, 'the same field again is another turn');
  assert.ok(onText({ field: look().field.id, text: 'new', done: true }));
  assert.deepEqual([b.value, a.sent.slice(1)], ['', ['keydownEnter', 'keyupEnter']]);
  document.activeElement = { ...input('hunter2'), type: 'password' };
  assert.equal(look().field.value, '');
  document.activeElement = input('AB1CD-EF2GH-IJ3KL');
  assert.equal(look().field.value, '', 'the key of a game stays on the PC');
  document.activeElement = { tagName: 'BUTTON' };
  assert.equal(look().field, null);
});
