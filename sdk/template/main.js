// Hex asks this when it starts, after a change of the add-on, its settings or its permissions, when Settings > Connections and add-ons > Add-ons opens, and
// after hex.refresh(). It keeps the answer in between. Change a title and save: that restarts the add-on, and Hex asks again.
hex.on('home.section', async ({ section, lang }) => {
  hex.log.info('asked for', section, 'in', lang);
  return [
    { id: 'one', title: 'Hello from your add-on' },
    { id: 'two', title: 'Open a page', subtitle: 'example.com', launch: { url: 'https://example.com' } },
  ];
});

// A tile without `launch` or `game` asks here what to do.
hex.on('tile.activate', async ({ item }) => ({ toast: 'You chose ' + item }));
