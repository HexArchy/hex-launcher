// Mock answers for the library features that came after mock.js: smart collections, hours to beat.
// `env`: { games, find, library, emit, collections() } from mock.js.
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
      library_hltb: async () => ({ enabled: true, hours: Object.fromEntries(games.map((g, i) => [g.id, HOURS[i % HOURS.length]]).filter((x, i) => i % 6 !== 5)) }),
    },
  };
}
