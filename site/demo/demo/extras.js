// Demo backend of what surrounds a game: guides and maps, "Will it run here", mods, screen and sound. Everything about the visitor's computer is
// an example and says so; the addresses, the requirements and the names of the mods are real ones.
import { makeModsCommands } from '../mockmods.js';
import { makeScreenCommands } from '../mockscreen.js';
import { i18nTables } from '../js/i18n.js';
import { OS } from './os.js';
import { say } from './say.js';

// own places of games that have one; Steam's guides and PCGamingWiki know a game by its number in Steam
const WIKI = { 413150: 'https://stardewvalleywiki.com/', 1086940: 'https://bg3.wiki/', 367520: 'https://hollowknight.wiki/', 1245620: 'https://eldenring.wiki.gg/' };
const OWN = { freedoom: { kind: 'wiki', url: 'https://doomwiki.org/wiki/Freedoom' }, adarkroom: { kind: 'wiki', url: 'https://adarkroom.fandom.com/' } };

export function makeExtras({ find, NOW, ru, onPhone }) {
  const tables = i18nTables();
  Object.assign(tables.en, { 'fit.title': 'Will it run here (an example computer)', 'fit.pc': 'the example computer', 'fit.pcMac': 'the example Mac' });
  Object.assign(tables.ru, { 'fit.title': 'Пойдёт ли здесь (компьютер для примера)', 'fit.pc': 'на компьютере из примера', 'fit.pcMac': 'на Mac из примера' });

  // ---- guides and maps
  function places(id, lang) {
    const g = find(id), at = (kind, url, more) => ({ kind, url, host: new URL(url).host.replace(/^www\./, ''), count: null, ru: false, ...more });
    if (!g) return [];
    if (g.meta) return OWN[g.meta.key] ? [at(OWN[g.meta.key].kind, OWN[g.meta.key].url)] : [];
    if (!g.appid) return [];
    const guides = (tag) => `https://steamcommunity.com/app/${g.appid}/guides/?browsefilter=toprated${tag ? '&requiredtags%5B%5D=' + encodeURIComponent(tag) : ''}&requiredtags%5B%5D=${lang === 'russian' ? 'russian' : 'english'}`;
    return [at('guides', guides('')), ...(WIKI[g.appid] ? [at('wiki', WIKI[g.appid])] : []), at('maps', guides('Maps or Levels')), at('achievements', guides('Achievements')), at('fixes', 'https://www.pcgamingwiki.com/api/appid.php?appid=' + g.appid)];
  }

  // ---- will it run here: judged against an example computer, by hand (the real judgement is crates/hex-shop)
  const BELOW = { 1623730: ['memory', 32, 16], 934700: ['graphics', null, null] };
  async function fit(key) {
    const { REQ } = await import('./requirements.js');
    const r = REQ[+String(key).split(':')[1]];
    if (!r) return null;
    const v = (level, parts = [], need = null, have = null) => ({ level, parts, fine: [], need, have });
    const base = { verdict: null, strange: [], newer: [], via: null, tier: null, deck: null, wont: false, text: { min: r.min, rec: r.rec } };
    if (OS === 'macos') return r.mac ? { ...base, verdict: v('well'), text: r.mac } : { ...base, via: 'crossover' };
    if (OS === 'linux' && !r.on.includes('l')) return { ...base, via: 'proton' };
    const b = BELOW[+String(key).split(':')[1]];
    return { ...base, verdict: b ? v('below', [b[0]], b[1], b[2]) : v('well') };
  }

  // ---- mods: one game has some
  const none = { waiting: false, groups: [], ways: [], chosen: '', gone: false, warning: null };
  let way = null;
  const mods = ['Content Patcher', 'Lookup Anything', 'Chests Anywhere', 'NPC Map Locations'].map((name) => ({ name, version: '', off: false }));
  const smapi = () => ({ ...none, chosen: way ?? 'smapi', groups: [{ id: 'smapi', kind: 'smapi', name: 'SMAPI', detail: '', mods, on: mods.length, total: mods.length, always: false, manager: false, folder: true }],
    ways: [{ id: '', mods: false, name: '' }, { id: 'smapi', mods: true, name: 'SMAPI' }] });

  // ---- screen and sound: the launcher's mock, with devices nobody takes for their own
  const screen = makeScreenCommands(), names = { 'DELL U2723QE': ['Monitor (demo)', 'Монитор (демо)'], 'LG TV': ['TV (demo)', 'Телевизор (демо)'], 'Headphones (USB Audio)': ['Headphones (demo)', 'Наушники (демо)'], 'LG TV (NVIDIA High Definition Audio)': ['TV speakers (demo)', 'Звук телевизора (демо)'] };
  const named = (x) => (names[x.name] ? { ...x, name: names[x.name][ru() ? 1 : 0] } : x);

  return {
    help_places: async ({ id, lang }) => ({ places: places(id, lang), partial: false }),
    help_open: async ({ id, kind, to, lang }) => {
      const g = find(id), p = kind && places(id, lang).find((x) => x.kind === kind);
      const url = p ? p.url : 'https://duckduckgo.com/?q=' + encodeURIComponent(g.title + (ru() ? ' прохождение' : ' guide'));
      if (to === 'phone') onPhone({ what: kind || 'search', title: g.title, url }); else window.open(url, '_blank', 'noopener');
    },
    shop_hardware: async ({ key }) => fit(key),
    ...makeModsCommands({ find, NOW }),
    mods_info: async ({ id }) => { const g = find(id); return g && g.appid === 413150 && g.installed && OS !== 'linux' ? smapi() : none; },
    mods_choose: async ({ way: w }) => { way = w; },
    mods_open: async () => { say('folder'); },
    ...screen,
    display_info: async (a) => { const r = await screen.display_info(a); return { ...r, hdrGame: find(a.id)?.appid === 1091500, screens: r.screens.map(named), outputs: r.outputs.map(named), pref: r.pref && { ...r.pref, ...(r.pref.screen ? { screen: named(r.pref.screen) } : {}), ...(r.pref.sound ? { sound: named(r.pref.sound) } : {}) } }; },
  };
}
