// Demo backend of a game's own name, pictures, rating and note ("Name and pictures" in Manage game). Pictures come from the
// titles of the demo and from the demo's gallery; choosing a file needs the installed launcher.
import { TITLES } from './titles.js';
import { normalize } from '../js/util.js';
import { say } from './say.js';

const FIELDS = ['title', 'cover', 'hero', 'logo', 'icon'];
const text = (v, max) => (typeof v === 'string' ? v.trim().slice(0, max) : '');

/** `kept` is what an earlier visit left: { edits, notes }. */
export function makeEdits({ find, changed, kept }) {
  const edits = kept.edits && typeof kept.edits === 'object' ? kept.edits : {}, notes = kept.notes && typeof kept.notes === 'object' ? kept.notes : {};
  const need = (id) => { const g = find(id); if (!g) throw 'unknown game'; return g; };
  const put = (id, field, value) => {
    const g = need(id), e = { ...edits[g.id], [field]: value };
    if (!value) delete e[field];
    if (Object.keys(e).length) edits[g.id] = e; else delete edits[g.id];
    changed();
  };
  return {
    state: () => ({ edits, notes }),
    setHero: async (id, path) => put(id, 'hero', path),
    /** A game as it is shown: its edits lie over what the store says. */
    shown: (g) => {
      const e = edits[g.id] || {}, edited = FIELDS.filter((f) => e[f] && !(f === 'title' && e.title === g.title));
      if (!edited.length) return g;
      return { ...g, ...Object.fromEntries(edited.map((f) => [f, e[f]])), edited, ...(edited.includes('title') ? { originalTitle: g.title } : {}), ...(e.cover ? { square: null } : {}), ...(e.hero ? { heroes: [{ path: e.hero, width: 1920, height: 1080, kind: 'user' }] } : {}) };
    },
    commands: {
      set_user_title: async ({ id, title }) => put(id, 'title', text(title, 120)),
      pick_user_art: async () => { say('files'); return false; },
      art_candidates: async ({ id, query }) => {
        const q = query || need(id).title, n = normalize(q), all = TITLES.map((m) => ({ appid: m.app, name: m.title, image: m.hero }));
        const hit = all.filter((c) => normalize(c.name).includes(n));
        return { linked: null, current: null, query: q, candidates: hit.length ? hit : all, offline: false };
      },
      set_user_art_from_steam: async ({ id, kind, appid }) => { const m = TITLES.find((x) => x.app === appid); if (!m || !m[kind]) throw 'none'; put(id, kind, m[kind]); },
      reset_user_edit: async ({ id, kind }) => { const g = need(id); if (kind) put(id, kind, null); else { delete edits[g.id]; changed(); } },
      set_rating: async ({ id, rating }) => { need(id).rating = rating >= 1 && rating <= 5 ? rating : null; changed(); },
      game_note: async ({ id }) => notes[need(id).id] || null,
      set_game_note: async ({ id, note }) => { const v = text(note, 1000), k = need(id).id; if (v) notes[k] = v; else delete notes[k]; changed(); },
    },
  };
}
