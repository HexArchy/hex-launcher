// Mock of the trophies (see crates/hex-app/src/trophies.rs and hex-accounts/src/trophies.rs).
// Design-time: #...&tmock (use this mock inside the real app), #...&notrophy (the game has none),
// #...&tropins (two pinned), #...&trops3 (a game of RPCS3 with its own metals), #...&trogone (Steam's public lists are gone), #...&ranokey (RetroAchievements without a key), #...&notroacct (no Steam account), #...&tscan (library still being scanned), #...&troempty (nothing earned yet).

const H = location.hash;
const flag = (f) => H.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const DAY = 86400;

const RU = [['Первые шаги', 'Завершите обучение'], ['Коллекционер', 'Соберите 50 предметов'], ['Неудержимый', 'Победите босса без урона'], ['Исследователь', 'Откройте все области карты'],
  ['Мастер', 'Завершите игру на высокой сложности'], ['Скоростной забег', 'Пройдите игру за 3 часа'], ['Лучший друг', 'Сыграйте в кооперативе'], ['Мастер на все руки', 'Освойте все виды оружия'],
  ['Охотник за сокровищами', 'Найдите все тайники'], ['Тихая смерть', 'Пройдите уровень, не подняв тревогу'], ['Герой', 'Спасите всех союзников'], ['Легенда', 'Получите все остальные трофеи'],
  ['Мирный путь', 'Завершите игру, никого не убив'], ['Богач', 'Накопите 100 000 монет'], ['Кузнец', 'Улучшите оружие до максимума'], ['Охотник', 'Победите 500 врагов'],
  ['Дальний выстрел', 'Попадите с расстояния 200 метров'], ['Ночной дозор', 'Продержитесь всю ночь'], ['Алхимик', 'Сварите 25 зелий'], ['Путешественник', 'Пройдите 100 километров']];
const EN = [['First steps', 'Finish the tutorial'], ['Collector', 'Collect 50 items'], ['Unstoppable', 'Defeat a boss without taking damage'], ['Explorer', 'Discover every area of the map'],
  ['Master', 'Finish the game on a high difficulty'], ['Speed run', 'Finish the game in under 3 hours'], ['Best friend', 'Play co-op'], ['Jack of all trades', 'Master every weapon type'],
  ['Treasure hunter', 'Find every stash'], ['Silent death', 'Finish a level without raising the alarm'], ['Hero', 'Save every ally'], ['Legend', 'Earn every other trophy'],
  ['Peaceful path', 'Finish the game without killing anyone'], ['Rich', 'Save up 100,000 coins'], ['Blacksmith', 'Upgrade a weapon to the maximum'], ['Hunter', 'Defeat 500 enemies'],
  ['Long shot', 'Hit a target from 200 metres'], ['Night watch', 'Survive the whole night'], ['Alchemist', 'Brew 25 potions'], ['Traveller', 'Walk 100 kilometres']];
const ROMAN = ['', ' II', ' III', ' IV'];

function hash(s) { let h = 2166136261; for (const c of String(s)) { h ^= c.charCodeAt(0); h = Math.imul(h, 16777619); } return h >>> 0; }

// the real icons are Steam's pictures; the mock draws plain ones as data: URIs
function icon(seed, on) {
  const k = seed % 5, bg = on ? '#3a3f46' : '#23262b', fg = on ? '#e9edf1' : '#6b7178';
  const shape = [`<circle cx="32" cy="32" r="14" fill="${fg}"/>`, `<path d="M32 14 50 48H14Z" fill="${fg}"/>`, `<rect x="18" y="18" width="28" height="28" rx="5" fill="${fg}"/>`,
    `<path d="M32 12l6 14 15 1-11.500 10 3.500 15L32 43l-13 9 3.500-15L11 27l15-1z" fill="${fg}"/>`, `<path d="M32 12 52 32 32 52 12 32Z" fill="${fg}"/>`][k];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="${bg}"/>${shape}</svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

const tierOf = (p) => (p == null ? 'common' : p < 5 ? 'ultraRare' : p < 15 ? 'veryRare' : p < 50 ? 'rare' : 'common');

/** A game's trophies. `mode`: 'platinum' = all earned; otherwise a share from the title. */
function trophiesFor(game, lang, NOW, mode, open = false) {
  const bank = lang === 'english' ? EN : RU;
  const hs = hash(game.title + game.id);
  const n = 18 + (hs % 30);
  const share = mode === 'platinum' ? 1 : 0.15 + ((hs >>> 5) % 70) / 100;
  const items = [];
  for (let i = 0; i < n; i++) {
    const [nm, ds] = bank[(i + hs % 7) % bank.length];
    const r = ((hs >>> 3) * (i + 3) * 2654435761 % 1000) / 1000;
    const rarity = Math.round((0.6 + Math.pow(r, 2.2) * 80) * 10) / 10;
    const hidden = i % 7 === 6;
    const unlocked = mode === 'platinum' || ((hash(game.id + i) % 100) < share * 100);
    items.push({
      id: 'T' + i, name: nm + ROMAN[Math.floor(i / bank.length)], desc: ds, hidden, unlocked, rarity, tier: tierOf(rarity),
      icon: icon(hash(game.id + 'i' + i), unlocked), at: unlocked ? NOW - (i * 2 + 1 + (hs % 5)) * DAY - (i * 977) % 80000 : null,
    });
  }
  for (const t of items) if (t.hidden && !t.unlocked) { t.canShow = true; if (!open) { t.name = ''; t.desc = ''; } }
  items.sort((a, b) => (b.unlocked - a.unlocked) || (a.unlocked ? (b.at || 0) - (a.at || 0) : (a.hidden - b.hidden) || (b.rarity - a.rarity)) || (a.id < b.id ? -1 : 1));
  const unlockedN = items.filter((x) => x.unlocked).length;
  return { appid: 1, unlocked: unlockedN, total: n, percent: Math.floor(unlockedN * 100 / n), platinum: unlockedN === n, source: 'token', items };
}

export function makeTrophyCommands({ games, find, NOW }) {
  const pins = {};
  let retro = flag('ranokey') ? null : 'player_one';
  const emulated = (id) => /^emulators:/.test(id);
  const retroView = () => ({ user: retro, refused: flag('rabad'), possible: games.some((g) => emulated(g.id)) });
  const steamish = (id) => /^steam:\d+$/.test(id) || (find(id) && find(id).source === 'steam');
  // played Steam games have trophies; the second one is complete (platinum)
  const played = () => games.filter((g) => g.source === 'steam' && g.playtimeSecs >= 60).slice(0, 14);
  const modeOf = (g) => (played().indexOf(g) === 1 ? 'platinum' : null);
  return {
    get_trophies: async ({ id, lang }) => {
      await sleep(500);
      if (flag('notrophy') || flag('notroacct') || !(steamish(id) || (emulated(id) && retro))) return null;
      const g = find(id) || { id, title: 'Game ' + id };
      if (flag('trops3')) {
        const r = trophiesFor(g, lang, NOW, null);
        for (const [i, x] of r.items.entries()) Object.assign(x, { rarity: null, graded: true, tier: i === 3 ? 'ultraRare' : i % 6 === 1 ? 'veryRare' : i % 3 === 0 ? 'rare' : 'common' });
        return { ...r, source: 'rpcs3' };
      }
      return trophiesFor(g, lang, NOW, modeOf(g));
    },
    get_trophy_pins: async ({ id }) => {
      if (!pins[id] && flag('tropins') && find(id)) pins[id] = trophiesFor(find(id), 'english', NOW, modeOf(find(id))).items.filter((x) => !x.unlocked && x.name).slice(2, 4).map((x) => x.id);
      return [...(pins[id] || [])];
    },
    set_trophy_pins: async ({ id, pins: p }) => { if (p.length > 5) throw 'too many trophies'; pins[id] = [...p]; },
    show_trophy: async ({ id, trophy, lang }) => {
      const g = find(id) || { id, title: 'Game ' + id };
      const x = trophiesFor(g, lang, NOW, modeOf(g), true).items.find((y) => y.id === trophy);
      return x ? { name: x.name, desc: x.desc } : null;
    },
    retro_account: async () => retroView(),
    set_retro_account: async ({ user, key }) => {
      await sleep(600);
      if (user && !/^\w{2,30}$/.test(user)) throw 'user';
      if (user && !/^[0-9a-zA-Z]{16,64}$/.test(key)) throw 'key';
      retro = user || null;
      return retroView();
    },
    trophies_overview: async ({ lang, mode }) => {
      await sleep(400);
      if (flag('notroacct')) return { available: false, publicGone: false, scanning: false, scanDone: 0, scanTotal: 0, totals: { ultraRare: 0, veryRare: 0, rare: 0, common: 0 }, earned: 0, platinums: 0, recent: [], games: [] };
      const list = flag('troempty') ? [] : played();
      const sets = list.map((g) => [g, trophiesFor(g, lang, NOW, modeOf(g))]);
      const o = { available: true, publicGone: flag('trogone'), scanning: flag('tscan') && mode !== 'view-done', scanDone: flag('tscan') ? Math.min(6, sets.length) : 0, scanTotal: flag('tscan') ? sets.length + 4 : 0,
        totals: { ultraRare: 0, veryRare: 0, rare: 0, common: 0 }, earned: 0, platinums: 0, recent: [], games: [] };
      for (const [g, s] of sets) {
        for (const t of s.items.filter((x) => x.unlocked)) { o.earned++; o.totals[t.tier]++; o.recent.push({ gameId: g.id, game: g.title, name: t.name, icon: t.icon, tier: t.tier, rarity: t.rarity, graded: !!t.graded, at: t.at }); }
        if (s.platinum) o.platinums++;
        o.games.push({ gameId: g.id, title: g.title, unlocked: s.unlocked, total: s.total, percent: s.percent, platinum: s.platinum });
      }
      o.recent.sort((a, b) => b.at - a.at); o.recent = o.recent.slice(0, 12);
      o.games.sort((a, b) => (b.percent - a.percent) || (b.total - a.total) || (a.title < b.title ? -1 : 1));
      return o;
    },
  };
}
