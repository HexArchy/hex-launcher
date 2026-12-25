// Mock of PINs and child profiles (crates/hex-app/src/family). The PIN is 1234 everywhere.
// Design-time: #pinned (this profile has a PIN), #locked (and waits for it), #pinbroken, #pinreset, #kids (a child profile exists, a PIN too), #kidparent (its page is open to the
// parent; clockahead, playcut, playlate: what it tells about the clock, a killed Hex and a game started past it; freeday: other limits at the weekend; agesload / agesfail: age ratings that are still coming, or do not come; agesus: by ESRB), #child (the child's profile is open, 18 minutes left; childearly: 42; childover / childeve: no time left, childnone: no games, childall: no limit; askphone / askno / asklate: a parent's phone answers yes, no or not at all), #hidlock (hidden games ask for the PIN).

/** What a child profile may ask for, the same list as CHILD and LOCKED in src/family/gate.rs (a test there compares them). */
export const CHILD_MAY = ['platform_capabilities', 'get_settings', 'get_environment', 'window_minimize', 'window_toggle_maximize', 'window_close', 'window_is_maximized', 'window_set_fullscreen',
  'get_launch_mode', 'profiles_list', 'profile_switch', 'family_state', 'family_unlock', 'quit_app', 'couch_status', 'couch_volume', 'couch_output', 'couch_power', 'couch_later', 'couch_timer', 'haptic', 'haptic_status', 'mac_pads', 'pad_is_ours', 'pad_touched',
  'stage_end', 'ui_log', 'screen_reader', 'speak_aloud', 'family_more', 'family_ask', 'family_ask_end', 'family_allow', 'family_lock', 'get_library', 'refresh', 'library_heard', 'play', 'game_end_now', 'launch_give_up', 'third_party_groups', 'third_party_play', 'itch_licence', 'itch_licence_answer', 'quit_game', 'game_process_count', 'game_window', 'game_return',
  'play_direct', 'xbox_trouble', 'stage_begin', 'stage_handoff', 'stage_show', 'prompts_view', 'prompt_show', 'prompt_dismiss', 'update_view', 'update_answer', 'set_favorite', 'set_hidden', 'set_status', 'set_play_next', 'set_rating', 'game_note',
  'set_game_note', 'game_copies', 'create_collection', 'delete_collection', 'set_in_collection', 'save_smart_collection', 'delete_smart_collection', 'update_games', 'undo_update_games', 'library_genres',
  'library_platforms', 'warm_genres', 'library_good_for', 'network_gone', 'get_game_details', 'get_trophies', 'get_trophy_pins', 'set_trophy_pins', 'show_trophy', 'get_stats', 'play_history', 'game_sessions', 'session_fix', 'games_running', 'game_updated_since', 'year_review', 'suggest_games', 'suggest_refuse', 'suggest_reset', 'set_settings', 'notes_list',
  'notes_read', 'notes_clear', 'get_data_notices', 'enter_big_screen_cmd', 'pad_mouse_view',
  'media_list', 'media_game', 'media_seen', 'media_favourite', 'media_poster'];

const flag = (k) => typeof location !== 'undefined' && new RegExp('[&#]' + k + '(?=&|$)').test(location.hash);
const GOOD = '1234';
const KID = 'p2';

export function makeFamilyCommands({ emit, profiles, library, NOW }) {
  const child = flag('child') || flag('childover') || flag('childeve') || flag('childnone') || flag('childall');
  const kids = flag('kids') || flag('kidparent') || child;
  const f = {
    pins: new Map(), enter: true, hidden: flag('hidlock'), hiddenOpen: false, parent: flag('kidparent'), locked: flag('locked') || flag('pinbroken'), wrong: 0, until: 0,
    kids: new Map(), used: flag('childover') ? 60 : flag('childearly') ? 18 : 42,
  };
  if (flag('pinned') || kids || f.locked || f.hidden) f.pins.set('default', GOOD);
  if (kids) {
    const games = flag('childnone') ? [] : library().games.filter((g) => g.installed && !g.hidden).slice(0, 7).map((g) => g.id);
    f.kids.set(KID, { games, minutes: flag('childeve') || flag('childall') ? null : 60, until: flag('childeve') ? 21 * 60 : null, freeMinutes: flag('freeday') ? 120 : null, freeUntil: null, freeDays: 96 });
    profiles.add({ id: KID, name: 'Маша', active: false });
    if (child) profiles.open(KID);
  }
  const me = () => profiles.list().find((p) => p.active).id;
  const pass = (pin, of) => {
    if (flag('pinbroken')) throw 'family:broken';
    if (Date.now() < f.until) throw 'family:wait:' + Math.ceil((f.until - Date.now()) / 1000);
    if (pin == null) throw 'family:pin';
    if (of.some((id) => f.pins.get(id) === pin)) { f.wrong = 0; return; }
    f.wrong++;
    const secs = f.wrong < 5 ? 0 : 30;
    f.until = Date.now() + secs * 1000;
    throw 'family:wrong:' + secs;
  };
  const adults = () => [...f.pins.keys()].filter((id) => !f.kids.has(id));
  const asks = (id) => (flag('pinbroken') ? !f.kids.has(id) : f.kids.has(id) ? me() !== 'default' && f.pins.has(id) : f.pins.has(id) ? f.enter || f.kids.has(me()) : f.kids.has(me()));
  const left = (r) => (r.minutes ? Math.max(0, r.minutes - f.used) : flag('childeve') ? 0 : null);
  const state = () => {
    const id = me(), kid = f.kids.has(id);
    return {
      mode: f.locked ? 'locked' : kid ? 'child' : 'open', child: kid, profile: id, pins: flag('pinbroken') ? [] : [...f.pins.keys()], asks: profiles.list().map((p) => p.id).filter((x) => x !== id && asks(x)),
      enter: f.pins.has(id) && f.enter, hidden: f.pins.has(id) && f.hidden, hiddenLocked: f.pins.has(id) && f.hidden && !kid && !f.hiddenOpen, hasHidden: !f.locked && library().games.some((g) => g.hidden),
      canLock: f.pins.has(id) && f.enter, parent: f.parent && !kid, broken: flag('pinbroken'), resetAt: flag('pinreset') ? NOW - 7200 : null, wait: 0, folder: 'C:\\Users\\you\\.hex-launcher',
      children: Object.fromEntries([...f.kids].map(([k, r]) => [k, f.parent || k === id ? { rules: { ...r }, used: f.used, left: left(r), why: left(r) == null ? null : flag('childeve') ? 'evening' : 'day', backAt: flag('kidparent') ? NOW - 86400 : null, zoneAt: null, ahead: flag('clockahead') ? NOW + 3 * 86400 : null, cutAt: flag('playcut') ? NOW - 86400 : null, lateAt: flag('playlate') && f.parent ? NOW - 86400 : null, late: flag('playlate') && f.parent ? 40 : 0 } : null])),
    };
  };
  const parent = () => { if (!f.parent) throw 'family:pin'; };
  const BLANK = { games: [], minutes: null, until: null, freeMinutes: null, freeUntil: null, freeDays: 96 };
  const allow = (id) => { const r = f.kids.get(me()); if (!r) throw 'family:child'; r.games = [...r.games, id]; emit('library-changed', library()); };
  let asking = 0;
  return {
    f,   // the public demo keeps it between two restarts (site/demo/demo/family.js)
    /** Answers of the gate: thrown before a command runs. */
    gate(cmd, args) {
      if (f.locked && !['family_state', 'family_unlock', 'profiles_list', 'profile_switch', 'get_settings', 'get_environment', 'platform_capabilities', 'quit_app', 'get_launch_mode', 'haptic', 'haptic_status', 'couch_status', 'ui_log', 'screen_reader', 'speak_aloud'].includes(cmd) && !cmd.startsWith('window_')) throw 'family:locked';
      if (!f.kids.has(me())) return;
      if (!CHILD_MAY.includes(cmd)) throw 'family:child';
      if (cmd === 'play' && left(f.kids.get(me())) === 0) throw 'family:' + (flag('childeve') ? 'evening' : 'day');
      if (cmd === 'play' && !f.kids.get(me()).games.includes(args.id)) throw 'family:game';
    },
    /** The library as this profile may see it. */
    view(lib) {
      if (!lib || !lib.games) return lib;
      const kid = f.kids.get(me());
      if (kid) return { ...lib, games: lib.games.filter((g) => kid.games.includes(g.id)) };
      return f.pins.has(me()) && f.hidden && !f.hiddenOpen ? { ...lib, games: lib.games.filter((g) => !g.hidden) } : lib;
    },
    commands: {
      family_state: async () => state(),
      family_unlock: async ({ pin }) => { pass(pin, ['default']); f.locked = false; return state(); },
      family_lock: async () => { f.locked = true; emit('family-lock'); return true; },
      family_hidden: async ({ open, pin }) => { if (open) pass(pin, [me()]); f.hiddenOpen = open; emit('library-changed', library()); return state(); },
      family_pin_set: async ({ profile, pin, next }) => {
        if (profile !== me()) parent(); else if (f.pins.has(profile)) pass(pin, [profile]);
        if (!next && f.kids.size && adults().length === 1 && adults()[0] === profile) throw 'family:last';
        if (next) f.pins.set(profile, next); else f.pins.delete(profile);
        return state();
      },
      family_pin_asks: async ({ enter, hidden, pin }) => { if ((f.enter && !enter) || (f.hidden && !hidden)) pass(pin, [me()]); Object.assign(f, { enter, hidden }); return state(); },
      family_parent: async ({ pin }) => { if (!adults().length) throw 'family:none'; pass(pin, adults()); f.parent = true; return state(); },
      family_parent_end: async () => { f.parent = false; },
      family_child_new: async ({ name }) => { parent(); f.kids.set(profiles.create(name), { ...BLANK }); return state(); },
      family_child_set: async ({ profile, rules }) => { parent(); f.kids.set(profile, { ...BLANK, ...rules }); return state(); },
      family_child_end: async ({ profile }) => { parent(); f.kids.delete(profile); f.pins.delete(profile); return state(); },
      family_week: async () => { parent(); return flag('weeknone') ? { minutes: 0, games: [], more: false } : { minutes: 310, games: library().games.slice(0, 4).map((g) => g.title), more: true }; },
      family_ages: async ({ ids, fetch }) => {
        parent();
        const us = flag('agesus'), said = us ? [13, 17, 0, 10, 17, 13, 10] : [12, 18, 3, 7, 16, 12, 7], all = library().games.map((g) => g.id);
        const wait = fetch ? new Promise((r) => setTimeout(r, flag('agesload') ? 4000 : 300)) : null;
        await wait;
        if (fetch && flag('agesfail')) throw 'network';
        const ages = {};
        for (const id of fetch ? ids.slice(0, 1) : ids) {
          const i = all.indexOf(id);
          if (!id.startsWith('steam:')) ages[id] = null;
          else if (fetch || i % 5 !== 4) ages[id] = i % 7 === 3 ? { age: 6, by: 'Steam' } : { age: said[i % 7] };
        }
        return { board: us ? 'ESRB' : 'PEGI', steps: us ? [0, 10, 13, 17] : [3, 7, 12, 16], ages };
      },
      family_more: async ({ minutes, profile, pin }) => { if (profile) parent(); else pass(pin, adults()); f.used -= minutes; return state(); },
      family_ask: async ({ game }) => {
        const a = flag('askno') ? 'no' : flag('asklate') ? null : flag('askphone') ? (game ? 'game' : '15') : undefined;
        if (a === undefined) return false;
        const mine = ++asking;
        setTimeout(() => { if (mine !== asking) return; if (a === '15') f.used -= 15; if (a === 'game') allow(game); emit('family-answer', { a }); }, 3000);
        return true;
      },
      family_ask_end: async () => { asking++; },
      family_allow: async ({ game, pin }) => { pass(pin, adults()); allow(game); return state(); },
    },
    /** Before a switch or a removal. */
    allow(id, pin) { if (asks(id)) pass(pin, f.pins.has(id) ? [id] : adults()); },
    rename(list, id, name, pin) {
      const n = String(name).split(/\s+/).filter(Boolean).join(' ').slice(0, 30);
      if (f.kids.has(id)) parent(); else if (id !== me() && f.pins.has(id)) pass(pin, [id]);
      if (!n && id !== 'default') throw 'empty profile name';
      if (n && list.some((p) => p.id !== id && p.name.toLowerCase() === n.toLowerCase())) throw 'a profile with this name exists';
      return list.map((p) => ({ ...p, name: p.id === id ? n : p.name }));
    },
    remove(id, pin) { if (f.kids.has(id)) { parent(); f.kids.delete(id); } else if (f.pins.has(id)) pass(pin, [id]); f.pins.delete(id); },
  };
}
