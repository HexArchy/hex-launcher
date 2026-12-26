// Languages beside Russian and English: choice, plural forms, what a missing text does, wording per system, and the state of the files.
import test from 'node:test';
import assert from 'node:assert/strict';

const ROOT = new URL('../../', import.meta.url), UI = new URL('crates/hex-app/ui/js/', ROOT);
globalThis.document ||= { documentElement: {} };
const i18n = await import(new URL('i18n.js', UI)), { LANGS, langOfTag } = await import(new URL('langs.js', UI)), tool = await import(new URL('tools/i18n.mjs', ROOT));

test('the system language, also a neighbour of one Hex speaks', () => {
  assert.deepEqual(['de-AT', 'pt-PT', 'fr', 'es-MX', 'uk-UA', 'en-GB', 'zh-TW', 'ja-JP', 'eu', '', undefined].map(langOfTag), ['de', 'pt-BR', 'fr', 'es', 'uk', 'en', 'zh-CN', 'ja', null, null, null]);
  i18n.setSystemLang('eu');
  assert.ok(LANGS.some((l) => l.id === i18n.resolveLang('auto')));
  i18n.setSystemLang('fr');
  assert.equal(i18n.resolveLang('auto'), 'fr');
  assert.equal(i18n.resolveLang('de'), 'de');
});

test('plural forms follow the language', async () => {
  const words = async (l) => { await i18n.loadLang(l); return [0, 1, 2, 5, 21, 1e6].map((n) => i18n.plural('u.game', n)).join(' '); };
  assert.equal(await words('ru'), 'игр игра игры игр игра игр');
  assert.equal(await words('en'), 'games game games games games games');
  assert.equal(await words('de'), 'Spiele Spiel Spiele Spiele Spiele Spiele');
  assert.equal(await words('fr'), 'jeu jeu jeux jeux jeux jeux', 'nought is singular in French');
  assert.equal(await words('pl'), 'gier gra gry gier gier gier', '21 is "many" in Polish');
  assert.equal(await words('tr'), 'oyun oyun oyun oyun oyun oyun', 'no plural after a number in Turkish');
  assert.equal(await words('uk'), 'ігор гра гри ігор гра ігор', '21 is "one" in Ukrainian, as in Russian');
  assert.equal(await words('pt-BR'), 'jogo jogo jogos jogos jogos jogos');
  assert.equal(await words('zh-CN'), Array(6).fill('款游戏').join(' '), 'one form for every number');
  assert.equal(i18n.numbered('u.game', 1200, '1,200'), '1,200款游戏', 'no space before the word');
  await i18n.loadLang('de');
  assert.equal(i18n.numbered('u.game', 5), '5 Spiele');
});

test('Turkish: a dotted and a dotless i', async () => {
  const { capital } = await import(new URL('langs.js', UI)), { normalize } = await import(new URL('util.js', UI)), { searchTitles } = await import(new URL('searchindex.js', UI));
  await i18n.loadLang('tr');
  assert.deepEqual([i18n.cap('indirme'), i18n.cap('ırmak'), i18n.midSentence('İki gün önce'), i18n.midSentence('Isı')], ['İndirme', 'Irmak', 'iki gün önce', 'ısı']);
  assert.deepEqual([...'iıßş'].map((c) => capital(c, 'tr')), ['İ', 'I', 'ẞ', 'Ş']);
  assert.equal(capital('i', 'en'), 'I', 'the English keyboard types English');
  assert.deepEqual(['Zor', 'İyi', 'Çizgi', 'Ilık', 'Cuma'].sort((a, b) => a.localeCompare(b, i18n.locale())), ['Cuma', 'Çizgi', 'Ilık', 'İyi', 'Zor']);
  assert.deepEqual(['İSTANBUL', 'Istanbul', 'ıstanbul'].map(normalize), ['istanbul', 'istanbul', 'istanbul']);
  const games = ['INSIDE', 'Dying Light', 'Gülümse Işık'].map((title) => ({ title }));
  assert.deepEqual(['ınside', 'İnside', 'lıght', 'isik', 'IŞIK'].map((q) => searchTitles(q, games, () => 0)[0]?.title), ['INSIDE', 'INSIDE', 'Dying Light', 'Gülümse Işık', 'Gülümse Işık']);
  await i18n.loadLang('en');
  assert.equal(i18n.cap('indirme'), 'Indirme');
});

test('Ukrainian: its own letters, not the Russian ones', async () => {
  assert.deepEqual(tool.faults('uk', 'ui', 'x', 'Play the game', 'Грати, їхній ґанок'), []);
  for (const wrong of ['Играть вместе с другом, это объём', 'Выйти', 'Ёлка', 'Объект']) assert.deepEqual(tool.faults('uk', 'ui', 'x', 'Play', wrong), ['Russian letters'], wrong);
  assert.deepEqual(tool.faults('pl', 'ui', 'x', 'Play', 'Грати'), ['Cyrillic letters']);
  const { searchTitles, swapLayout } = await import(new URL('searchindex.js', UI));
  const games = ['The Witcher 3: Wild Hunt', 'Minecraft', 'Resident Evil 4', 'Spelunky', 'INSIDE'].map((title) => ({ title }));
  assert.deepEqual(['відьмак', 'майнкрафт', 'оселя зла', 'іздгтлн'].map((q) => searchTitles(q, games, () => 0)[0]?.title), ['The Witcher 3: Wild Hunt', 'Minecraft', 'Resident Evil 4', 'Spelunky']);
  assert.equal(swapLayout('іфмуі'), 'saves', 'typed on the Ukrainian keyboard');
});

test('a text a language lacks is English, with English plural rules; a missing key shows itself', async () => {
  const { en } = i18n.i18nTables();
  en['test.only'] = 'thing|things'; en['test.hello'] = 'Hello {n}';
  await i18n.loadLang('fr');
  assert.equal(i18n.plural('test.only', 0), 'things');
  assert.equal(i18n.t('test.hello', { n: 'A' }), 'Hello A');
  assert.equal(i18n.t('test.nowhere'), 'test.nowhere');
  delete en['test.only']; delete en['test.hello'];
});

test('every language file is sound', async () => {
  const src = await tool.originals();
  for (const id of tool.IDS) {
    const r = await tool.check(id, src);
    assert.deepEqual(r.faults, [], id);
    assert.ok(r.count > 2900 && r.missing.length < 200, `${id}: ${r.missing.length} missing; node tools/i18n.mjs ${id}`);
  }
});

test('on a Mac no text says "this PC"', async () => {
  const mac = (await import(new URL('i18n.js', UI))).mac, src = await tool.originals();
  for (const [id, wrong] of [['de', /\b(diese[mr]?|[MmDd]ein) PC\b/], ['fr', /\bce PC\b/i], ['es', /\beste PC\b/i], ['pt-BR', /\b[nd]?este PC\b/i],
    ['pl', /\bt(en|ym|ego) PC\b/i], ['tr', /\bbu (bilgisayar|PC\b)/i], ['uk', /це(й|ого|ому) ПК/i],
    ['zh-CN', /这台(电脑|PC)/],
    ['ja', /この(PC|パソコン|コンピューター)/],
    ['ko', /(^|[^가-힣])이 (PC|컴퓨터)/]]) {
    const own = await tool.language(id), dict = { ...own.ui, ...own.mac };
    mac.fixKeys(dict, own.macFix);
    for (const [k, v] of Object.entries(dict)) assert.ok(!wrong.test(v), `${id} ${k}: ${v}`);
    assert.ok(Object.keys(src.mac.en).every((k) => own.mac[k]), id);
    // what crates/hex-platform/src/surface_macos.rs listens for (CALL)
    for (const k of ['ing.callHint', 'ing.callMiddle']) assert.match(dict[k], /⌃⇧H/, `${id} ${k}`);
  }
});

test('one key has one text: a later file must not take the key of another', async () => {
  const fs = await import('node:fs'), seen = new Map(), clash = [];
  for (const f of fs.readdirSync(UI).filter((x) => /^i18n.*\.js$/.test(x) && !/mac|linux/i.test(x))) {
    // an area is a file, or a block of i18n.js once tools/fold-i18n.mjs has run
    for (const part of fs.readFileSync(new URL(f, UI), 'utf8').split(/^(?=\/\/ ==== )/m).filter((p) => !/^\/\/ ==== (mac|linux)/.test(p))) for (const m of part.matchAll(/'([a-z0-9_]+(?:\.[A-Za-z0-9_]+)+)':\s*('(?:[^'\\]|\\.)*')/g)) {
      const k = `${m[1]} ${/[а-яё]/i.test(m[2]) ? 'ru' : 'en'}`, old = seen.get(k);
      if (old && old.part !== part && old.text !== m[2]) clash.push(`${k}: ${old.f}, ${f}`);
      else seen.set(k, { f, part, text: m[2] });
    }
  }
  assert.ok(seen.size > 1000);
  assert.deepEqual(clash, []);
});
