// docs/media/launchers.svg: the names of what Hex finds, for the READMEs. Names only: the owners of the logos do not want them in a row
// with others (partner.steamgames.com/doc/marketing/branding). The full table with the systems is in the README; keep both the same.
//   node tools/site/launchers.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const MEDIA = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../docs/media');
/** Rows, the best known first: size of the letters, then the names. */
export const ROWS = [
  [23, ['Steam', 'Epic Games', 'GOG', 'EA app', 'Riot', 'Xbox']],
  [23, ['Battle.net', 'Ubisoft Connect', 'Rockstar', 'itch.io', 'Amazon Games']],
  [18, ['Heroic', 'Lutris', 'CrossOver', 'Hydra', 'Prism Launcher', 'Minecraft', 'Roblox']],
  [18, ['VK Play', 'HoYoPlay', 'Wargaming', 'Lesta', 'Humble', 'IndieGala', 'Game Jolt', 'Legacy']],
  [18, ['RetroArch', 'Dolphin', 'PCSX2', 'DuckStation', 'PPSSPP', 'RPCS3', 'Cemu', 'Ryujinx']],
];
// dark pills on both themes of GitHub: a <picture> with two files does not survive its Markdown inside a link
const BIG = ['#1f242d', '#39414d', '#f3f5f8'], SMALL = ['#1a1f27', '#2b323c', '#b4bdc8'];
const W = 880, GAP = 10;
// the reader's own font draws the letters, so every name gets its width told (textLength) and none can leave its pill
const NARROW = /[iljtfrI.: ]/, WIDE = /[mwMWGOQ&]/;
const width = (s, size) => [...s].reduce((w, c) => w + size * (NARROW.test(c) ? 0.33 : WIDE.test(c) ? 0.8 : /[A-Z0-9]/.test(c) ? 0.64 : 0.545), 0);

let y = 4, out = '';
for (const [size, names] of ROWS) {
  const [fill, line, text] = size > 20 ? BIG : SMALL, h = Math.round(size * 2), pad = size * 0.75;
  const w = names.map((n) => width(n, size) + 2 * pad);
  let x = (W - w.reduce((a, b) => a + b, 0) - GAP * (names.length - 1)) / 2;
  if (x < 2) throw new Error(`too wide: ${names.join(', ')} (${Math.round(x)})`);
  names.forEach((n, i) => {
    out += `<rect x="${x.toFixed(1)}" y="${y}" width="${w[i].toFixed(1)}" height="${h}" rx="${h / 2}" fill="${fill}" stroke="${line}"/>`
      + `<text x="${(x + w[i] / 2).toFixed(1)}" y="${(y + h / 2 + size * 0.35).toFixed(1)}" font-size="${size}" fill="${text}" textLength="${(w[i] - 2 * pad).toFixed(1)}">${n}</text>\n`;
    x += w[i] + GAP;
  });
  y += h + 12;
}
fs.writeFileSync(path.join(MEDIA, 'launchers.svg'), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${y - 8}" font-family="-apple-system, 'Segoe UI', Roboto, 'Noto Sans', Helvetica, Arial, sans-serif" font-weight="600" text-anchor="middle">\n${out}</svg>\n`);
