// Mock of "Guides and maps" (crates/hex-app/src/gamehelp.rs).
// Design-time: #page/<n>&help opens it. &helpnone (nothing certain), &helpfail (nobody answers), &helppart (Wikidata does not answer),
// &helpwait (still looking), &phonehere (a phone has the page open).
const flag = (f) => new RegExp('&' + f + '(&|=|$)').test(location.hash);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function makeGameHelpCommands({ find }) {
  return {
    help_places: async ({ id, lang }) => {
      await sleep(flag('helpwait') ? 1e6 : 350);
      const g = find(id), ru = lang === 'russian';
      if (flag('helpfail')) return { places: [], partial: true };
      if (!g || flag('helpnone') || g.source === 'custom' || g.system) return { places: [], partial: false };
      const guide = (kind, count, own = false) => ({ kind, url: 'https://steamcommunity.com/app/1/guides/', host: 'steamcommunity.com', count, ru: own });
      const at = (kind, host) => ({ kind, url: 'https://' + host + '/', host, count: null, ru: false });
      const steam = [guide('guides', ru ? 224 : 1515, ru), guide('maps', 515), guide('achievements', ru ? 21 : 522, ru)];
      if (flag('helppart')) return { places: steam, partial: true };
      const name = g.title.toLowerCase().replace(/[^a-z0-9]/g, '') || 'game';
      return { partial: false, places: [steam[0], at('wiki', name + '.wiki.gg'), ...(ru ? [at('wikiRu', name + '.fandom.com')] : []), steam[1], steam[2], at('fixes', 'pcgamingwiki.com'), ...(ru ? [] : [at('discord', 'discord.com')])] };
    },
    help_open: async () => { await sleep(150); },
  };
}
