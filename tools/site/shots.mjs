// The README screenshots (docs/media/*.png), headless, 1920x1080, English. Two sources: the built site's demo with only the
// open-source games (&ownart), and the launcher's own mock (crates/hex-app/ui) for screens the demo hides. store.png and
// friends.png are not made here: they show commercial artwork.
//   node tools/site/shots.mjs <built site, the folder with app/> [name ...]       (ffmpeg on PATH)
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const DIST = path.resolve(process.argv[2] || 'site/dist');
const want = process.argv.slice(3);
const MEDIA = path.join(ROOT, 'docs', 'media');
const DEMO = {
  home: 'home/0', game: 'page/2', library: 'library/installed', stats: 'stats', gamepad: 'home/2&pad', gallery: 'media',
};
const MOCK = {
  trophies: 'trophies', downloads: 'downloads', addons: 'settings/addons', wizard: 'wizard/launchers', mcp: 'settings/mcp&keys=Enter',
};

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hexshots-'));
const demo = await serve(DIST, { port: 8798 });
const mock = await serve(path.join(ROOT, 'crates', 'hex-app', 'ui'), { port: 8799 });
const b = await launch({ port: 9353, width: 1920, height: 1080, args: ['--lang=en-US', '--accept-lang=en-US'] });
try {
  await b.send('Emulation.setLocaleOverride', { locale: 'en-US' });
  await b.send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
  const take = async (name, url) => {
    if (want.length && !want.includes(name)) return;
    await b.go('about:blank', 100);   // a changed hash alone would not load the page again
    await b.go(url, 5000);
    const raw = path.join(tmp, name + '.png');
    await b.shot(raw);
    // 256 colours keep each picture well under a megabyte
    execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-i', raw, '-vf', 'split[a][b];[a]palettegen=max_colors=256:stats_mode=full[p];[b][p]paletteuse=dither=sierra2_4a', path.join(MEDIA, name + '.png')], { stdio: 'inherit' });
    console.log(name);
  };
  for (const [name, route] of Object.entries(DEMO)) await take(name, `http://127.0.0.1:8798/hex-launcher/app/index.html#${route}&ownart&lang=en`);
  for (const [name, route] of Object.entries(MOCK)) await take(name, `http://127.0.0.1:8799/hex-launcher/index.html#${route}&lang=en`);
} finally {
  b.close();
  demo.close();
  mock.close();
  fs.rmSync(tmp, { recursive: true, force: true });
}
process.exit(0);
