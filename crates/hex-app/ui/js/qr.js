// A QR code of up to 42 bytes: version 3 (29 x 29), error correction M, byte mode. That is all Settings > Phone needs
// (`http://255.255.255.255:65535/#k=ABCDEFGH` is 40), so one size and one block are enough. ISO/IEC 18004.
const N = 29, DATA = 44, EC = 26;

const EXP = new Uint8Array(512), LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) { EXP[i] = EXP[i + 255] = x; LOG[x] = i; x <<= 1; if (x & 256) x ^= 0x11d; }
const mul = (a, b) => (a && b ? EXP[LOG[a] + LOG[b]] : 0);

/** Reed-Solomon: the remainder of data * x^EC by the generator. */
function correction(data) {
  let gen = [1];
  for (let i = 0; i < EC; i++) {
    const next = new Array(gen.length + 1).fill(0);
    gen.forEach((g, j) => { next[j] ^= g; next[j + 1] ^= mul(g, EXP[i]); });
    gen = next;
  }
  const rest = [...data, ...new Array(EC).fill(0)];
  for (let i = 0; i < data.length; i++) { const f = rest[i]; if (f) gen.forEach((g, j) => { rest[i + j] ^= mul(g, f); }); }
  return rest.slice(data.length);
}

function codewords(text) {
  const bytes = [...new TextEncoder().encode(text)];
  if (bytes.length > DATA - 2) throw new Error('too long for this QR code');
  const bits = [0, 1, 0, 0];   // byte mode
  const put = (v) => { for (let i = 7; i >= 0; i--) bits.push((v >> i) & 1); };
  put(bytes.length); bytes.forEach(put);
  for (let i = 0; i < 4; i++) bits.push(0);   // 4 + 8 + 8n + 4 is a whole number of bytes
  const out = [];
  for (let i = 0; i < bits.length; i += 8) out.push(parseInt(bits.slice(i, i + 8).join(''), 2));
  for (let pad = 0xec; out.length < DATA; pad ^= 0xfd) out.push(pad);
  return [...out, ...correction(out)];
}

const MASKS = [(r, c) => (r + c) % 2, (r) => r % 2, (r, c) => c % 3, (r, c) => (r + c) % 3, (r, c) => ((r >> 1) + Math.floor(c / 3)) % 2,
  (r, c) => ((r * c) % 2) + ((r * c) % 3), (r, c) => (((r * c) % 2) + ((r * c) % 3)) % 2, (r, c) => (((r + c) % 2) + ((r * c) % 3)) % 2];

/** The fixed parts: 0 / 1, and null where data goes. */
function frame() {
  const m = Array.from({ length: N }, () => new Array(N).fill(null));
  const square = (r, c, size, on) => { for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) if (m[r + y] && r + y >= 0 && c + x >= 0 && c + x < N) m[r + y][c + x] = on(Math.max(Math.abs(y - (size - 1) / 2), Math.abs(x - (size - 1) / 2))); };
  for (const [r, c] of [[-1, -1], [-1, N - 8], [N - 8, -1]]) square(r, c, 9, (d) => (d === 4 || d === 2 ? 0 : 1));   // finder patterns with their quiet edge
  square(20, 20, 5, (d) => (d === 1 ? 0 : 1));
  for (let i = 8; i < N - 8; i++) m[6][i] = m[i][6] = 1 - (i % 2);
  for (let i = 0; i < 9; i++) { if (m[8][i] === null) m[8][i] = 0; if (m[i][8] === null) m[i][8] = 0; }   // the format goes here
  for (let i = 0; i < 8; i++) { m[8][N - 1 - i] = 0; m[N - 1 - i][8] = 0; }
  m[N - 8][8] = 1;
  return m;
}

/** Level M is 00 in the format; its BCH code and the fixed pattern over it. */
function format(m, mask) {
  let rest = mask << 10;
  for (let i = 14; i >= 10; i--) if ((rest >> i) & 1) rest ^= 0x537 << (i - 10);
  const f = ((mask << 10) | rest) ^ 0x5412, bit = (i) => (f >> i) & 1;
  for (let i = 0; i < 6; i++) { m[i][8] = bit(i); m[8][5 - i] = bit(9 + i); }
  m[7][8] = bit(6); m[8][8] = bit(7); m[8][7] = bit(8);
  for (let i = 0; i < 8; i++) m[8][N - 1 - i] = bit(i);
  for (let i = 8; i < 15; i++) m[N - 15 + i][8] = bit(i);
}

/** How hard it is to read: long runs, blocks, shapes like a finder pattern, too dark or too light. */
function penalty(m) {
  let p = 0, dark = 0;
  for (const get of [(a, b) => m[a][b], (a, b) => m[b][a]]) {
    for (let a = 0; a < N; a++) {
      let run = 0, line = '';
      for (let b = 0; b < N; b++) { const v = get(a, b); line += v; run = b && v === get(a, b - 1) ? run + 1 : 1; if (run === 5) p += 3; else if (run > 5) p++; }
      p += 40 * (line.match(/(?=10111010000|00001011101)/g) || []).length;
    }
  }
  for (let r = 0; r < N; r++) for (let c = 0; c < N; c++) { dark += m[r][c]; if (r && c && m[r][c] === m[r - 1][c] && m[r][c] === m[r][c - 1] && m[r][c] === m[r - 1][c - 1]) p += 3; }
  return p + 10 * Math.floor(Math.abs((dark * 20) / (N * N) - 10));
}

/** Rows of 0 / 1 (1 = black), without the quiet edge around it. */
export function qrMatrix(text) {
  const words = codewords(text), base = frame();
  const spots = [];
  for (let c = N - 1, up = true; c > 0; c -= 2, up = !up) {
    if (c === 6) c--;
    for (let i = 0; i < N; i++) { const r = up ? N - 1 - i : i; for (const x of [c, c - 1]) if (base[r][x] === null) spots.push([r, x]); }
  }
  let best = null;
  MASKS.forEach((mask, n) => {
    const m = base.map((r) => [...r]);
    spots.forEach(([r, c], i) => { const w = words[i >> 3]; m[r][c] = (w === undefined ? 0 : (w >> (7 - (i & 7))) & 1) ^ (mask(r, c) === 0 ? 1 : 0); });
    format(m, n);
    const p = penalty(m);
    if (!best || p < best.p) best = { m, p };
  });
  return best.m;
}

/** The code as one SVG path with the quiet edge of four modules that cameras need. */
export function qrSvg(text) {
  const m = qrMatrix(text), size = N + 8;
  let d = '';
  m.forEach((row, r) => row.forEach((v, c) => { if (v) d += `M${c + 4} ${r + 4}h1v1h-1z`; }));
  const NS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(NS, 'svg'), path = document.createElementNS(NS, 'path');
  svg.setAttribute('viewBox', `0 0 ${size} ${size}`);
  svg.setAttribute('aria-hidden', 'true');   // the frame around it carries the name
  svg.setAttribute('shape-rendering', 'crispEdges');
  path.setAttribute('d', d);
  svg.append(path);
  return svg;
}
