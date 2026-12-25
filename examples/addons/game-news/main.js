// Looks every two hours whether the games played last have news on Steam, and says so once. The public news service of Steam needs no key.
const NEWS = 'https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?count=5&maxlength=1&feeds=steam_community_announcements&appid=';
// Hex allows five requests at once, then one every two seconds: enough for the games somebody plays at a time
const GAMES = 5;

const { t } = hex.i18n;
/** `steam:620` -> `620`. Other stores have ids of their own kind. */
const appOf = (id) => (/^steam:(\d+)$/.exec(id) || [])[1];

/** The news nobody was told about yet: [{ game, title }]. Fails without a network. */
async function look() {
  const { patches } = await hex.settings.get();
  const games = (await hex.games.list())
    .filter((g) => g.installed && g.lastPlayed && appOf(g.id))
    .sort((a, b) => b.lastPlayed - a.lastPlayed)
    .slice(0, GAMES);
  const seen = await hex.storage.get('seen', {}); // the time of the newest item of each game
  const found = [];
  for (const g of games) {
    const r = await hex.net.fetch(NEWS + appOf(g.id));
    if (!r.ok) continue;
    const items = r.json().appnews?.newsitems ?? [];
    // a game seen for the first time has only old news
    const fresh = items.find((n) => n.date > (seen[g.id] ?? Infinity) && (!patches || (n.tags ?? []).includes('patchnotes')));
    if (fresh) found.push({ game: g.title, title: fresh.title });
    seen[g.id] = Math.max(seen[g.id] ?? 0, ...items.map((n) => n.date));
  }
  await hex.storage.set('seen', seen);
  return found;
}

hex.on('task.run', async () => {
  let found;
  try {
    found = await look();
  } catch (e) {
    hex.log.info('later:', e); // no network: in two hours there may be one
    return;
  }
  if (found.length === 1) await hex.notify(found[0].game, found[0].title);
  else if (found.length) await hex.notify(await t('many', { n: found.length }), found.map((f) => f.game).join(', '));
});

// The button on the page of the add-on: the same, but whoever presses wants an answer in any case.
hex.on('command.run', async () => {
  try {
    const found = await look();
    return { toast: found.map((f) => f.game + ': ' + f.title).join(' · ') || (await t('none')) };
  } catch {
    return { toast: await t('offline') };
  }
});

hex.on('game.action', async ({ game }) => {
  const app = appOf(game.id);
  return app ? { launch: { url: 'https://store.steampowered.com/news/app/' + app } } : { toast: await t('notSteam') };
});
