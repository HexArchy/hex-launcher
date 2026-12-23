// Pictures of the plain Windows installer and of the macOS disk image, made from the material of crates/hex-setup.
// Needs Windows, ffmpeg and Edge; the results are committed, so a build does not need any of it.
//   node tools/installer-art.mjs <path of studio.exe> <empty work folder>
// (cargo build -p hex-setup --example studio)
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";

const [studio, work] = process.argv.slice(2).map((p) => path.resolve(p));
const app = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../crates/hex-app");
const run = (exe, ...a) => execFileSync(exe, a, { stdio: ["ignore", "ignore", "inherit"] });
const ffmpeg = (...a) => run("ffmpeg", "-v", "error", "-y", ...a);
const at = (n) => path.join(work, n);
const to = (n) => path.join(app, "installer", n);

run(studio, "art", work, "--scale", "2");
// NSIS: twice the nominal size, the pages scale it to the monitor
ffmpeg("-i", at("side.png"), "-vf", "crop=752:1440:904:0,scale=328:628:flags=lanczos", "-pix_fmt", "bgr24", to("side.bmp"));
ffmpeg("-f", "lavfi", "-i", "color=white:s=300x114,format=rgb24", "-i", path.join(app, "icons/icon.png"), "-filter_complex", "[1]scale=62:62:flags=lanczos[i];[0][i]overlay=218:26,lutrgb=r=if(gt(val\\,248)\\,255\\,val):g=if(gt(val\\,248)\\,255\\,val):b=if(gt(val\\,248)\\,255\\,val)", "-frames:v", "1", "-pix_fmt", "bgr24", to("header.bmp"));

// the update inside Hex (ui/js/parts/update.js): the same picture as the installer's, one for every piece the download lights
run(studio, "update", work, "--scale", "2");
for (const n of [0, 1, 2, 3]) ffmpeg("-i", at(`update-${n}.png`), "-c:v", "libwebp", "-quality", "84", "-compression_level", "6", "-preset", "photo", path.join(app, `ui/media/update-${n}.webp`));

// macOS: Finder writes the names under the icons in black (light look) or in white (dark look), whatever the picture is. Both stand on a
// floor with soft light on it, a grey (about #777) on which black and white are read equally well; `readable` below holds it to that.
const html = `<style>*{margin:0}body{width:660px;height:400px;overflow:hidden;background:url(${pathToFileURL(at("room.png"))}) center -74px/860px 484px}
i{position:absolute;inset:0}
.floor{background:linear-gradient(#777a8300 172px,#777a8338 196px,#777a83b8 218px,#777a83 234px,#777a83 264px,#777a83c0 288px,#777a8358 330px,#777a8300 392px);-webkit-mask-image:linear-gradient(90deg,#0002,#0007 6%,#000d 11%,#000 16%,#000 84%,#000d 89%,#0007 94%,#0002)}
.pool{background:radial-gradient(ellipse 74px 9px at 180px 226px,#0a0b0f80,#0a0b0f38 45%,#0a0b0f00),radial-gradient(ellipse 74px 9px at 480px 226px,#0a0b0f80,#0a0b0f38 45%,#0a0b0f00)}
svg{position:absolute;left:304px;top:144px}</style><i class="floor"></i><i class="pool"></i>
<svg width="52" height="52" fill="none" stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" opacity=".62"><path d="M4 26h42M32 12l14 14-14 14"/></svg>`;
fs.writeFileSync(at("dmg.html"), html);
const edge = ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"].find((p) => fs.existsSync(p));
const tiffs = [1, 2].map((k) => {
  run(edge, "--headless=new", "--disable-gpu", "--hide-scrollbars", `--user-data-dir=${at("edge")}`, `--force-device-scale-factor=${k}`, "--window-size=660,400", `--screenshot=${at(`dmg${k}.png`)}`, pathToFileURL(at("dmg.html")).href);
  ffmpeg("-i", at(`dmg${k}.png`), "-vf", `crop=${660 * k}:${400 * k}:0:0`, "-pix_fmt", "rgb24", "-compression_algo", "lzw", at(`dmg${k}.tiff`));
  return fs.readFileSync(at(`dmg${k}.tiff`));
});
readable(at("dmg1.png"));
fs.writeFileSync(to("dmg.tiff"), both(tiffs));

/** Black and white both reach 4:1 everywhere a name can stand. */
function readable(png) {
  for (const x of [105, 405]) {
    const px = execFileSync("ffmpeg", ["-v", "error", "-i", png, "-vf", `crop=150:24:${x}:238`, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    const lum = [];
    for (let i = 0; i < px.length; i += 3) lum.push([0.2126, 0.7152, 0.0722].reduce((a, w, c) => { const v = px[i + c] / 255; return a + w * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4); }, 0));
    const [lo, hi] = [Math.min(...lum), Math.max(...lum)];
    console.log(`names at ${x + 75}: white ${(1.05 / (hi + 0.05)).toFixed(1)}:1, black ${((lo + 0.05) / 0.05).toFixed(1)}:1`);
    if (1.05 / (hi + 0.05) < 4 || (lo + 0.05) / 0.05 < 4) throw new Error("a name would be hard to read on the disk image");
  }
}

/** One TIFF with both sizes, 72 and 144 dots per inch: Finder takes the one that fits the screen (what `tiffutil -cathidpicheck` makes). */
function both(files) {
  const parts = [];
  let size = 8;
  const links = [];
  files.forEach((b, n) => {
    if (b.toString("latin1", 0, 4) !== "II*\0") throw new Error("little-endian TIFF expected");
    const base = size;
    const len = { 1: 1, 2: 1, 3: 2, 4: 4, 5: 8 };
    const dir = b.readUInt32LE(4);
    const count = b.readUInt16LE(dir);
    for (let i = 0; i < count; i++) {
      const e = dir + 2 + i * 12;
      const [tag, type, num] = [b.readUInt16LE(e), b.readUInt16LE(e + 2), b.readUInt32LE(e + 4)];
      const far = len[type] * num > 4;
      const p = far ? b.readUInt32LE(e + 8) : e + 8;
      if (tag === 282 || tag === 283) {
        b.writeUInt32LE(72 * (n + 1), p);
        b.writeUInt32LE(1, p + 4);
      }
      // where the strips are
      if (tag === 273) for (let k = 0; k < num; k++) b.writeUInt32LE(b.readUInt32LE(p + k * 4) + base, p + k * 4);
      if (far) b.writeUInt32LE(p + base, e + 8);
    }
    links.push([base + dir, base + dir + 2 + count * 12]);
    const pad = Buffer.alloc((4 - (b.length % 4)) % 4);
    parts.push(b, pad);
    size += b.length + pad.length;
  });
  const out = Buffer.concat([Buffer.from([0x49, 0x49, 42, 0, 0, 0, 0, 0]), ...parts]);
  out.writeUInt32LE(links[0][0], 4);
  out.writeUInt32LE(links[1][0], links[0][1]);
  return out;
}
