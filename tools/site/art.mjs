// Makes the art of the demo's games (site/games/<id>/art: hero 1920x1080, square tile, cover, logo, screenshots + thumbnails)
// from screenshots of the games themselves and their own logo files, rendered in headless Chrome. The screenshots were taken
// from the built site with tools/site/cdp.mjs into <src>/shots (they are not in the repo: the results are); fonts come from the build
// cache next to <src> (the -Cache of tools/build-site.ps1), the Freedoom logo is graphics/m_doom.png of Freedoom 0.13.0. Run:
//   node tools/site/art.mjs <art-src folder> [game ...]
// The results are committed; this only needs to run again when the art changes.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { launch } from './cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
if (!process.argv[2]) { console.error('usage: node tools/site/art.mjs <art-src folder: screenshots in shots/, fd-m_doom.png; next to the build cache of tools/build-site.ps1> [game ...]'); process.exit(2); }
const SRC = path.resolve(process.argv[2]);
const only = process.argv.slice(3);
const OUT = (g) => path.join(ROOT, 'site', 'games', g, 'art');
const f = (p) => pathToFileURL(path.join(SRC, p)).href;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hexart-'));
const CACHE = path.dirname(SRC);   // the build cache holds the games' own files (fonts)
const font = (rel) => pathToFileURL(path.join(CACHE, rel)).href;

// fonts from the games themselves (rendered into pictures only)
const EXO = font('git/hextris/style/fonts/Exo2-SemiBold.otf');
const CLEAR = font('git/2048/style/fonts/ClearSans-Bold-webfont.woff');
const BEBAS = font('files/bebas-BebasNeue-Regular.ttf');   // OFL 1.1

const page = (w, h, body, css = '') => `<!doctype html><html><head><meta charset="utf-8"><style>
@font-face { font-family: Exo2; src: url('${EXO}'); }
@font-face { font-family: ClearSans; src: url('${CLEAR}'); font-weight: 700; }
@font-face { font-family: Bebas; src: url('${BEBAS}'); }
html, body { margin: 0; width: ${w}px; height: ${h}px; overflow: hidden; background: transparent; }
.fill { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; display: block; }
.px { image-rendering: pixelated; }
${css}</style></head><body>${body}</body></html>`;

const b = await launch({ port: 9351, width: 1920, height: 1080 });
async function render(file, w, h, html, { transparent = false, jpeg = 88 } = {}) {
  const p = path.join(tmp, 'a.html');
  fs.writeFileSync(p, html);
  await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  if (transparent) await b.send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  await b.go(pathToFileURL(p).href, 150);
  await b.js('document.fonts.ready.then(() => Promise.all([...document.images].map((i) => i.decode().catch(() => {})))).then(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))');
  if (await b.js('typeof window.draw === "function"')) await b.js('window.draw()');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const png = file.endsWith('.png');
  await b.shot(file, png ? {} : { format: 'jpeg', quality: jpeg });
  if (transparent) await b.send('Emulation.setDefaultBackgroundColorOverride');
  console.log('  ' + path.relative(ROOT, file));
}

// a screenshot as a 16:9 picture (optionally a crop of it, x/y/w in source pixels of a 1920x1080 capture)
const shotHtml = (src, crop, extra = '', pixel = false) => {
  const c = crop || { x: 0, y: 0, w: 1920 };
  const k = 1920 / c.w;
  return page(1920, 1080, `<img class="${pixel ? 'px' : ''}" src="${src}" style="position:absolute;left:${-c.x * k}px;top:${-c.y * k}px;width:${1920 * k}px;height:${1080 * k}px">${extra}`);
};
async function shots(g, list, pixel = false) {
  for (const [i, s] of list.entries()) {
    const html = shotHtml(f('shots/' + s.file), s.crop, '', pixel);
    await render(path.join(OUT(g), `shot${i + 1}.jpg`), 1920, 1080, html, { jpeg: 84 });
    await render(path.join(OUT(g), `shot${i + 1}-thumb.jpg`), 480, 270, html.replace('<body>', '<body style="zoom:.25">'), { jpeg: 82 });
  }
}

// the logo on its own (transparent); `inner` is drawn in a box of w x h
const logo = (g, w, h, inner, css) => render(path.join(OUT(g), 'logo.png'), w, h, page(w, h, inner, css), { transparent: true });

// square tile and cover: the hero art (cropped) with the logo on it, a soft shade under the logo
async function tiles(g, { heroHtml, logoHtml, logoCss = '', squareFocus = '50% 50%', coverFocus = '50% 50%', shade = 'rgba(0,0,0,.55)' }) {
  const bg = (w, h, focus) => { const k = Math.max(w / 1920, h / 1080), [fx, fy] = focus.split(' ').map((v) => parseFloat(v) / 100); return `<div style="position:absolute;inset:0;overflow:hidden"><div style="position:absolute;width:1920px;height:1080px;left:${-(1920 * k - w) * fx}px;top:${-(1080 * k - h) * fy}px;transform:scale(${k});transform-origin:0 0">${heroHtml}</div></div>`; };
  const veil = `<div style="position:absolute;inset:0;background:linear-gradient(to top, ${shade} 0%, rgba(0,0,0,0) 55%)"></div>`;
  await render(path.join(OUT(g), 'square.jpg'), 600, 600, page(600, 600, bg(600, 600, squareFocus) + veil + `<div class="lg sq">${logoHtml}</div>`, logoCss), { jpeg: 88 });
  await render(path.join(OUT(g), 'cover.jpg'), 600, 900, page(600, 900, bg(600, 900, coverFocus) + veil + `<div class="lg cv">${logoHtml}</div>`, logoCss), { jpeg: 88 });
}

// the logo picture and its place on the square tile and the cover (widths in px)
const logoImg = (g) => `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
const logoAt = (sq, cv) => `.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.sq{bottom:36px}.sq img{width:${sq}px}.cv{bottom:64px}.cv img{width:${cv}px}`;

const GAMES = {
  async freedoom() {
    const g = 'freedoom';
    // the menu logo (graphics/m_doom.png, cyan = transparent), pixels kept sharp
    const keyed = `<canvas id="c"></canvas><script>
      window.draw = () => { const i = document.getElementById('i'); const k = ${4};
        const s = document.createElement('canvas'); s.width = i.naturalWidth; s.height = i.naturalHeight; const x = s.getContext('2d'); x.drawImage(i, 0, 0);
        const d = x.getImageData(0, 0, s.width, s.height); for (let p = 0; p < d.data.length; p += 4) if (d.data[p] < 40 && d.data[p + 1] > 215 && d.data[p + 2] > 215) d.data[p + 3] = 0; x.putImageData(d, 0, 0);
        const c = document.getElementById('c'); c.width = s.width * k; c.height = s.height * k; const y = c.getContext('2d'); y.imageSmoothingEnabled = false; y.drawImage(s, 0, 0, c.width, c.height); };
    </script><img id="i" src="data:image/png;base64,${fs.readFileSync(path.join(SRC, 'fd-m_doom.png')).toString('base64')}" style="display:none">`;
    await logo(g, 636, 148, keyed, 'canvas{display:block;filter:drop-shadow(0 6px 14px rgba(0,0,0,.6))}');
        // gameplay from the attract demo, without the status bar and the message line
    const hero = shotHtml(f('shots/freedoom-b.png'), { x: 180, y: 52, w: 1560 }, '', true).match(/<body>(.*)<\/body>/s)[1];
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    const lg = `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
    await tiles(g, { heroHtml: hero, logoHtml: lg, squareFocus: '50% 45%', coverFocus: '50% 45%',
      logoCss: '.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.lg img{image-rendering:pixelated}.sq{bottom:44px}.sq img{width:480px}.cv{bottom:70px}.cv img{width:500px}' });
    await shots(g, [{ file: 'freedoom-a.png' }, { file: 'freedoom-d.png' }, { file: 'freedoom-g.png' }], true);
  },

  async hexgl() {
    const g = 'hexgl';
    const word = '<div class="w"><span>HexGL</span></div>';
    const wcss = `.w{width:100%;height:100%;display:grid;place-items:center}.w span{font:400 150px/1 Bebas;letter-spacing:.02em;transform:skewX(-11deg);
      background:linear-gradient(180deg,#ffb07a 0%,#ff7a2d 45%,#f0461b 100%);-webkit-background-clip:text;background-clip:text;color:transparent;
      filter:drop-shadow(0 3px 0 #9c2a0c) drop-shadow(0 10px 22px rgba(0,0,0,.55));padding:0 20px}`;
    await logo(g, 420, 170, word, wcss);
    const hero = `<img class="fill" src="${f('shots/hexglc-4.png')}">`;
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    const lg = `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
    await tiles(g, { heroHtml: `<img class="fill" src="${f('shots/hexglc-2.png')}">`, logoHtml: lg, squareFocus: '50% 60%', coverFocus: '48% 55%',
      logoCss: '.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.sq{bottom:36px}.sq img{width:400px}.cv{bottom:64px}.cv img{width:440px}' });
    await shots(g, [{ file: 'hexglc-2.png' }, { file: 'hexglc-1.png' }, { file: 'hexgl-0.png' }]);
  },

  async hextris() {
    const g = 'hextris';
    const word = '<div class="w">Hextris</div>';
    const wcss = '.w{width:100%;height:100%;display:grid;place-items:center;font:600 132px/1 Exo2;color:#fff;letter-spacing:-.01em;filter:drop-shadow(0 8px 22px rgba(0,0,0,.45))}';
    await logo(g, 560, 170, word, wcss);
    // key art in the game's own colours and shapes: the centre hexagon with blocks landing on its sides
    const C = ['#e74c3c', '#f1c40f', '#3498db', '#2ecc71'];
    const hex = (r, cx, cy) => Array.from({ length: 6 }, (_, i) => { const a = Math.PI / 3 * i + Math.PI / 6; return `${cx + r * Math.cos(a)},${cy + r * Math.sin(a)}`; }).join(' ');
    // a block on side i of ring k: a trapezoid between radius r and r + t
    const block = (i, r, t, col) => {
      const a1 = Math.PI / 3 * i + Math.PI / 6, a2 = a1 + Math.PI / 3, cx = 1290, cy = 540;
      const p = (rr, a) => `${cx + rr * Math.cos(a)},${cy + rr * Math.sin(a)}`;
      return `<polygon points="${p(r, a1)} ${p(r, a2)} ${p(r + t, a2)} ${p(r + t, a1)}" fill="${col}"/>`;
    };
    let blocks = '';
    const stack = [[0, 3], [1, 2], [2, 4], [3, 1], [4, 3], [5, 2]];
    let n = 0;
    for (const [side, h] of stack) for (let k = 0; k < h; k++) blocks += block(side, 150 + k * 46, 40, C[(side * 3 + k * 2 + n++) % 4]);
    const falling = [[1, 380, C[0]], [3, 330, C[2]], [5, 420, C[3]], [0, 470, C[1]], [2, 520, C[0]], [4, 600, C[2]]].map(([s, r, c]) => block(s, r, 40, c)).join('');
    const svg = `<svg width="1920" height="1080" viewBox="0 0 1920 1080" xmlns="http://www.w3.org/2000/svg">
      <defs><radialGradient id="bg" cx="67%" cy="50%" r="75%"><stop offset="0" stop-color="#34495e"/><stop offset=".55" stop-color="#22303d"/><stop offset="1" stop-color="#141b23"/></radialGradient>
      <filter id="glow" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="18"/></filter></defs>
      <rect width="1920" height="1080" fill="url(#bg)"/>
      <polygon points="${hex(470, 1290, 540)}" fill="none" stroke="rgba(255,255,255,.07)" stroke-width="3"/>
      <polygon points="${hex(820, 1290, 540)}" fill="none" stroke="rgba(255,255,255,.04)" stroke-width="3"/>
      <g opacity=".55" filter="url(#glow)">${blocks}</g>
      <g>${blocks}${falling}</g>
      <polygon points="${hex(150, 1290, 540)}" fill="#2c3e50" stroke="#bdc3c7" stroke-width="0"/>
      <polygon points="${hex(104, 1290, 540)}" fill="#22313f"/>
    </svg>`;
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, svg));
    const lg = `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
    await tiles(g, { heroHtml: svg, logoHtml: lg, squareFocus: '67% 50%', coverFocus: '67% 50%', shade: 'rgba(10,14,20,.7)',
      logoCss: '.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.sq{bottom:40px}.sq img{width:420px}.cv{bottom:70px}.cv img{width:460px}' });
    await shots(g, [{ file: 'hextris-8.png' }, { file: 'hextris-5.png' }, { file: 'hextris-1.png', crop: { x: 160, y: 0, w: 1600 } }]);
  },

  async '2048'() {
    const g = '2048';
    const TILE = { 2: ['#eee4da', '#776e65'], 4: ['#ede0c8', '#776e65'], 8: ['#f2b179', '#f9f6f2'], 16: ['#f59563', '#f9f6f2'], 32: ['#f67c5f', '#f9f6f2'], 64: ['#f65e3b', '#f9f6f2'],
      128: ['#edcf72', '#f9f6f2'], 256: ['#edcc61', '#f9f6f2'], 512: ['#edc850', '#f9f6f2'], 1024: ['#edc53f', '#f9f6f2'], 2048: ['#edc22e', '#f9f6f2'] };
    const t = (v, size, fs) => `<div style="width:${size}px;height:${size}px;border-radius:${size * 0.06}px;background:${TILE[v][0]};color:${TILE[v][1]};display:grid;place-items:center;font:700 ${fs}px/1 ClearSans;${v === 2048 ? 'box-shadow:0 0 60px 18px rgba(243,215,116,.55),inset 0 0 0 1px rgba(255,255,255,.3);' : ''}">${v}</div>`;
    await logo(g, 300, 300, `<div style="padding:20px">${t(2048, 260, 82)}</div>`, '');
    const vals = [[2, 4, 8, 16], [4, 32, 64, 8], [128, 256, 512, 4], [2048, 1024, 16, 2]];
    const board = `<div style="display:grid;grid-template-columns:repeat(4,200px);gap:24px;padding:24px;border-radius:18px;background:#bbada0;box-shadow:0 60px 120px rgba(0,0,0,.55)">${vals.flat().map((v) => t(v, 200, v >= 1024 ? 62 : v >= 128 ? 76 : 90)).join('')}</div>`;
    const heroHtml = `<div style="position:absolute;inset:0;background:radial-gradient(ellipse 70% 80% at 66% 48%, #4a3c2c 0%, #2a2119 50%, #15110d 100%)"></div>
      <div style="position:absolute;left:1240px;top:520px;transform:translate(-50%,-50%) perspective(1600px) rotateX(48deg) rotateZ(-28deg) scale(1.08)">${board}</div>
      <div style="position:absolute;inset:0;background:radial-gradient(ellipse 50% 45% at 62% 60%, rgba(237,194,46,.16), rgba(0,0,0,0) 70%)"></div>`;
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, heroHtml));
    const lg = `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
    await tiles(g, { heroHtml, logoHtml: lg, squareFocus: '64% 50%', coverFocus: '64% 50%', shade: 'rgba(15,12,9,.8)',
      logoCss: '.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.sq{bottom:30px}.sq img{width:190px}.cv{bottom:60px}.cv img{width:230px}' });
    await shots(g, [{ file: '2048-139.png', crop: { x: 260, y: 0, w: 1400 } }, { file: '2048-104.png', crop: { x: 260, y: 0, w: 1400 } }, { file: '2048-69.png', crop: { x: 260, y: 0, w: 1400 } }]);
  },

  async adarkroom() {
    const g = 'adarkroom';
    const word = '<div class="w">A Dark Room</div>';
    const wcss = `.w{width:100%;height:100%;display:grid;place-items:center;font:400 104px/1 "Times New Roman",Times,serif;color:#f1e9dc;letter-spacing:.01em;
      text-shadow:0 0 28px rgba(255,150,60,.55),0 0 2px rgba(255,220,180,.8),0 6px 18px rgba(0,0,0,.7)}`;
    await logo(g, 640, 160, word, wcss);
    const lines = ['the fire is dead.', 'the room is freezing.', 'the fire is burning.', 'the room is warm.', 'the wind howls outside.', 'a ragged stranger stumbles through the door and collapses in the corner.', 'the light from the fire spills from the windows, out into the dark.'];
    const text = lines.map((l, i) => `<p style="margin:0 0 26px;opacity:${(0.85 - i * 0.1).toFixed(2)}">${l}</p>`).join('');
    const embers = Array.from({ length: 46 }, (_, i) => { const x = 980 + ((i * 397) % 760) - 200, y = 1080 - ((i * 211) % 760), s = 2 + (i % 4); return `<i style="position:absolute;left:${x}px;top:${y}px;width:${s}px;height:${s}px;border-radius:50%;background:rgba(255,${150 + (i % 5) * 18},70,${(0.25 + (i % 5) * 0.12).toFixed(2)});box-shadow:0 0 ${s * 4}px rgba(255,140,40,.6)"></i>`; }).join('');
    const heroHtml = `<div style="position:absolute;inset:0;background:#0b0907"></div>
      <div style="position:absolute;inset:0;background:radial-gradient(ellipse 55% 60% at 68% 108%, rgba(255,128,40,.62) 0%, rgba(190,70,20,.32) 32%, rgba(60,20,8,.12) 60%, rgba(0,0,0,0) 80%)"></div>
      <div style="position:absolute;inset:0;background:radial-gradient(ellipse 22% 26% at 68% 100%, rgba(255,214,150,.55), rgba(255,140,50,0) 70%)"></div>
      ${embers}
      <div style="position:absolute;left:1180px;top:170px;width:560px;font:italic 34px/1.35 'Times New Roman',Times,serif;color:#d9cbb6">${text}</div>`;
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, heroHtml));
    const lg = `<img src="${pathToFileURL(path.join(OUT(g), 'logo.png')).href}">`;
    await tiles(g, { heroHtml, logoHtml: lg, squareFocus: '68% 70%', coverFocus: '68% 60%', shade: 'rgba(8,6,5,.75)',
      logoCss: '.lg{position:absolute;left:0;right:0;display:flex;justify-content:center}.sq{bottom:44px}.sq img{width:470px}.cv{bottom:80px}.cv img{width:500px}' });
    await shots(g, [{ file: 'adr-dark.png', crop: { x: 440, y: 0, w: 1040 } }, { file: 'adr-light.png', crop: { x: 440, y: 0, w: 1040 } }, { file: 'adr-dark-room.png', crop: { x: 440, y: 0, w: 1040 } }]);
  },
  async underrun() {
    const g = 'underrun';
    const word = '<div class="w">UNDERRUN</div>';
    const wcss = `.w{width:100%;height:100%;display:grid;place-items:center;font:400 150px/1 Bebas;letter-spacing:.12em;color:#ffd9b0;text-shadow:0 0 34px rgba(255,110,30,.75),0 0 3px rgba(255,200,140,.8),0 8px 20px rgba(0,0,0,.7)}`;
    await logo(g, 720, 180, word, wcss);
    const hero = shotHtml(f('shots/underrun-2.jpg'), { x: 60, y: 200, w: 1480 }, '', true).match(/<body>(.*)<\/body>/s)[1].replace('style="', 'style="filter:brightness(1.7) contrast(1.02) saturate(1.05);');
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    await tiles(g, { heroHtml: hero, logoHtml: logoImg(g), squareFocus: '72% 60%', coverFocus: '66% 55%', logoCss: logoAt(500, 520) });
    await shots(g, [{ file: 'underrun-2.jpg' }, { file: 'underrun-1.jpg' }, { file: 'underrun-3.jpg', crop: { x: 200, y: 240, w: 1400 } }], true);
  },

  async radiusraid() {
    const g = 'radiusraid';
    await logo(g, 760, 170, '<div class="w">RADIUS RAID</div>', '.w{width:100%;height:100%;display:grid;place-items:center;font:600 116px/1 Exo2;letter-spacing:.04em;color:#fff;text-shadow:0 0 40px rgba(60,220,255,.6),0 6px 18px rgba(0,0,0,.6)}');
    // key art in the game's own shapes: ringed enemies closing in on the ship
    const ring = (x, y, r, c, o = 1) => `<g transform="translate(${x} ${y})" fill="none" stroke="${c}" opacity="${o}"><circle r="${r}" stroke-width="${r * 0.16}"/><circle r="${r * 0.58}" stroke-width="${r * 0.13}" stroke-dasharray="${r * 0.9} ${r * 0.32}"/><circle r="${r * 0.2}" fill="${c}" stroke="none"/></g>`;
    const all = [[1500, 200, 62, '#22d3dd'], [1730, 420, 44, '#22d3dd'], [980, 210, 50, '#7c6bff'], [820, 560, 70, '#22d3dd', 0.8], [1640, 800, 78, '#ff5a7a'], [1060, 900, 46, '#ffb03a'], [640, 260, 34, '#22d3dd', 0.5], [1830, 170, 30, '#7c6bff', 0.6], [420, 780, 40, '#ff5a7a', 0.35]].map((a) => ring(...a)).join('');
    const shot = Array.from({ length: 7 }, (_, i) => `<path d="M${1290 + 24 + i * 26} ${540 - 44 - i * 42}l9 -15" stroke="#fff" stroke-width="7" stroke-linecap="round" opacity="${1 - i * 0.09}"/>`).join('');
    const svg = `<svg width="1920" height="1080" viewBox="0 0 1920 1080" xmlns="http://www.w3.org/2000/svg"><defs><radialGradient id="bg" cx="67%" cy="50%" r="70%"><stop offset="0" stop-color="#2b2e33"/><stop offset=".5" stop-color="#17191c"/><stop offset="1" stop-color="#08090a"/></radialGradient><pattern id="p" width="12" height="12" patternUnits="userSpaceOnUse"><path d="M0 12L12 0" stroke="#fff" stroke-opacity=".025" stroke-width="2"/></pattern><filter id="b" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="16"/></filter></defs>
      <rect width="1920" height="1080" fill="url(#bg)"/><rect width="1920" height="1080" fill="url(#p)"/><g filter="url(#b)" opacity=".7">${all}</g>${all}${shot}
      <g fill="#7dff5a"><circle cx="1290" cy="520" r="22"/><circle cx="1270" cy="554" r="22"/><circle cx="1310" cy="554" r="22"/></g></svg>`;
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, svg));
    await tiles(g, { heroHtml: svg, logoHtml: logoImg(g), squareFocus: '70% 40%', coverFocus: '70% 50%', shade: 'rgba(6,7,8,.8)', logoCss: logoAt(500, 520) });
    const crop = { x: 242, y: 10, w: 1436 };
    await shots(g, [{ file: 'radiusraid-8.jpg', crop }, { file: 'radiusraid-2.jpg', crop: { ...crop, y: 262 } }, { file: 'radiusraid-6.jpg', crop }]);
  },

  async spacehuggers() {
    const g = 'spacehuggers';
    await logo(g, 760, 170, '<div class="w">SPACE HUGGERS</div>', '.w{width:100%;height:100%;display:grid;place-items:center;white-space:nowrap;font:400 150px/1 Bebas;letter-spacing:.01em;color:#fff;text-shadow:0 5px 0 #000,0 0 5px #000,0 10px 26px rgba(0,0,0,.6)}');
    const hero = shotHtml(f('shots/sp-01.jpg'), { x: 0, y: 40, w: 1640 }, '', true).match(/<body>(.*)<\/body>/s)[1];
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    await tiles(g, { heroHtml: hero, logoHtml: logoImg(g), squareFocus: '60% 50%', coverFocus: '52% 50%', shade: 'rgba(0,0,0,.7)', logoCss: logoAt(500, 520) });
    await shots(g, [{ file: 'sp-01.jpg' }, { file: 'sp-21.jpg' }, { file: 'sp-11.jpg' }], true);
  },

  async onoff() {
    const g = 'onoff';
    // the title as the game draws it: ON solid, OFF faint
    const src = `data:image/jpeg;base64,${fs.readFileSync(path.join(SRC, 'shots/onoff-0.jpg')).toString('base64')}`;
    await logo(g, 640, 160, `<canvas id="c" width="640" height="160"></canvas><img id="i" src="${src}" style="display:none"><script>
      window.draw = () => { const x = document.getElementById('c').getContext('2d'); x.drawImage(document.getElementById('i'), 474, 238, 972, 243, 0, 0, 640, 160); const d = x.getImageData(0, 0, 640, 160);
        for (let p = 0; p < d.data.length; p += 4) { const l = d.data[p]; d.data[p] = d.data[p + 1] = d.data[p + 2] = 255; d.data[p + 3] = l < 215 ? Math.min(255, (255 - l) * 1.25) : l < 248 ? 110 : 0; } x.putImageData(d, 0, 0); };</script>`, 'canvas{display:block}');
    const hero = shotHtml(f('shots/onoff-l15.jpg'), { x: 200, y: 20, w: 1250 }, '<div style="position:absolute;left:1300px;top:0;width:620px;height:150px;background:#333"></div><div style="position:absolute;left:0;top:0;width:420px;height:150px;background:#333"></div>').match(/<body>(.*)<\/body>/s)[1];
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    const guy = shotHtml(f('shots/onoff-l15.jpg'), { x: 720, y: 50, w: 480 }).match(/<body>(.*)<\/body>/s)[1];
    await tiles(g, { heroHtml: guy, logoHtml: logoImg(g), squareFocus: '50% 0%', coverFocus: '50% 0%', shade: 'rgba(20,20,20,.75)', logoCss: logoAt(430, 470) });
    await shots(g, [{ file: 'onoff-l11.jpg' }, { file: 'onoff-l3.jpg' }, { file: 'onoff-l22.jpg' }]);
  },

  async mah() {
    const g = 'mah';
    await logo(g, 420, 180, '<div class="w">Mah</div>', '.w{width:100%;height:100%;display:grid;place-items:center;font:600 150px/1 Exo2;color:#fff;letter-spacing:.01em;text-shadow:0 8px 24px rgba(0,0,0,.6)}');
    const hero = shotHtml(f('shots/mah-2.jpg'), { x: 300, y: 130, w: 1420 }).match(/<body>(.*)<\/body>/s)[1];
    await render(path.join(OUT(g), 'hero.jpg'), 1920, 1080, page(1920, 1080, hero));
    await tiles(g, { heroHtml: hero, logoHtml: logoImg(g), squareFocus: '45% 40%', coverFocus: '45% 40%', shade: 'rgba(8,18,26,.85)', logoCss: logoAt(360, 400) });
    await shots(g, [{ file: 'mah-2.jpg' }, { file: 'mah-1.jpg' }, { file: 'mah-2.jpg', crop: { x: 480, y: 250, w: 900 } }]);
  },
};

try {
  for (const [g, fn] of Object.entries(GAMES)) { if (only.length && !only.includes(g)) continue; console.log(g); await fn(); }
} finally { b.close(); }
process.exit(0);
