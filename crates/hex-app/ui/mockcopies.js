// Mock of the "Copies" commands (see crates/hex-app/src/copies.rs). Two games have a second copy; every tile keeps its copies as whole games.
export function makeCopyCommands({ games, find, emit, library }) {
  const parts = new WeakMap();   // tile -> [copy games], the one that starts first
  const chosen = new Set();
  const partsOf = (g) => parts.get(g) || [{ ...g }];

  function build(g, list) {
    const any = list.some((c) => c.installed), pool = list.filter((c) => c.installed || !any);
    const front = pool.find((c) => chosen.has(c.id)) || pool[0];
    const all = [front, ...list.filter((c) => c !== front)];
    for (const k of ['id', 'source', 'title', 'installed', 'installDir', 'sizeBytes', 'exeHint', 'playtimeSecs', 'playtimeFrom']) g[k] = front[k];
    g.lastPlayed = Math.max(0, ...all.map((c) => c.lastPlayed || 0)) || null;
    g.favorite = all.some((c) => c.favorite);
    for (const k of ['cover', 'hero', 'status']) g[k] = (all.find((c) => c[k]) || front)[k];
    g.collections = [...new Set(all.flatMap((c) => c.collections))];
    if (all.length > 1) g.copies = all.map((c) => ({ id: c.id, source: c.source, installed: c.installed })); else delete g.copies;
    parts.set(g, all);
  }

  const second = (title, id, source, installed, gb, hours) => {
    const g = games.find((x) => x.title === title);
    if (g) build(g, [{ ...g }, { ...g, id, source, installed, sizeBytes: installed ? gb * 1024 ** 3 : null, installDir: installed ? 'E:\\Games\\' + title : null, playtimeSecs: hours * 3600 }]);
  };
  second('Cyberpunk 2077', 'gog:1423049311', 'gog', true, 68, 31);
  second('Rocket League', 'steam:252950', 'steam', false, 0, 640);

  const done = () => emit('library-changed', library());
  const need = (id) => { const g = find(id); if (!g) throw 'unknown game: ' + id; return g; };
  return {
    game_copies: async ({ id }) => partsOf(need(id)).map((c, i) => ({ id: c.id, source: c.source, title: c.title, installed: c.installed, away: false, installDir: c.installDir, sizeBytes: c.sizeBytes,
      playtimeSecs: c.playtimeSecs, playtimeFrom: c.playtimeFrom, lastPlayed: c.lastPlayed, front: i === 0, preferred: chosen.has(c.id) })),
    set_preferred_copy: async ({ id, on }) => {
      const g = need(id), list = partsOf(g);
      list.forEach((c) => chosen.delete(c.id));
      if (on) chosen.add(id);
      build(g, list); done();
    },
    separate_copy: async ({ id }) => {
      const g = need(id), list = partsOf(g);
      if (list.length < 2) return;
      build(g, list.filter((c) => c.id !== id));
      games.push({ ...list.find((c) => c.id === id) }); done();
    },
    join_games: async ({ id, other }) => {
      const a = need(id), b = need(other);
      if (a === b) return;
      games.splice(games.indexOf(b), 1);
      build(a, [...partsOf(a), ...partsOf(b)]); done();
    },
  };
}
