// Are the interface sounds (ui/js/sounds.js) quiet, short and free of clicks? Renders each into a buffer in a headless Edge
// (OfflineAudioContext: nothing is played) and measures it.
//   node tools/sounds.mjs [--port=<n>]
// Loudness is K-weighted as in ITU-R BS.1770, for the loudest 100 ms: the usual 400 ms window flatters sounds this short. Speech lies
// around -24..-16 LUFS. A click is energy above 6 kHz, where these tones have nothing, and a first or last sample that is not silence.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const at = +(/--port=(\d+)/.exec(process.argv.join(' ')) || [0, 0])[1];
const RATE = 48000, LIMITS = { peak: -21, loud: -28, ms: { focus: 80, select: 160, back: 160, launch: 900, note: 600 }, high: -60, edge: -80 };
const db = (x) => 20 * Math.log10(Math.max(x, 1e-9));

const biquad = (x, [b0, b1, b2, a1, a2]) => { const y = new Float64Array(x.length); let x1 = 0, x2 = 0, y1 = 0, y2 = 0; for (let i = 0; i < x.length; i++) { const v = b0 * x[i] + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = x[i]; y2 = y1; y1 = v; y[i] = v; } return y; };
// the two filters of BS.1770 at 48 kHz
const weighted = (x) => biquad(biquad(x, [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585]), [1, -2, 1, -1.99004745483398, 0.99007225036621]);
const highpass = (x, f) => { const w = 2 * Math.PI * f / RATE, c = Math.cos(w), al = Math.sin(w) / Math.SQRT2, a0 = 1 + al; return biquad(x, [(1 + c) / 2 / a0, -(1 + c) / a0, (1 + c) / 2 / a0, -2 * c / a0, (1 - al) / a0]); };
function loudest(x, ms) {
  const n = Math.round(RATE * ms / 1000);
  let sum = 0, best = 0;
  for (let i = 0; i < x.length; i++) { sum += x[i] * x[i]; if (i >= n) sum -= x[i - n] * x[i - n]; best = Math.max(best, sum / n); }
  return -0.691 + 10 * Math.log10(Math.max(best * 2, 1e-12));   // the same signal on both speakers
}
const peak = (x) => x.reduce((m, v) => Math.max(m, Math.abs(v)), 0);

const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port: at && at + 1, base: '/' });
const page = await launch({ port: at, browser: 'edge', width: 400, height: 300 });
let bad = 0;
try {
  await page.send('Page.navigate', { url: `http://127.0.0.1:${srv.address().port}/css/base.css` });   // the origin of the modules, without the app
  await new Promise((r) => setTimeout(r, 800));
  const got = await page.js(`(async () => {
    const { TONES, render } = await import('/js/sounds.js'), out = {};
    for (const name of Object.keys(TONES)) {
      const ctx = new OfflineAudioContext(1, ${RATE}, ${RATE}), end = render(ctx, name, 0.05);
      out[name] = { end, x: Array.from((await ctx.startRendering()).getChannelData(0)) };
    }
    return out;
  })()`);
  for (const [name, { x }] of Object.entries(got)) {
    const p = peak(x), on = x.findIndex((v) => Math.abs(v) > 1e-4), off = x.findLastIndex((v) => Math.abs(v) > 1e-4);
    const r = {
      peak: db(p), loud: loudest(weighted(x), 100), usual: loudest(weighted(x), 400), ms: (off - on) / RATE * 1000,
      high: db(peak(highpass(highpass(x, 6000), 6000))), edge: db(Math.max(Math.abs(x[on] - x[on - 1]), Math.abs(x[off + 1] - x[off]))),
    };
    const wrong = [r.peak > LIMITS.peak && 'peak', r.loud > LIMITS.loud && 'loudness', r.ms > LIMITS.ms[name] && 'length', r.high > LIMITS.high && 'click', r.edge > LIMITS.edge && 'edge'].filter(Boolean);
    if (wrong.length) bad++;
    console.log(name.padEnd(7), `peak ${r.peak.toFixed(1)} dBFS  loudest 100 ms ${r.loud.toFixed(1)} LUFS  (400 ms ${r.usual.toFixed(1)})  ${r.ms.toFixed(0)} ms  above 6 kHz ${r.high.toFixed(1)} dBFS  edge ${r.edge.toFixed(1)}`, wrong.length ? 'TOO MUCH: ' + wrong.join(', ') : 'ok');
  }
} finally { await page.close?.(); srv.close(); }
process.exitCode = bad ? 1 : 0;
