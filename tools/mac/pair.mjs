// The second half of tools/mac/shots.swift: the same routes with the same text in headless Edge, and what differs in WebKit.
//   node tools/mac/pair.mjs --webkit=<dir with the .json and .png of shots.swift> --out=<dir> [--jobs=2] [--tol=14]
// For every .json there it opens the same page in Edge (as a Mac, so that the words and keys are those of the Mac), writes a picture where
// both stand side by side (left WebKit, right Edge), and lists: messages of the page, findings only WebKit has, scroll bars that take
// room, elements that only one of them shows, and elements further apart than --tol (in units of the design, 2560 wide).
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from '../site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const arg = (k, d) => { const a = process.argv.find((x) => x.startsWith('--' + k + '=')); return a ? a.slice(k.length + 3) : d; };
const from = arg('webkit'), out = arg('out'), tol = +arg('tol', 14), at = +arg('port', 0);
if (!from || !out) { console.error('--webkit=<dir> and --out=<dir> are needed'); process.exit(2); }
const MAC = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36';
const checks = fs.readFileSync(path.join(ROOT, 'crates/hex-e2e/js/checks.js'), 'utf8'), probe = fs.readFileSync(path.join(ROOT, 'tools/mac/probe.js'), 'utf8');
fs.mkdirSync(out, { recursive: true });

const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port: at, base: '/' }), port = srv.address().port;
const todo = fs.readdirSync(from).filter((f) => f.endsWith('.json')).sort(), total = todo.length;
const lines = new Map();
let nr = 0;
const both = (b, left, right, w, h) => b.js(`(async () => { const pic = async (d) => createImageBitmap(await (await fetch('data:image/*;base64,' + d)).blob());
  const a = await pic(${JSON.stringify(left)}), z = await pic(${JSON.stringify(right)}), c = new OffscreenCanvas(${w} * 2 + 8, ${h}), g = c.getContext('2d');
  g.fillStyle = '#f0f'; g.fillRect(0, 0, c.width, c.height); g.drawImage(a, 0, 0, ${w}, ${h}); g.drawImage(z, ${w} + 8, 0, ${w}, ${h});
  const u = new Uint8Array(await (await c.convertToBlob({ type: 'image/jpeg', quality: .9 })).arrayBuffer()); let s = ''; for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode(...u.subarray(i, i + 8192)); return btoa(s); })()`);
async function worker(n) {
  const b = await launch({ port: at && at + 1 + n, browser: 'edge', width: 1280, height: 800 });
  try {
    await b.send('Emulation.setUserAgentOverride', { userAgent: MAC, platform: 'MacIntel' });
    await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await b.send('Page.addScriptToEvaluateOnNewDocument', { source: checks });
    for (let f = todo.shift(); f; f = todo.shift()) {
      const wk = JSON.parse(fs.readFileSync(path.join(from, f), 'utf8')), [w, h] = wk.size.split('x').map(Number), u = Math.min(w / 2560, h / 1440);
      const where = `${wk.route} ${wk.lang} ${wk.size} ${wk.text}`, put = (m) => lines.set(`${where}: ${m}`, 1);
      await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
      const keys = /keys=([^&]*)/.exec(wk.route)?.[1].split('.').length || 0, late = /sheet|ask|manage|artpick|artedit|saves|copies|off|system/.test(wk.route);
      await b.go(`http://127.0.0.1:${port}/?n=${++nr}#${wk.route}&macos&lang=${wk.lang}${/&(pad|kbd)/.test(wk.route) ? '' : '&kbd'}&static${wk.text === 'standard' ? '' : '&text=' + wk.text}`, 1700 + 230 * keys + (late ? 900 : 0));
      const ed = await b.js(`(async (lang) => { ${probe} })(${JSON.stringify(wk.lang)})`);
      for (const l of wk.logs || []) put(l.slice(0, 220));
      const had = new Set(ed.findings.map((x) => x.check + x.sel));
      for (const x of wk.findings || []) if (!had.has(x.check + x.sel)) put(`only in WebKit: ${x.check} ${x.sel} ${x.msg}`);
      for (const x of wk.bars || []) if (!ed.bars.includes(x)) put('scroll bar takes room: ' + x);
      const a = new Map((wk.layout || []).map((x) => [x.k, x])), z = new Map(ed.layout.map((x) => [x.k, x])), far = [];
      const only = [[a, z, 'WebKit'], [z, a, 'Edge']].map(([p, q, name]) => [name, [...p.keys()].filter((k) => !q.has(k))]);
      for (const [name, ks] of only) if (ks.length) put(`${ks.length} elements only in ${name}, first ${ks[0].split('>').slice(-2).join('>')}`);
      for (const [k, x] of a) { const y = z.get(k); if (!y) continue; const d = Math.max(Math.abs(x.x - y.x), Math.abs(x.y - y.y), Math.abs(x.h - y.h)) / u; if (d > tol) far.push([d, k, x, y]); }
      far.sort((p, q) => q[0] - p[0]);
      if (far.length) { const [d, k, x, y] = far[0]; put(`${far.length} elements apart, worst ${d.toFixed(0)}u ${k.split('>').slice(-2).join('>')} WebKit ${x.x},${x.y} ${x.w}x${x.h} Edge ${y.x},${y.y} ${y.w}x${y.h}`); }
      const pic = ['png', 'jpg'].map((x) => path.join(from, f.replace(/json$/, x))).find((x) => fs.existsSync(x));
      if (pic) {
        const right = await b.shot(null);
        await b.go(`http://127.0.0.1:${port}/js/scale.js`, 0);   // a quiet page to draw in
        fs.writeFileSync(path.join(out, f.replace(/json$/, 'jpg')), Buffer.from(await both(b, fs.readFileSync(pic).toString('base64'), right, w, h), 'base64'));
      }
    }
  } finally { b.close(); }
}
await Promise.all(Array.from({ length: Math.min(+arg('jobs', 2), total) }, (_, i) => worker(i)));
for (const l of lines.keys()) console.log(l);
console.log(`\n${total} pages compared, ${lines.size} lines`);
srv.close();
srv.closeAllConnections?.();
setTimeout(() => process.exit(0), 2000);   // the browser profiles are removed first
