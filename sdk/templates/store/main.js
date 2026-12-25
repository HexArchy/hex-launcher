// The service of your store. Its host has to be a "net:" permission in hexaddon.json. While you write the add-on, `hex-addon test` answers
// with the pages of hexaddon.test.json, so it runs before there is any server.
const API = 'https://api.example.com/v1';

async function call(path, body) {
  const { token } = await hex.settings.get();
  const r = await hex.net.fetch(API + path, {
    method: body ? 'POST' : 'GET',
    headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
    ...(body && { body: JSON.stringify(body) }),
  });
  if (!r.ok) throw new Error('The store answered ' + r.status);
  return r.json();
}

// All games the user owns there, installed or not. Asked when Hex starts and after hex.refresh().
hex.on('store.library', async () => {
  const { token } = await hex.settings.get();
  if (!token) return []; // not set up yet
  try {
    const { games } = await call('/games');
    const list = games.map((g) => ({ id: g.id, title: g.name, version: g.version, sizeBytes: g.bytes, installed: g.installed }));
    await hex.storage.set('games', list);
    return list;
  } catch (e) {
    hex.log.warn('no answer, showing the games of last time:', e);
    return hex.storage.get('games', []);
  }
});

// What the user presses. An error thrown here is shown to the user in your words. Answer at once: how a download goes is told below.
hex.on('store.launch', async ({ game }) => ({ launch: { url: 'https://example.com/play/' + game } }));
hex.on('store.install', async ({ game }) => { await call('/install', { game }); });
hex.on('store.cancel', async ({ game }) => { await call('/cancel', { game }); });
hex.on('store.uninstall', async ({ game }) => { await call('/uninstall', { game }); return { toast: 'Removed' }; });

// Asked once a second while something is under way. Hex shows it in Downloads and works out the time left.
hex.on('store.downloads', async () => {
  const { downloads } = await call('/downloads');
  return downloads.map((d) => ({ game: d.game, state: d.state, bytesDone: d.done, bytesTotal: d.total, speedBps: d.speed }));
});
