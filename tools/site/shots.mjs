// The README screenshots (docs/media/*.png), headless Edge, 1920x1080, English: the launcher's own interface (crates/hex-app/ui) on the sample
// data of shots-sample.js. The app is not started and nothing comes from the network. Look at every picture before you commit it.
//   node tools/site/shots.mjs [--out=<folder>] [--raw] [name ...]       (ffmpeg on PATH; --out: docs/media unless given; --raw: any route as name=route)
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
// beside the repository's other site helpers, or anywhere else with HEX_REPO=<repository>
const ROOT = process.env.HEX_REPO ? path.resolve(process.env.HEX_REPO) : path.resolve(HERE, '../..');
const { launch } = await import(pathToFileURL(path.join(ROOT, 'tools', 'site', 'cdp.mjs')).href);
const OUT = path.resolve(process.argv.find((a) => a.startsWith('--out='))?.slice(6) || path.join(ROOT, 'docs', 'media'));
const want = process.argv.slice(2).filter((a) => !a.startsWith('--'));
const SHOTS = {
  home: 'home/0&pad', game: 'page/1', gallery: 'media', wizard: 'wizard/launchers', library: 'library/installed/4', whatplay: 'whatplay', store: 'store/wishlist', friends: 'friends', downloads: 'downloads', trophies: 'trophies', stats: 'stats',
};
const SPARE = { prices: 'storepage/steam:tidal' };   // not in the README: made only when asked for by name
const list = process.argv.includes('--raw') ? want.map((a) => [a.slice(0, a.indexOf('=')), a.slice(a.indexOf('=') + 1)]) : Object.entries(want.length ? { ...SHOTS, ...SPARE } : SHOTS).filter(([n]) => !want.length || want.includes(n));

// the interface under /ui/, the games' pictures under /games/, and the sample in the place of the mock
const UI = path.join(ROOT, 'crates', 'hex-app', 'ui'), GAMES = path.join(ROOT, 'site', 'games');
const SWAP = { '/ui/mock.js': path.join(HERE, 'shots-sample.js'), '/ui/shots-art.js': path.join(HERE, 'shots-art.js'), '/ui/mock-core.js': path.join(UI, 'mock.js') };
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.webp': 'image/webp', '.woff2': 'font/woff2', '.json': 'application/json', '.mp3': 'audio/mpeg', '.ogg': 'audio/ogg', '.wav': 'audio/wav' };
const srv = http.createServer((q, r) => {
  let p;
  try { p = decodeURIComponent(q.url.split('?')[0]); } catch { r.writeHead(400).end(); return; }
  if (p === '/ui-dev/mock-local.js') { r.writeHead(200, { 'content-type': MIME['.js'] }).end('export const art = [];'); return; }   // never the pictures of this computer
  const top = p.startsWith('/games/') ? GAMES : UI, f = SWAP[p] || path.join(top, p.replace(/^\/(ui|games)\//, ''));
  if (!SWAP[p] && !(/^\/(ui|games)\//.test(p) && f.startsWith(top + path.sep)) || !fs.existsSync(f) || !fs.statSync(f).isFile()) { r.writeHead(404).end(); return; }
  r.writeHead(200, { 'content-type': MIME[path.extname(f).toLowerCase()] || 'application/octet-stream', 'cache-control': 'no-store' });
  fs.createReadStream(f).pipe(r);
});
await new Promise((ok) => { srv.listen(0, '127.0.0.1', ok); });

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hexshots-'));
fs.mkdirSync(OUT, { recursive: true });
const b = await launch({ browser: process.platform === 'win32' ? 'edge' : 'chrome', width: 1920, height: 1080, args: ['--lang=en-US', '--accept-lang=en-US'] });
let bad = 0;
try {
  await b.send('Emulation.setLocaleOverride', { locale: 'en-US' });
  await b.send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
  // no request leaves this computer (guessed Steam addresses of a tile), and it is always half past seven in the evening
  await b.send('Network.enable');
  await b.send('Network.setBlockedURLs', { urls: ['https://*'] });
  await b.send('Page.addScriptToEvaluateOnNewDocument', { source: `{ const D = Date, e = new D(); e.setHours(19, 30, 0, 0); const by = e - D.now(); globalThis.Date = class extends D { constructor(...a) { if (a.length) super(...a); else super(D.now() + by); } static now() { return D.now() + by; } }; }` });
  for (const [name, route] of list) {
    await b.go('about:blank', 100);   // a changed hash alone would not load the page again
    const seen = b.logs.length;
    await b.go(`http://127.0.0.1:${srv.address().port}/ui/index.html#${route}&lang=en`, 5000);
    const raw = path.join(tmp, 'shot.png'), out = path.join(OUT, name + '.png');
    await b.shot(raw);
    // full colour while that stays under 900 KB, else 256 colours
    execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-i', raw, '-compression_level', '100', '-pred', 'mixed', '-pix_fmt', 'rgb24', out], { stdio: 'inherit' });
    if (fs.statSync(out).size > 900 * 1024) execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-i', raw, '-vf', 'split[a][b];[a]palettegen=max_colors=256:stats_mode=full[p];[b][p]paletteuse=dither=sierra2_4a', out], { stdio: 'inherit' });
    const errors = b.logs.slice(seen).filter((l) => l.startsWith('[exception]') || l.startsWith('[error]'));
    if (errors.length) bad++;
    console.log(`${name}  ${Math.round(fs.statSync(out).size / 1024)} KB${errors.length ? '  ' + errors.join(' | ').slice(0, 400) : ''}`);
  }
} finally {
  b.close();
  srv.close();
  fs.rmSync(tmp, { recursive: true, force: true });
}
setTimeout(() => process.exit(bad ? 1 : 0), 1800);   // the browser's profile is removed first
