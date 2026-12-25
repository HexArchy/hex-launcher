// What a library search must find, and must not. Run: npm test (node only, no browser).
import test from 'node:test';
import assert from 'node:assert/strict';
import { searchTitles } from '../../crates/hex-app/ui/js/searchindex.js';
import { within } from '../../crates/hex-app/ui/js/fuzzy.js';

const TITLES = ['Grand Theft Auto V', 'Grand Theft Auto: San Andreas', 'Grand Theft Auto: Vice City', 'The Witcher 3: Wild Hunt', 'The Witcher 2: Assassins of Kings', 'Counter-Strike 2', 'DOOM Eternal', 'Room 13',
  'S.T.A.L.K.E.R.: Shadow of Chernobyl', 'Left 4 Dead 2', "Sid Meier's Civilization VI", "Baldur's Gate 3", 'Red Dead Redemption 2', 'Half-Life 2', 'DARK SOULS™ III', 'Final Fantasy VII Remake', 'Final Fantasy X',
  'Call of Duty: Modern Warfare III', 'Minecraft', 'VALORANT', 'Rocket League', 'Cyberpunk 2077', 'The Elder Scrolls V: Skyrim', 'Fallout 4', 'The Last of Us Part I', 'God of War', 'Pokémon Quest', 'Ведьмак: Старая сказка',
  'Rust', 'Resist', 'Stardew Valley', 'Fortnite', 'World of Warcraft', 'Dota 2', 'Metal Gear Solid V: The Phantom Pain', 'Assassin’s Creed II', 'Hollow Knight: Silksong', 'Spelunky', 'Tom Clancy’s Rainbow Six Siege'];
const games = TITLES.map((title) => ({ title }));
const search = (q) => searchTitles(q, games, (a, b) => a.title.localeCompare(b.title)).map((g) => g.title);

// query -> the first result
const FIRST = {
  gta5: 'Grand Theft Auto V', 'gta 5': 'Grand Theft Auto V', 'gta v': 'Grand Theft Auto V', 'grand theft auto 5': 'Grand Theft Auto V', 'gta vice': 'Grand Theft Auto: Vice City', 'гта 5': 'Grand Theft Auto V', гта5: 'Grand Theft Auto V', пефм: 'Grand Theft Auto V', gtasa: 'Grand Theft Auto: San Andreas',
  ведьмак: 'Ведьмак: Старая сказка', 'ведьмак 3': 'The Witcher 3: Wild Hunt', 'dtlmvfr 3': 'The Witcher 3: Wild Hunt', 'witcher wild': 'The Witcher 3: Wild Hunt', w3wh: 'The Witcher 3: Wild Hunt', 'whitcher 3': 'The Witcher 3: Wild Hunt',
  cs2: 'Counter-Strike 2', cs: 'Counter-Strike 2', кс: 'Counter-Strike 2', 'контр страйк': 'Counter-Strike 2', 'counter strike': 'Counter-Strike 2', counterstrike: 'Counter-Strike 2',
  stalker: 'S.T.A.L.K.E.R.: Shadow of Chernobyl', сталкер: 'S.T.A.L.K.E.R.: Shadow of Chernobyl', l4d2: 'Left 4 Dead 2', civ6: "Sid Meier's Civilization VI", 'civilization 6': "Sid Meier's Civilization VI", цива: "Sid Meier's Civilization VI",
  bg3: "Baldur's Gate 3", 'baldurs gate': "Baldur's Gate 3", rdr2: 'Red Dead Redemption 2', 'рдр 2': 'Red Dead Redemption 2', hl2: 'Half-Life 2', 'халф лайф': 'Half-Life 2', 'dark souls 3': 'DARK SOULS™ III', 'дарк соулс 3': 'DARK SOULS™ III', ds3: 'DARK SOULS™ III',
  ff7: 'Final Fantasy VII Remake', 'final fantasy 7': 'Final Fantasy VII Remake', 'final fantasy 10': 'Final Fantasy X', mw3: 'Call of Duty: Modern Warfare III', codmw3: 'Call of Duty: Modern Warfare III', mgs5: 'Metal Gear Solid V: The Phantom Pain',
  minecarft: 'Minecraft', майнкрафт: 'Minecraft', ьштускфае: 'Minecraft', vfqyrhfan: 'Minecraft', валорант: 'VALORANT', rocketleague: 'Rocket League', кщслуе: 'Rocket League', киберпанк: 'Cyberpunk 2077', 'cyberpunk 20': 'Cyberpunk 2077',
  скайрим: 'The Elder Scrolls V: Skyrim', tes5: 'The Elder Scrolls V: Skyrim', фоллаут: 'Fallout 4', 'одни из нас': 'The Last of Us Part I', tlou: 'The Last of Us Part I', 'бог войны': 'God of War', gow: 'God of War', pokemon: 'Pokémon Quest',
  дум: 'DOOM Eternal', форнайт: 'Fortnite', wow: 'World of Warcraft', вов: 'World of Warcraft', дота: 'Dota 2', 'assassins creed 2': 'Assassin’s Creed II', ызудгтлн: 'Spelunky', silksong: 'Hollow Knight: Silksong',
  'ведмак 3': 'The Witcher 3: Wild Hunt', 'ведьмаг 3': 'The Witcher 3: Wild Hunt', скайрм: 'The Elder Scrolls V: Skyrim', 'ред дед': 'Red Dead Redemption 2', 'ред дэд 2': 'Red Dead Redemption 2', 'холлоу найт': 'Hollow Knight: Silksong', 'холоу найт': 'Hollow Knight: Silksong',
};

test('a renamed game is found by both names', () => {
  const list = [...games.filter((g) => g.title !== 'Hollow Knight: Silksong'), { title: 'Нитка', originalTitle: 'Hollow Knight: Silksong' }];
  const find = (q) => searchTitles(q, list, (a, b) => a.title.localeCompare(b.title)).map((g) => g.title);
  for (const q of ['нитка', 'nitka', 'silksong', 'hollow knigt', 'hks']) assert.equal(find(q)[0], 'Нитка', q);
});

test('the distance between two words is the one of the plain table, however early it stops', () => {
  const plain = (a, b) => {
    const d = Array.from({ length: a.length + 1 }, (_, i) => Array.from({ length: b.length + 1 }, (_, j) => (i ? j ? 0 : i : j)));
    for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++) {
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
    }
    return d[a.length][b.length];
  };
  let seed = 7;
  const rnd = (n) => (seed = (seed * 48271) % 2147483647) % n, word = () => Array.from({ length: rnd(9) }, () => 'abcdв'[rnd(5)]).join('');
  for (let i = 0; i < 20000; i++) { const a = word(), b = word(), max = rnd(3); assert.equal(within(a, b, max), plain(a, b) <= max, `${a} ${b} ${max}`); }
});

test('the first result', () => {
  const bad = Object.entries(FIRST).filter(([q, want]) => search(q)[0] !== want).map(([q, want]) => `${q}: want ${want}, got ${search(q).slice(0, 3).join(' | ') || 'nothing'}`);
  assert.deepEqual(bad, []);
});

test('also finds', () => {
  assert.deepEqual(search('ведьмак').slice(1, 3), ['The Witcher 2: Assassins of Kings', 'The Witcher 3: Wild Hunt']);
  assert.ok(search('цшескук').includes('The Witcher 3: Wild Hunt'), 'wrong layout and a typo');
  assert.equal(search('grand theft').length, 3);
});

test('a short word in Cyrillic counts beside the rest of the title, never alone', () => {
  const list = ['Rocket League', 'Red Dead Redemption 2', 'Alan Wake 2', 'Black Myth: Wukong', 'Dead Space', 'Dead Island 2', 'Dead Cells', 'League of Legends', 'Wildermyth', 'Redout', 'Alba: A Wildlife Adventure'].map((title) => ({ title }));
  const find = (q) => searchTitles(q, list, (a, b) => a.title.localeCompare(b.title)).map((g) => g.title);
  for (const [q, want] of Object.entries({ 'рокет лига': 'Rocket League', 'ред дед': 'Red Dead Redemption 2', 'ред дед 2': 'Red Dead Redemption 2', 'алан вейк': 'Alan Wake 2', 'блэк мит': 'Black Myth: Wukong', 'дед спейс': 'Dead Space' })) assert.deepEqual(find(q), [want], q);
  for (const q of ['мит', 'вейк', 'дед', 'лига рокет', 'дед мит', 'алан дед', 'ред дед 3']) assert.deepEqual(find(q), [], q);
});

test('sure hits alone: no title that only sounds like it', () => {
  const sure = (q) => searchTitles(q, games, () => 0, true).map((g) => g.title);
  assert.ok(search('аккаунт').includes('Counter-Strike 2'));
  assert.deepEqual(sure('аккаунт'), []);
  assert.deepEqual(sure('ведмак 3'), ['The Witcher 3: Wild Hunt']);
});

test('does not find', () => {
  for (const [q, not] of [['doom', 'Room 13'], ['rust', 'Resist'], ['стардью', 'Counter-Strike 2'], ['gta 5', 'Grand Theft Auto: San Andreas'], ['ведьмак 3', 'The Witcher 2: Assassins of Kings'], ['final fantasy 7', 'Final Fantasy X']]) assert.ok(!search(q).includes(not), `${q} -> ${not}`);
  for (const q of ['', '   ', 'zzzz', 'яяяя', 'zzzzqq', '---', '(']) assert.deepEqual(search(q), [], q);
});

test('Chinese, Japanese and Korean', () => {
  const list = ['ELDEN RING', 'Cyberpunk 2077', 'The Witcher 3: Wild Hunt', '黑神话：悟空', 'ゼルダの伝説', '엘든 링 나이트레인', 'Stardew Valley', '仙剑奇侠传七', 'Monster Hunter: World'].map((title) => ({ title }));
  const find = (q) => searchTitles(q, list, (a, b) => a.title.localeCompare(b.title)).map((g) => g.title)[0];
  for (const [q, want] of Object.entries({
    elden: 'ELDEN RING', 'ｅｌｄｅｎ': 'ELDEN RING', 艾尔登法环: 'ELDEN RING', 老头环: 'ELDEN RING', 巫师3: 'The Witcher 3: Wild Hunt', '赛博朋克 2077': 'Cyberpunk 2077', 悟空: '黑神话：悟空', 黑神话悟空: '黑神话：悟空', '仙剑 七': '仙剑奇侠传七',
    ぜるだ: 'ゼルダの伝説', ゼルダ伝説: undefined, モンハン: 'Monster Hunter: World', 엘든링: '엘든 링 나이트레인', '링 엘든': '엘든 링 나이트레인', 스타듀: 'Stardew Valley', 'ㄷㅣㅇ두': 'ELDEN RING', '냗ㅇㄷㅈ': undefined,
  })) assert.equal(find(q), want, q);
});
