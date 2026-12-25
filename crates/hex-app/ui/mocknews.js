// Mock of the update notes (crates/hex-app/src/news.rs): plain blocks, as hex-shop/src/markup.rs makes them.
// Design-time: #page/1&news[=<n>] opens them, &nonews (a game without any), &updated (updated since it was last played), &riotnews (as of a game
// of Riot: only the newest has its text, the others are read when they are opened).
const flag = (f) => location.hash.includes('&' + f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const DAY = 86400;
const li = (t, d = 0, n = null) => ({ k: 'li', d, n, t }), p = (t) => ({ k: 'p', t }), H = (t, l = 2) => ({ k: 'h', l, t });

const POSTS = [
  { id: '3', days: 4, title: 'Patch 2.31', lead: 'A new update is live on all platforms. It improves vehicles, fixes several quests and makes the photo mode more flexible. The download is about 4 GB.', cut: false, blocks: [
    p('A new update is live on all platforms. It improves vehicles, fixes several quests and makes the photo mode more flexible. The download is about 4 GB.'),
    H('Vehicles', 1), li('The autopilot keeps to its lane on wide roads.'), li('Added a cinematic camera for long drives:'), li('it starts on its own after ten seconds without input;', 1), li('any button brings the usual camera back.', 1), li('Fixed cars that could appear inside a wall.'),
    H('Quests'), li('“The Heist”: the elevator no longer stops between two floors.', 0, 1), li('“Ghost Town”: Panam now always answers the call. Исправлен текст на русском языке.', 0, 2),
    { k: 'q', t: 'Thank you for all your reports. They make the difference.' },
    H('Balance'), { k: 'table', head: true, rows: [['Weapon', 'Before', 'Now'], ['Pistol', '36', '38'], ['Assault rifle with a long name', '24', '22'], ['Katana', '120', '115']] },
    H('Known issues'), p('On some systems the first start after the update takes longer than usual while the shaders are built.') ] },
  { id: '2', days: 60, title: 'Hotfix 2.3.1: a very long title that tells about everything the studio has changed in this small update', lead: 'Fixed a crash when loading a save.', cut: false, blocks: [li('Fixed a crash when loading a save.'), li('Fixed missing subtitles.')] },
  { id: '1', days: 110, title: 'Обновление 2.3', lead: 'Большое обновление уже доступно.', cut: true, blocks: [p('Большое обновление уже доступно.'), ...Array.from({ length: 60 }, (_, i) => li(`Исправление номер ${i + 1}: мелочь, которую заметит не каждый, но с ней игра работает ровнее.`))] },
];

const riot = (g) => flag('riotnews') || g.source === 'riot';

export function makeNewsCommands({ find, NOW }) {
  return {
    get_game_news: async ({ id }) => {
      await sleep(250);
      const g = find(id);
      if (!g || flag('nonews') || (g.source !== 'steam' && !riot(g))) return [];
      return POSTS.map(({ days, ...x }, i) => ({ ...x, at: NOW - days * DAY, more: false, from: 'steam', url: 'https://store.steampowered.com/news/externalpost/steam_community_announcements/' + x.id,
        ...(riot(g) ? { from: 'riot', url: 'https://playvalorant.com/ru-ru/news/game-updates/notes-' + x.id, ...(i ? { more: true, blocks: [], cut: false } : {}) } : {}) }));
    },
    get_game_post: async ({ post }) => {
      await sleep(600);
      const x = POSTS.find((p) => p.id === post);
      return x ? { ...x, days: undefined, at: NOW - x.days * DAY, more: false, from: 'riot', url: 'https://playvalorant.com/ru-ru/news/game-updates/notes-' + x.id } : null;
    },
    game_updated_since: async () => (flag('updated') ? NOW - 2 * DAY : null),
  };
}
