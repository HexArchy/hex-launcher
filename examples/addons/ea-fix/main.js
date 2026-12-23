// EA fix: an EXAMPLE of an addon that replaces a built-in integration (see docs/addons.md, "Replacing an integration").
// Everything below is MOCK DATA, so the file runs anywhere. A real fix would call the store with hex.net.fetch (declare `net:<host>`
// permissions) and map the answer into the same shapes. The addon never sees tokens, passwords or the user's session: it only answers
// the two questions the host asks, and the host sanitises every answer.
//
//   provider.library -> { items: [{ id, title, installed, subtitle, art: { cover }, launch? }] }
//   provider.launch  -> { launch: { url } }          the host starts it, the addon never does
//
// There is a third one, provider.art, for an add-on that keeps the built-in games and only brings pictures: Hex asks it only when "art" is
// declared without "library". Here the pictures come with the games.

// a 1x1 picture, so the example needs no image files (a real addon ships images in its package, e.g. "img/cover.png")
const PX = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';

const GAMES = [
  { id: 'mock-1', title: 'Mock Tactics', installed: true },
  { id: 'mock-2', title: 'Mock Racing 2', installed: false },
  { id: 'mock-3', title: 'Mock Quest', installed: false },
];

hex.on('provider.library', async ({ lang }) => ({
  items: await Promise.all(GAMES.map(async (g) => ({
    id: g.id,
    title: g.title,
    installed: g.installed,
    subtitle: await hex.i18n.t(g.installed ? 'installed' : 'owned'),
    art: { cover: PX },
  }))),
}));

// the host asks where to start a game: it gets a link, checked by the host (a web page, or the start link of the
// store it replaces, here none; a program would need launch.exe)
hex.on('provider.launch', async ({ game }) => ({ launch: { url: 'https://example.com/ea-fix/launch?game=' + encodeURIComponent(game) } }));
