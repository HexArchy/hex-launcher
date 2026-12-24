// Pictures and the hero video of the public site, made from the built site (tools/build-site.ps1) in headless Chrome:
//   site/src/assets: favicon-32.png, apple-touch-icon.png, hero-poster.webp, hero.mp4, hero.webm (the
//   small-screen intro), and docs/media: social-preview.png (1280x640, also the site's og.png: the build copies it), hero.mp4, hero.gif (the README).
// The video is the demo itself: Home, a few covers, Play, the launch, Freedoom running, hold Esc, the return.
// and views/*.webp, the large pictures of the page in both languages and two sizes.
//   node tools/site/media.mjs <built site> [icons|og|views|video ...]       (ffmpeg on PATH)
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { serve, launch } from './cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const DIST = path.resolve(process.argv[2] || 'site/dist');
const want = new Set(process.argv.slice(3).length ? process.argv.slice(3) : ['icons', 'og', 'views', 'video']);
const ASSETS = path.join(ROOT, 'site', 'src', 'assets');
const MEDIA = path.join(ROOT, 'docs', 'media');
const PORT = 8797;
const SITE = `http://127.0.0.1:${PORT}/hex-launcher/`;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hexmedia-'));
const ff = (...a) => execFileSync('ffmpeg', ['-loglevel', 'error', '-y', ...a], { stdio: 'inherit' });
const logo = fs.readFileSync(path.join(ASSETS, 'logo.svg'), 'utf8');
const logoUrl = 'data:image/svg+xml;base64,' + Buffer.from(logo).toString('base64');

const srv = await serve(DIST, { port: PORT });
const b = await launch({ port: 9352, width: 1920, height: 1080, args: ['--lang=en-US', '--accept-lang=en-US'] });
await b.send('Emulation.setLocaleOverride', { locale: 'en-US' });
const size = (w, h, scale = 1) => b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: scale, mobile: false });
const html = async (w, h, body, { transparent = false } = {}) => {
  const f = path.join(tmp, 'p.html');
  fs.writeFileSync(f, `<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;width:${w}px;height:${h}px;overflow:hidden;background:${transparent ? 'transparent' : '#0b0d12'}}</style></head><body>${body}</body></html>`);
  await size(w, h);
  if (transparent) await b.send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  await b.go(pathToFileURL(f).href, 200);
  await b.js('document.fonts.ready.then(() => Promise.all([...document.images].map((i) => i.decode().catch(() => {}))))');
};
const done = async () => b.send('Emulation.setDefaultBackgroundColorOverride');
// the demo at Home with the first game selected, in English, without the site around it
const openDemo = async (w, h, settle = 2500) => {
  await size(w, h);
  await b.go(SITE + 'app/index.html#lang=en&ownart', settle);   // no commercial artwork in the repository
};

try {
  if (want.has('icons')) {
    console.log('icons');
    await html(32, 32, `<img src="${logoUrl}" style="display:block;width:32px;height:32px">`, { transparent: true });
    await b.shot(path.join(ASSETS, 'favicon-32.png'));
    await done();
    await html(180, 180, `<div style="width:180px;height:180px;display:grid;place-items:center;background:#0b0d12"><img src="${logoUrl}" style="width:124px;height:124px"></div>`);
    await b.shot(path.join(ASSETS, 'apple-touch-icon.png'));
  }

  if (want.has('og')) {
    console.log('social preview');
    await openDemo(1920, 1080, 3500);
    const home = path.join(tmp, 'home.png');
    await b.shot(home);
    ff('-i', home, '-vf', 'scale=1600:900:flags=lanczos', '-c:v', 'libwebp', '-quality', '76', '-compression_level', '6', path.join(ASSETS, 'hero-poster.webp'));
    const homeUrl = 'data:image/png;base64,' + fs.readFileSync(home).toString('base64');
    const font = "'Segoe UI Variable Display','Segoe UI',system-ui,sans-serif";
    await html(1280, 640, `
      <div style="position:absolute;inset:0;background:radial-gradient(ellipse 70% 90% at 80% 40%, #1b2030 0%, #0b0d12 70%)"></div>
      <img src="${homeUrl}" style="position:absolute;left:560px;top:86px;width:900px;height:506px;border-radius:22px;box-shadow:0 40px 100px rgba(0,0,0,.7),0 0 0 1px rgba(255,255,255,.1)">
      <div style="position:absolute;left:72px;top:0;bottom:0;width:440px;display:flex;flex-direction:column;justify-content:center;font-family:${font};color:#fff">
        <img src="${logoUrl}" style="width:76px;height:76px;margin-bottom:30px">
        <div style="font-size:60px;font-weight:700;letter-spacing:-.03em;line-height:1">Hex Launcher</div>
        <div style="margin-top:18px;font-size:29px;line-height:1.25;color:#c9ceda;letter-spacing:-.01em">All your games on one calm screen</div>
        <div style="margin-top:34px;font-size:19px;color:#8a91a0">Free and open source (GPL-3.0)<br>Windows · macOS · Linux</div>
      </div>`);
    await b.shot(path.join(MEDIA, 'social-preview.png'));
  }

  if (want.has('views')) {
    console.log('views');
    const dir = path.join(ASSETS, 'views');
    fs.mkdirSync(dir, { recursive: true });
    const VIEWS = { library: 'library/all', sofa: 'home/custom:hexgl&pad', next: 'whatplay&pad&keys=ArrowRight', year: 'stats&year=' + new Date(Date.now() - 334 * 864e5).getFullYear(), child: 'home/custom:hextris', idle: 'home/custom:freedoom&idle' };
    await size(1920, 1080);
    for (const lang of ['en', 'ru']) for (const [name, route] of Object.entries(VIEWS)) {
      await b.go(SITE + '404.html', 100);
      await b.js('localStorage.clear(); sessionStorage.clear(); true');
      if (name === 'child') {
        await b.js(`sessionStorage.setItem('hexdemo.family.v1', JSON.stringify({ profiles: [{ id: 'default', name: '', active: false }, { id: 'kid', name: 'Sam', active: true }], pins: [['default', '1234']],
          kids: [['kid', { games: ['hextris', '2048', 'hexgl', 'mah', 'spacehuggers', 'onoff'].map((k) => 'custom:' + k), minutes: 60, until: null, freeMinutes: null, freeUntil: null, freeDays: 96 }]], enter: false, hidden: false, used: 18 })); true`);
      }
      await b.go(SITE + `app/index.html#${route}&ownart&lang=${lang}`, 6000);
      const raw = path.join(tmp, 'v.png');
      await b.shot(raw);
      for (const w of [1600, 800]) ff('-i', raw, '-vf', `scale=${w}:-2:flags=lanczos`, '-c:v', 'libwebp', '-quality', '80', '-compression_level', '6', path.join(dir, `${name}-${lang}-${w}.webp`));
    }
    await b.js('localStorage.clear(); sessionStorage.clear(); true');
  }

  if (want.has('video')) {
    console.log('video');
    await openDemo(1920, 1080, 500);
    await b.js('localStorage.clear(); true');   // the seeded library: play times as shipped
    await openDemo(1920, 1080, 3500);
    // every frame the compositor makes, with its time; written out at a constant 30 fps afterwards
    const frames = [];
    const dir = path.join(tmp, 'f');
    fs.mkdirSync(dir);
    let stopAt = Infinity;   // frames arrive a little late: the cut is by their own time stamps
    b.on('Page.screencastFrame', (p) => {
      b.send('Page.screencastFrameAck', { sessionId: p.sessionId });
      if (p.metadata.timestamp > stopAt) return;
      const f = path.join(dir, String(frames.length).padStart(5, '0') + '.jpg');
      fs.writeFileSync(f, Buffer.from(p.data, 'base64'));
      frames.push({ f, t: p.metadata.timestamp });
    });
    await b.send('Page.startScreencast', { format: 'jpeg', quality: 92, maxWidth: 1920, maxHeight: 1080, everyNthFrame: 1 });
    // the page only paints on change: a 1 px element blinking off-screen keeps frames coming while the picture holds still
    await b.js(`(() => { const d = document.createElement('div'); d.style.cssText = 'position:fixed;left:-2px;top:0;width:1px;height:1px;background:#000;will-change:opacity'; document.body.append(d); let o = 0; (function t() { o = 1 - o; d.style.opacity = o; requestAnimationFrame(t); })(); return true; })()`);
    await b.sleep(1400);
    for (const k of ['ArrowRight', 'ArrowRight', 'ArrowRight']) await b.key(k, 1100);
    for (const k of ['ArrowLeft', 'ArrowLeft', 'ArrowLeft']) await b.key(k, 260);
    await b.sleep(900);
    await b.key('Enter', 0);
    // the launch, then Freedoom's own attract demo
    for (let i = 0; i < 80; i++) { if (await b.js('!!window.__hexDemoPlaying')) break; await b.sleep(100); }
    const tReveal = frames.at(-1).t;
    await b.sleep(8500);
    const tEsc = frames.at(-1).t;
    await b.keyDown('Escape');
    await b.sleep(1100);
    await b.keyUp('Escape');
    stopAt = frames.at(-1).t + 5.6;   // the return, then a moment of Home (in the browser's own clock)
    await b.sleep(7000);
    await b.send('Page.stopScreencast');
    const gaps = frames.slice(1).map((x, i) => [i, x.t - frames[i].t]).filter((g) => g[1] > 0.1);
    if (gaps.length) console.log('  gaps: ' + gaps.map((g) => `#${g[0]} ${g[1].toFixed(2)} s`).join(', '));
    console.log(`  ${frames.length} frames in ${(frames.at(-1).t - frames[0].t).toFixed(1)} s`);
    const list = frames.map((x, i) => `file '${x.f.replace(/\\/g, '/')}'\nduration ${((frames[i + 1] ? frames[i + 1].t : x.t + 1 / 30) - x.t).toFixed(4)}`).join('\n') + `\nfile '${frames.at(-1).f.replace(/\\/g, '/')}'\n`;
    const cat = path.join(tmp, 'frames.txt');
    fs.writeFileSync(cat, list);
    const src = ['-f', 'concat', '-safe', '0', '-i', cat];
    const fade = (n) => `fps=30,fade=t=in:st=0:d=0.4,fade=t=out:st=${n}:d=0.5`;
    const len = frames.at(-1).t - frames[0].t;
    const out = len - 0.5;
    ff(...src, '-vf', fade(out) + ',scale=1920:1080:flags=lanczos:out_range=tv,format=yuv420p', '-color_range', 'tv', '-c:v', 'libx264', '-preset', 'slow', '-crf', '27', '-movflags', '+faststart', '-an', path.join(MEDIA, 'hero.mp4'));
    // the site's own copies (the intro on small screens): smaller
    ff(...src, '-vf', fade(out) + ',scale=960:540:flags=lanczos:out_range=tv,format=yuv420p', '-color_range', 'tv', '-c:v', 'libx264', '-preset', 'slow', '-crf', '29', '-movflags', '+faststart', '-an', path.join(ASSETS, 'hero.mp4'));
    ff(...src, '-vf', fade(out) + ',scale=960:540:flags=lanczos:out_range=tv,format=yuv420p', '-color_range', 'tv', '-c:v', 'libvpx-vp9', '-crf', '44', '-b:v', '0', '-row-mt', '1', '-deadline', 'good', '-an', path.join(ASSETS, 'hero.webm'));
    // the README GIF (under 8 MB): 600 px wide, 8 fps, one shared palette, ordered dither; Freedoom's title screen and part of
    // its gameplay are left out (the noisiest frames)
    const r = tReveal - frames[0].t, e = tEsc - frames[0].t;
    const cut = `select='not(between(t,${(r + 0.9).toFixed(2)},${(r + 3.1).toFixed(2)})+between(t,${(e - 3.2).toFixed(2)},${(e - 0.4).toFixed(2)}))',setpts=N/FRAME_RATE/TB`;
    const pal = path.join(tmp, 'pal.png');
    ff('-i', path.join(MEDIA, 'hero.mp4'), '-vf', cut + ',fps=8,scale=600:-1:flags=lanczos,palettegen=max_colors=96:stats_mode=diff', pal);
    ff('-i', path.join(MEDIA, 'hero.mp4'), '-i', pal, '-lavfi', '[0]' + cut + ',fps=8,scale=600:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle', path.join(MEDIA, 'hero.gif'));
    for (const f of ['hero.mp4', 'hero.gif']) console.log(`  docs/media/${f}: ${(fs.statSync(path.join(MEDIA, f)).size / 1048576).toFixed(1)} MB`);
    for (const f of ['hero.mp4', 'hero.webm']) console.log(`  site/src/assets/${f}: ${(fs.statSync(path.join(ASSETS, f)).size / 1048576).toFixed(1)} MB`);
  }
} finally {
  b.close();
  srv.close();
  setTimeout(() => fs.rmSync(tmp, { recursive: true, force: true }), 2000);
}
setTimeout(() => process.exit(0), 2500);
