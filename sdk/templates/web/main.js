// Where the data is. Its host has to be a "net:" permission in hexaddon.json. While you write the add-on, `hex-addon test` answers with the
// pages of hexaddon.test.json; `hex-addon test --online` asks the real address.
const DATA = 'https://api.example.com/news';

/** Asks the web and keeps the row. Fails without a network. */
async function load() {
  const r = await hex.net.fetch(DATA);
  if (!r.ok) throw new Error('the page answered ' + r.status);
  const row = r.json().items.slice(0, 30).map((n) => ({
    id: String(n.id), // an id is always a text, up to 64 letters, digits, . _ : -
    title: n.title,
    subtitle: n.from,
    launch: { url: n.url },
    // no `art`: Hex shows pictures of the add-on's own folder ('img/news.png'), never an address of the web
  }));
  await hex.storage.set('row', row);
  return row;
}

// Hex asks when it starts and after hex.refresh(), and keeps the answer in between.
hex.on('home.section', async () => {
  try {
    // a request may take 12 seconds, an answer 5: after 4 the row of last time has to do
    return await Promise.race([load(), new Promise((_, no) => setTimeout(() => no(new Error('too slow')), 4000))]);
  } catch (e) {
    hex.log.info('showing the row of last time:', e);
    return hex.storage.get('row', []);
  }
});

// So that the row does not stay as it was when Hex started: every hour Hex is told to ask for it again.
hex.on('task.run', async () => { await hex.refresh(); });
