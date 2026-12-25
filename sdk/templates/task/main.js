// Runs every `everyMinutes` while Hex is open, never while a game runs, and at the earliest a minute after the start of Hex.
hex.on('task.run', async ({ task }) => {
  let news;
  try {
    const r = await hex.net.fetch('https://api.example.com/news');
    if (!r.ok) return;
    news = r.json().items;
  } catch {
    return; // no network: the next time is soon enough
  }
  const seen = await hex.storage.get('seen', null);
  await hex.storage.set('seen', news.map((n) => n.id));
  if (!seen) return; // the first time everything is new: say nothing

  const fresh = news.filter((n) => !seen.includes(n.id));
  if (fresh.length) await hex.notify(fresh[0].title, fresh.length > 1 ? 'And ' + (fresh.length - 1) + ' more' : '');
});
