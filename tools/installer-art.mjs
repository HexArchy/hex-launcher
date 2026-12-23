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

// macOS: Finder writes the names under the icons in black or in white, whatever the picture is, so they stand on a grey both can be read on
const html = `<style>*{margin:0}body{width:660px;height:400px;overflow:hidden;background:url(${pathToFileURL(at("room.png"))}) center/780px 439px}
i{position:absolute;top:236px;width:118px;height:22px;margin-left:-59px;border-radius:11px;background:#8b8e96}
svg{position:absolute;left:304px;top:144px}</style><i style="left:180px"></i><i style="left:480px"></i>
<svg width="52" height="52" fill="none" stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" opacity=".62"><path d="M4 26h42M32 12l14 14-14 14"/></svg>`;
fs.writeFileSync(at("dmg.html"), html);
const edge = ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"].find((p) => fs.existsSync(p));
const tiffs = [1, 2].map((k) => {
  run(edge, "--headless=new", "--disable-gpu", "--hide-scrollbars", `--user-data-dir=${at("edge")}`, `--force-device-scale-factor=${k}`, "--window-size=660,400", `--screenshot=${at(`dmg${k}.png`)}`, pathToFileURL(at("dmg.html")).href);
  ffmpeg("-i", at(`dmg${k}.png`), "-vf", `crop=${660 * k}:${400 * k}:0:0`, "-pix_fmt", "rgb24", "-compression_algo", "lzw", at(`dmg${k}.tiff`));
  return fs.readFileSync(at(`dmg${k}.tiff`));
});
fs.writeFileSync(to("dmg.tiff"), both(tiffs));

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
