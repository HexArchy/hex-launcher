// Mock of the name and picture edits (crates/hex-app/src/artedit.rs). An edit lies over the library the other mocks change.
// Flags: &edited (the first games already have a name and pictures of their own), &edfail=<code> (too-big, not-image, none...), &edcancel.
const H = location.hash;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const FIELDS = ['title', 'cover', 'hero', 'logo', 'icon'];

export function makeEdits({ find, emit, library, art, games }) {
  const edits = {};   // copy id -> { title, cover, hero, logo, icon }
  const idsOf = (g) => (g.copies ? g.copies.map((c) => c.id) : [g.id]);
  const of = (g) => Object.assign({}, ...idsOf(g).reverse().map((i) => edits[i]));
  const put = (id, field, value) => {
    const g = find(id); if (!g) throw 'unknown game';
    const e = { ...of(g), [field]: value };
    if (value == null) delete e[field];
    idsOf(g).forEach((i) => { edits[i] = e; });
  };
  const done = () => emit('library-changed', library());
  const pic = (field, name) => (field === 'icon' ? art(256, 256, 5, name) : field === 'logo' ? art(800, 300, 4, name) : field === 'cover' ? art(600, 900, 6, name) : art(1920, 1080, 4, name));
  const fail = () => { const m = /edfail=([\w-]+)/.exec(H); if (m) throw m[1]; };

  let seeded = !/[&#]edited/.test(H);
  const seed = () => {
    seeded = true;
    const g = games.find((x) => x.title === 'Cyberpunk 2077') || games[0];
    if (g) { put(g.id, 'title', 'Найт-Сити'); for (const f of ['cover', 'hero', 'icon']) put(g.id, f, pic(f, 'Моя картинка')); }
  };

  return {
    setHero: async (id, path) => { put(id, 'hero', path); done(); },
    /** The library as it is shown. */
    shown: (list) => (seeded || seed(), list).map((g) => {
      const e = of(g), edited = FIELDS.filter((f) => e[f] && !(f === 'title' && e.title === g.title));
      if (!edited.length) return g;
      const out = { ...g, ...e, edited };
      if (edited.includes('title')) out.originalTitle = g.title;
      if (e.cover) out.square = null;
      if (e.hero) out.heroes = [{ path: e.hero, width: 1920, height: 1080, kind: 'user' }];
      return out;
    }),
    commands: {
      set_user_title: async ({ id, title }) => { put(id, 'title', (title || '').trim() || null); done(); },
      pick_user_art: async ({ id, kind }) => { await sleep(600); if (H.includes('edcancel')) return false; fail(); put(id, kind, pic(kind, 'Из файла')); done(); return true; },
      set_user_art_from_steam: async ({ id, kind, appid }) => { await sleep(500); fail(); put(id, kind, pic(kind, 'Steam ' + appid)); done(); },
      reset_user_edit: async ({ id, kind }) => { for (const f of kind ? [kind] : FIELDS) put(id, f, null); done(); },
    },
  };
}
