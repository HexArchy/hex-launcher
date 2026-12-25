// Mock of the custom-game commands (see crates/hex-app/src/customgames.rs).
// Design-time: #...&apmulti lists candidates for every added game, #...&apnone finds nothing, #...&apoffline has no network. &addgame with &lnkargs / &lnklong: a shortcut with arguments.
const H = location.hash;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const CANDS = ['Hades', 'Hades II', 'Hades II: Soundtrack', 'Hadean Tactics', 'Hades\' Star'];

export function makeCustomCommands({ games, find, emit, art, library, NOW }) {
  const files = {};   // game id -> picked file
  const links = {};   // game id -> Steam appid
  let n = 0;

  const candidates = (q) => (H.includes('apnone') ? [] : CANDS.filter((c, i) => i < 4 || q.length < 3)
    .map((name, i) => ({ appid: 1145350 + i * 7, name, image: art(460, 215, i + 3, name) })));

  return {
    pick_game_file: async () => 'D:\\Games\\Hades II\\Hades2.exe',
    preview_custom_game: async ({ path }) => ({ path, title: 'Hades II', target: String(path), args: H.includes('lnklong') ? Array.from({ length: 90 }, (_, i) => '-option' + i + ' "value ' + i + '"').join(' ') : H.includes('lnkargs') ? '-windowed -skipintro' : '' }),
    add_custom_game: async ({ path }) => {
      const name = String(path).split(/[\\/]/).pop().replace(/\.[^.]+$/, '') || 'Game';
      const title = /^hades/i.test(name) ? 'Hades II' : name;
      const old = games.find((g) => files[g.id] === path);
      if (old) return { id: old.id, title: old.title, existing: true };
      const id = 'custom:m' + (++n);
      files[id] = path;
      games.push({ id, source: 'custom', title, installed: true, installDir: String(path).replace(/[\\/][^\\/]*$/, ''), sizeBytes: null, playtimeSecs: 0, lastPlayed: null,
        cover: null, hero: null, logo: null, icon: null, favorite: false, hidden: false, exeHint: String(path).split(/[\\/]/).pop(), owned: true, status: null, collections: [], addedAt: NOW });
      emit('library-changed', library());
      return { id, title, existing: false };
    },
    update_custom_game: async ({ id, title, path }) => {
      const g = find(id); if (!g || g.source !== 'custom') throw 'not a custom game';
      if (title) g.title = title;
      if (path) { files[id] = path; g.exeHint = String(path).split(/[\\/]/).pop(); }
      emit('library-changed', library());
    },
    remove_custom_game: async ({ id }) => {
      const i = games.findIndex((g) => g.id === id && g.source === 'custom'); if (i < 0) throw 'not a custom game';
      games.splice(i, 1); emit('library-changed', library());
    },
    get_custom_info: async ({ id }) => {
      const g = find(id); if (!g || g.source !== 'custom') throw 'not a custom game';
      return { file: files[id] || (g.installDir + '\\' + g.exeHint), kind: 'exe' };
    },
    art_candidates: async ({ id, query, auto }) => {
      const g = find(id); if (!g) throw 'unknown game';
      await sleep(500);
      const q = query || g.title;
      if (H.includes('apoffline')) return { linked: null, current: links[id] ?? null, query: q, candidates: [], offline: true };
      const list = candidates(q);
      if (auto && !H.includes('apmulti') && /^hades ii$/i.test(q) && list[1]) { links[id] = list[1].appid; return { linked: list[1].appid, current: list[1].appid, query: q, candidates: list, offline: false }; }
      return { linked: null, current: links[id] ?? null, query: q, candidates: list, offline: false };
    },
    set_art_link: async ({ id, appid }) => { if (!find(id)) throw 'unknown game'; if (appid) links[id] = appid; else delete links[id]; },
  };
}
