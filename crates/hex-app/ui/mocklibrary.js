// Mock answers for the library features that came after mock.js: smart collections, hours to beat.
// `env`: { games, find, library, emit, collections() } from mock.js.
import { placeNext } from './mockplay.js';

export function makeLibraryCommands(env) {
  const { games, library, emit } = env;
  const has = (k) => typeof location !== 'undefined' && location.hash.includes(k);
  // design-time #...&colls also has two smart collections, the second with a rule of a newer build
  let smart = has('colls') ? [
    { id: 'a1', name: has('lang=en') ? 'Short unfinished RPGs' : 'Короткие непройденные RPG', rules: { genre: 3, status: 'open', timeToBeat: { max: 20 } } },
    { id: 'a2', name: has('lang=en') ? 'Never played' : 'Ни разу не запускал', rules: { played: { never: true }, mood: 'calm' } },
  ] : [];
  const HOURS = [4, 8, 12, 18, 26, 45, 70];
  const changed = () => emit('library-changed', library());
  let token = 0, undo = null;
  return {
    smart: () => structuredClone(smart),
    commands: {
      save_smart_collection: async ({ id, name, rules }) => {
        const n = String(name).split(/\s+/).filter(Boolean).join(' '), low = n.toLowerCase();
        if (!n || n.length > 40) throw 'bad collection name';
        if (env.collections().some((c) => c.toLowerCase() === low) || smart.some((s) => s.id !== id && s.name.toLowerCase() === low)) throw 'name taken';
        let s = smart.find((x) => x.id === id);
        if (id && !s) throw 'unknown smart collection';
        if (!s) { s = { id: Date.now().toString(16) }; smart.push(s); }
        Object.assign(s, { name: n, rules: structuredClone(rules) });
        changed();
        return structuredClone(s);
      },
      delete_smart_collection: async ({ id }) => { smart = smart.filter((s) => s.id !== id); changed(); },
      update_games: async ({ ids, change: c }) => {
        const list = ids.map(env.find).filter(Boolean);
        if (!list.length) throw 'no known games';
        const old = list.map((g) => [g, { favorite: g.favorite, hidden: g.hidden, status: g.status, playNext: g.playNext, collections: [...g.collections] }]), colls = [...env.collections()];
        if (c.kind === 'collection') {
          if (c.on && !env.collections().includes(c.name)) env.setCollections([...env.collections(), c.name]);
          for (const g of list) { g.collections = g.collections.filter((x) => x !== c.name); if (c.on) g.collections.push(c.name); }
        } else for (const g of list) { g[c.kind] = c.kind === 'status' ? c.status : c.on; if (['done', 'dropped'].includes(c.status)) g.playNext = null; }
        undo = { token: ++token, old, colls };
        changed();
        return { token, count: list.length };
      },
      set_play_next: async ({ id, on, before }) => { placeNext(games, id, on, before); changed(); },
      undo_update_games: async ({ token: k }) => {
        if (!undo || undo.token !== k) throw 'nothing to undo';
        for (const [g, v] of undo.old) Object.assign(g, v);
        env.setCollections(undo.colls);
        const n = undo.old.length;
        undo = null;
        changed();
        return n;
      },
      library_hltb: async () => ({ enabled: true, hours: Object.fromEntries(games.map((g, i) => [g.id, HOURS[i % HOURS.length]]).filter((x, i) => i % 6 !== 5)) }),
    },
  };
}
