// What takes something away stands last, under a heading of its own, and names what goes; the question behind it offers "Cancel" first in a menu, last on a card.
// Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import './helpers/dom.mjs';

const ui = new URL('../../crates/hex-app/ui/js/', import.meta.url);
const { state } = await import(new URL('state.js', ui));
const { t } = await import(new URL('i18n.js', ui));
const { awayRows } = await import(new URL('parts/rows.js', ui));
const { accountDetailRows } = await import(new URL('parts/accplat.js', ui));

test('a heading comes first, and every row is marked', () => {
  const rows = awayRows([{ key: 'a', label: 'A' }, { key: 'b', label: 'B' }]);
  assert.deepEqual(rows.map((r) => r.kind), ['head', 'action', 'action']);
  assert.equal(rows[0].label, t('mg.remove'));
  assert.ok(rows[1].danger && rows[2].danger);
});

test('the account names itself in the last row', () => {
  state.accounts = [{ source: 'gog', state: 'signedIn' }];
  const rows = accountDetailRows('gog', { id: 'x', name: 'Hexplayer', web: { state: 'signedIn' } }, { anchor: () => null, done() {} });
  assert.equal(rows.at(-2).kind, 'head');
  assert.match(rows.at(-1).label, /Hexplayer/);
});

/** The text from an opening bracket to its closing one; quotes and templates are passed over. */
function block(s, from) {
  let depth = 0;
  for (let i = from; i < s.length; i++) {
    const c = s[i];
    if (c === "'" || c === '"' || c === '`') { for (i++; i < s.length && s[i] !== c; i++) if (s[i] === '\\') i++; continue; }
    if ('([{'.includes(c)) depth++;
    else if (')]}'.includes(c) && --depth === 0) return s.slice(from, i + 1);
  }
  return '';
}
/** The items of a list as they are written. */
function parts(list) {
  const out = [];
  for (let i = 1; i < list.length - 1; i++) {
    if (/[\s,]/.test(list[i])) continue;
    let end = i;
    while (end < list.length - 1 && list[end] !== ',') end += '([{'.includes(list[end]) ? block(list, end).length : 1;
    out.push(list.slice(i, end)); i = end;
  }
  return out;
}
// an answer that does nothing: the No of a question
const NO = /\brun: \(\) => (?:\{\}|(?:resolve|end|done|finish|answer)\((?:false|null|'cancel')?\)) \}$|^\[.*, (?:false|null)\]$/s;
// not a question with a yes: a choice of drives, the choice that is set now, ways out of trouble ending in "Close"
const CHOICE = /\bsep: true|\bcheck: |t\('launch\.close'\)/;
/** The cards of a file (parts/prompt.js) in which No is not the last button, or the mark does not start on it. */
function cards(s) {
  const bad = [], no = /^\[.*, (?:false|\w+\(false\))\]$/s;
  for (const m of s.matchAll(/\b(?:card|holdCard)\(\{/g)) {
    const call = block(s, m.index + m[0].length - 2), at = call.indexOf('buttons: [');
    const list = at < 0 ? [] : parts(block(call, at + 9)), i = list.findIndex((x) => no.test(x));
    if (i >= 0 && list.length > 1 && (i !== list.length - 1 || !call.includes('focus: ' + i))) bad.push(call.slice(0, 70));
  }
  return bad;
}
/** The questions of a file in which No stands below another answer. */
function late(s) {
  const bad = [];
  for (const m of s.matchAll(/\b(?:openMenu|openSub|confirmMenu|askReview)\(/g)) {
    const call = block(s, m.index + m[0].length - 1);
    const lists = [...call.matchAll(/(?:^\(|^\([^[{]*?, |\bbuttons: )(?=\[)/g)].map((x) => block(call, x.index + x[0].length));
    for (const list of lists) parts(list).forEach((x, i) => { if (i && NO.test(x) && !CHOICE.test(x)) bad.push(x.slice(0, 70)); });
  }
  return bad;
}

test('in every menu that asks No is the first answer, on every card the last, with the mark on it', () => {
  const bad = [];
  let seen = 0;
  for (const f of fs.readdirSync(ui, { recursive: true }).map(String).filter((x) => x.endsWith('.js') && !x.startsWith('lang'))) {
    const s = fs.readFileSync(new URL(f.replaceAll('\\', '/'), ui), 'utf8');
    seen += (s.match(/\[\s*\{ label: t\('ask\.cancel'\), run: /g) || []).length;
    for (const x of [...late(s), ...cards(s)]) bad.push(f + ': ' + x);
  }
  assert.deepEqual(bad, []);
  assert.ok(seen > 25, 'the questions are found where they are written');
});

test('a new question with No below is caught, whatever it calls its No', () => {
  for (const s of [
    "openMenu(rl.el('x'), [{ label: t('a.yes'), run: async () => { if (await go(g.id)) leave(); } }, { label: t('a.keep'), run: () => {} }], { title: t('a') });",
    "openMenu(null, [\n  { label: t('a.yes'), run: () => resolve(true) },\n  { label: t('a.no'), run: () => resolve(false) },\n], { title });",
    "openSub([{ label: t('a.yes'), run: go }, { label: t('ask.cancel'), run: () => {} }], t('a'));",
  ]) assert.equal(late(s).length, 1, s);
  assert.deepEqual(late("openMenu(null, [{ label: t('ask.cancel'), run: () => {} }, { label: t('a.yes'), run: go }], { title });"), []);
  for (const s of ["card({ title, buttons: [[t('a.no'), false], [t('a.yes'), true]], focus: 0 });", "holdCard({ title, buttons: [[t('a.yes'), done(true)], [t('a.no'), done(false)]] });"]) assert.equal(cards(s).length, 1, s);
  assert.deepEqual(cards("card({ title, buttons: [[t('a.yes'), true], [t('a.no'), false]], focus: 1 });"), []);
});
