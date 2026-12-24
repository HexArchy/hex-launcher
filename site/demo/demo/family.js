// Child profiles in the demo: the rules are the launcher's own mock (mockfamily.js), with one child to look at and a PIN that every question
// for it names. Kept for this browser tab only: Hex restarts between profiles, and a forgotten PIN is gone with the tab.
import { makeFamilyCommands } from '../mockfamily.js';
import { i18nTables } from '../js/i18n.js';

const KEY = 'hexdemo.family.v1', PIN = '1234';
// kept as { profiles, pins, kids, enter, hidden, used }; tools/site/media.mjs starts in the child's profile with it
const load = () => { try { const v = JSON.parse(sessionStorage.getItem(KEY)); return v && Array.isArray(v.profiles) && v.profiles.length ? v : null; } catch { return null; } };

export function makeFamily({ emit, NOW, ru, games, library }) {
  const kept = load();
  let profiles = kept ? kept.profiles : [{ id: 'default', name: '', active: true }, { id: 'kid', name: ru() ? 'Саша' : 'Sam', active: false }];
  const create = (name) => {
    const n = String(name).split(/\s+/).filter(Boolean).join(' ').slice(0, 30);
    if (!n) throw 'empty profile name';
    if (profiles.length >= 8) throw 'too many profiles';
    if (profiles.some((p) => p.name.toLowerCase() === n.toLowerCase())) throw 'a profile with this name exists';
    const id = 'p' + Date.now().toString(36);
    profiles.push({ id, name: n, active: false });
    return id;
  };
  const fam = makeFamilyCommands({ emit, NOW, library, profiles: { create, list: () => profiles, add: (p) => profiles.push(p), open: () => {} } }), f = fam.f;
  f.enter = false;
  if (kept) {
    f.pins = new Map(kept.pins); f.kids = new Map(kept.kids); f.enter = kept.enter; f.hidden = kept.hidden; f.used = kept.used;
  } else {
    f.pins.set('default', PIN);
    f.kids.set('kid', { games: ['hextris', '2048', 'hexgl', 'mah', 'spacehuggers', 'onoff'].map((k) => 'custom:' + k).filter((id) => games.some((g) => g.id === id)), minutes: 60, until: null, freeMinutes: 120, freeUntil: null, freeDays: 96 });
  }
  const save = () => { try { sessionStorage.setItem(KEY, JSON.stringify({ profiles, pins: [...f.pins], kids: [...f.kids], enter: f.enter, hidden: f.hidden, used: f.used })); } catch { /* private mode: until the next reload */ } };
  // whoever tries it has to know the PIN
  const tables = i18nTables();
  for (const [t, say] of [[tables.en, ' (1234 in this demo)'], [tables.ru, ' (в этом демо 1234)']]) for (const k of ['pin.parent', 'pin.enter', 'pin.old']) t[k] += say;

  const commands = {
    ...fam.commands,
    profiles_list: async () => profiles.map((p) => ({ ...p })),
    profile_create: async ({ name }) => { create(name); return profiles.map((p) => ({ ...p })); },
    profile_delete: async ({ id, pin }) => {
      const p = profiles.find((x) => x.id === id);
      if (!p || p.id === 'default' || p.active) throw 'cannot delete';
      fam.remove(id, pin);
      profiles = profiles.filter((x) => x.id !== id);
      return profiles.map((x) => ({ ...x }));
    },
    profile_switch: async ({ id, pin }) => {
      fam.allow(id, pin);
      profiles = profiles.map((p) => ({ ...p, active: p.id === id }));
      save();
      if (location.hash) history.replaceState(null, '', location.pathname + location.search);
      location.reload();
    },
  };
  for (const [k, fn] of Object.entries(commands)) commands[k] = async (a) => { const r = await fn(a || {}); if (!/^(profiles_list|family_state)$/.test(k)) save(); return r; };
  const me = () => profiles.find((p) => p.active).id;
  return { commands, gate: fam.gate, view: fam.view, child: () => (f.kids.has(me()) ? f.kids.get(me()).games : null) };
}
