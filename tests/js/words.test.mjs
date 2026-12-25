// One word for one thing, in Russian and English: the words Hex has given up, the three answers that mean No, and questions that ask.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

globalThis.document ||= { documentElement: {} };
const ROOT = new URL('../../', import.meta.url), ui = new URL('crates/hex-app/ui/js/', ROOT);
const tool = await import(new URL('tools/i18n.mjs', ROOT)), src = await tool.originals();

// what is said instead stands behind it
const GONE = {
  ru: [
    [/копи[яиюей]+ (этой )?игры|эту копию (один|игр)/i, 'версия: the same game from two stores; a копия is a backup'],
    [/^(как есть|как обычно|как задумано|как решит .*|как в системе)$/i, 'Авто, Как в Windows, Не менять'],
    [/^(понятно|не надо|остаться|подождать( ещё)?|не запускать|ясно)$/i, 'Отмена, Позже, Закрыть'],
    [/снимок|снимк|галере/i, 'скриншот; the page is "Скриншоты и клипы"'],
    [/м[её]ртв\S+ зон|акцент|vulkan/i, 'a word of everyday life'],
  ],
  en: [
    [/catalogue/i, 'catalog'],
    [/copy of (the|a|this) game|copies of the game|store's copy|this copy (once)?$/i, 'version; a backup is a backup'],
    [/^(as it is|as usual|as designed|as steam decides|auto)$/i, 'Automatic, Same as Windows, Leave as is'],
    [/^(got it|stay|keep waiting|do not start|no thanks)$/i, 'Cancel, Later, Close'],
    [/\bcaptures?\b|gallery/i, 'screenshot; the page is "Screenshots and clips"'],
    [/dead zone|accent|vulkan/i, 'a word of everyday life'],
  ],
};
// Linux has no name of its own to follow; "Cancel" in the setup program would leave open what is cancelled, the question or the setup;
// "общая папка снимков" is the system's own
const FREE = new Set(['linux:set.lang.auto', 'setup:leave_stay', 'mac:md.emptyHint', 'linux:md.emptyHint']);

test('words Hex has given up do not come back', () => {
  const bad = [];
  for (const [area, tables] of Object.entries(src)) for (const l of ['ru', 'en']) for (const [k, text] of Object.entries(tables[l])) {
    if (!FREE.has(area + ':' + k)) for (const [re, say] of GONE[l]) if (re.test(text)) bad.push(`${l} ${area}:${k} "${text}": ${say}`);
  }
  assert.deepEqual(bad, []);
});

test('"no network" is this computer without one; whoever does not answer is "no connection"', () => {
  // each of these is shown only when the system says that there is no network (online.rs)
  const here = ['ap.offline', 'couch.net.offline', 'fr.line.offlineAt', 'search.noneOffline', 'wp.none.offline'];
  for (const [l, re] of [['ru', /нет сети/i], ['en', /no network/i]]) assert.deepEqual(Object.keys(src.ui[l]).filter((k) => re.test(src.ui[l][k])).sort(), here, l);
});

test('"Not now" is only for a countdown', () => {
  for (const [l, re] of [['ru', /^не сейчас$/i], ['en', /^not now$/i]]) assert.deepEqual(Object.keys(src.ui[l]).filter((k) => re.test(src.ui[l][k])), ['night.no'], l);
});

test('the panel of sound and power is not called like the page "System" of the settings', async () => {
  const tables = { ru: src.ui.ru, en: src.ui.en, ...Object.fromEntries(await Promise.all(tool.IDS.map(async (id) => [id, (await tool.language(id)).ui]))) };
  for (const [l, x] of Object.entries(tables)) { assert.equal(x['couch.title'], x['hint.system'], l); assert.notEqual(x['couch.title'], x['set.cat.system'], l); }
});

test('a question with "Cancel" ends with a question mark', () => {
  const asks = new Set();
  for (const f of fs.readdirSync(ui, { recursive: true }).map(String).filter((x) => x.endsWith('.js') && !x.startsWith('lang'))) {
    const s = fs.readFileSync(new URL(f.replaceAll('\\', '/'), ui), 'utf8');
    for (const m of s.matchAll(/\bconfirm\([^;]{0,60}?, t\('([\w.]+)'/g)) asks.add(m[1]);
    for (const m of s.matchAll(/\bopenMenu\((?:(?!openMenu\()[\s\S]){0,80}?t\('ask\.cancel'\)(?:(?!openMenu\(|\n {0,2}\})[\s\S]){0,700}?\btitle: t\((?:[^()']*\? )?'([\w.]+)'(?: : '([\w.]+)')?/g)) for (const k of m.slice(1)) if (k) asks.add(k);
  }
  assert.ok(asks.size > 25, `${asks.size} questions found`);
  // lists to choose from, where the title names what is chosen, and one that tells what was done
  const list = new Set(['set.d.clear', 'pt.row', 'set.h.reset', 'fam.asked']);
  const bad = [...asks].filter((k) => !list.has(k)).flatMap((k) => ['ru', 'en'].map((l) => [k, src.ui[l][k]])).filter(([, x]) => !/\?(\n\n[\s\S]+)?$/.test(x));
  assert.deepEqual(bad, []);
});
