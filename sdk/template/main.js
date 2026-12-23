// Hex calls this whenever it draws the row. Change a title, save the file, and look at Home again.
hex.on('home.section', async ({ section, lang }) => {
  hex.log.info('drawing', section, 'in', lang);
  return [
    { id: 'one', title: 'Hello from your add-on' },
    { id: 'two', title: 'Open a page', subtitle: 'example.com', launch: { url: 'https://example.com' } },
  ];
});

// A tile without `launch` or `game` asks here what to do.
hex.on('tile.activate', async ({ item }) => ({ toast: 'You chose ' + item }));
