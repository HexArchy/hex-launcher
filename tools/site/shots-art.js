// Pictures of the eight games that exist only in the sample store of the README screenshots (shots-sample.js): invented titles, drawn here,
// so that no commercial artwork and no wrong price of a real game gets into the repository. art(key) is the wide tile, art(key, true) the
// background without lettering. Data addresses of SVG, the same on every run.
const rngOf = (s) => { let x = 2166136261; for (const c of s) x = Math.imul(x ^ c.charCodeAt(0), 16777619); return () => { x = (Math.imul(x ^ (x >>> 15), 2246822507) + 0x9e3779b9) >>> 0; return (x >>> 8) / 16777216; }; };
const f = (n) => n.toFixed(1);

/** A ridge across the picture: height `y`, relief `a`, `n` points; `sharp` for rock, else soft hills. */
function ridge(r, w, h, y, a, n, fill, sharp) {
  const p = Array.from({ length: n + 1 }, (_, i) => [w * i / n, y + (r() - 0.5) * a * (sharp && i % 2 ? 2 : 1)]);
  let d = `M0 ${h}L${f(p[0][0])} ${f(p[0][1])}`;
  for (let i = 1; i <= n; i++) {
    const [x0, y0] = p[i - 1], [x1, y1] = p[i], m = (x0 + x1) / 2;
    d += sharp ? `L${f(m)} ${f((y0 + y1) / 2 + (r() - 0.5) * a * 0.35)}L${f(x1)} ${f(y1)}` : `C${f(m)} ${f(y0)} ${f(m)} ${f(y1)} ${f(x1)} ${f(y1)}`;
  }
  return `<path d="${d}L${w} ${h}Z" fill="${fill}"/>`;
}
const stars = (r, w, h, n, c = '#fff') => Array.from({ length: n }, () => `<circle cx="${f(r() * w)}" cy="${f(r() * h)}" r="${f(0.6 + r() * r() * 2.4)}" fill="${c}" opacity="${f(0.3 + r() * 0.7)}"/>`).join('');
const glow = (x, y, rad, c, o = 1) => `<circle cx="${f(x)}" cy="${f(y)}" r="${f(rad)}" fill="${c}" opacity="${o}" filter="url(#b)"/>`;
const pine = (x, y, s, c) => `<path d="M${f(x)} ${f(y - s)}L${f(x + s * 0.17)} ${f(y - s * 0.62)}h${f(-s * 0.07)}L${f(x + s * 0.24)} ${f(y - s * 0.32)}h${f(-s * 0.08)}L${f(x + s * 0.3)} ${f(y)}H${f(x - s * 0.3)}L${f(x - s * 0.16)} ${f(y - s * 0.32)}h${f(-s * 0.08)}L${f(x - s * 0.1)} ${f(y - s * 0.62)}h${f(-s * 0.07)}Z" fill="${c}"/>`;
const pines = (r, w, y, s, n, c, skip = () => false) => Array.from({ length: n }, (_, i) => { const x = w * (i + r()) / n, k = s * (0.6 + r() * 0.7); return skip(x) ? '' : pine(x, y + s * 0.12 * r(), k, c); }).join('');

const SCENES = {
  lantern: { sky: ['#0b1030', '#3a2a63', '#c4617a'], draw: (r, w, h) => {
    const at = [[0.735, 0.93, 1], [0.6, 0.79, 0.62], [0.69, 0.69, 0.4], [0.625, 0.625, 0.26]];
    return stars(r, w, h * 0.5, 120) + `<circle cx="${w * 0.8}" cy="${h * 0.24}" r="${h * 0.075}" fill="#ffe9c9"/>` + glow(w * 0.8, h * 0.24, h * 0.16, '#ffd9a0', 0.35)
      + ridge(r, w, h, h * 0.5, h * 0.12, 9, '#5b3c70') + ridge(r, w, h, h * 0.58, h * 0.1, 7, '#3b2a5a')
      + pines(r, w, h * 0.66, h * 0.2, 46, '#241c44') + `<rect y="${h * 0.64}" width="${w}" height="${h * 0.4}" fill="#191534"/>`
      + `<path d="M${w * 0.655} ${h * 0.6}C${w * 0.7} ${h * 0.68} ${w * 0.6} ${h * 0.74} ${w * 0.66} ${h * 0.82}S${w * 0.7} ${h * 0.95} ${w * 0.56} ${h * 1.02}H${w * 0.82}C${w * 0.8} ${h * 0.9} ${w * 0.7} ${h * 0.84} ${w * 0.7} ${h * 0.77}S${w * 0.69} ${h * 0.66} ${w * 0.665} ${h * 0.6}Z" fill="#6d4a6a"/>`
      + pines(r, w, h * 0.98, h * 0.5, 15, '#0d0b22', (x) => x > w * 0.5 && x < w * 0.88)
      + at.map(([x, y, s]) => { const X = w * x, Y = h * y, S = h * 0.34 * s; return glow(X, Y - S * 0.86, S * 0.62, '#ff9d3c', 0.75) + `<path d="M${f(X - S * 0.02)} ${f(Y)}h${f(S * 0.04)}v${f(-S * 0.75)}h${f(-S * 0.04)}Z" fill="#0b0918"/><rect x="${f(X - S * 0.09)}" y="${f(Y - S)}" width="${f(S * 0.18)}" height="${f(S * 0.26)}" rx="${f(S * 0.04)}" fill="#ffe1a1" stroke="#0b0918" stroke-width="${f(S * 0.03)}"/>`; }).join('');
  }, title: ['Lantern Road', 'Georgia, serif', 700, '#ffe8c4', 0.13] },
  tidal: { sky: ['#06283f', '#0f6f86', '#f6c98f'], draw: (r, w, h) => {
    const X = w * 0.7, Y = h * 0.69, S = h * 0.42;
    return `<circle cx="${w * 0.72}" cy="${h * 0.48}" r="${h * 0.3}" fill="#ffe7bd"/>` + glow(w * 0.72, h * 0.48, h * 0.36, '#ffd08a', 0.5)
      + ridge(r, w, h, h * 0.6, h * 0.06, 12, '#2b7f8e', true) + `<rect y="${h * 0.62}" width="${w}" height="${h}" fill="#17697d"/>`
      + Array.from({ length: 26 }, () => `<rect x="${f(w * (0.55 + r() * 0.34))}" y="${f(h * (0.63 + r() * 0.16))}" width="${f(w * (0.01 + r() * 0.05))}" height="${f(h * 0.006)}" rx="2" fill="#ffe7bd" opacity="${f(0.3 + r() * 0.5)}"/>`).join('')
      + `<path d="M${X} ${Y - S}C${X + S * 0.42} ${Y - S * 0.7} ${X + S * 0.44} ${Y - S * 0.35} ${X + S * 0.36} ${Y - S * 0.14}H${X}Z" fill="#fff6e4"/><path d="M${X - S * 0.03} ${Y - S * 0.9}C${X - S * 0.14} ${Y - S * 0.5} ${X - S * 0.26} ${Y - S * 0.3} ${X - S * 0.34} ${Y - S * 0.14}H${X - S * 0.03}Z" fill="#e8583f"/><path d="M${X - S * 0.42} ${Y - S * 0.09}H${X + S * 0.46}L${X + S * 0.3} ${Y + S * 0.1}H${X - S * 0.28}Z" fill="#0a2230"/>`
      + ridge(r, w, h, h * 0.76, h * 0.05, 14, '#0f5469') + ridge(r, w, h, h * 0.86, h * 0.07, 10, '#0a3f54') + ridge(r, w, h, h * 0.95, h * 0.08, 8, '#062c3f');
  }, title: ['TIDAL ODYSSEY', "'Bahnschrift', 'Segoe UI', sans-serif", 700, '#fff6e4', 0.115, 4] },
  neon: { sky: ['#12052e', '#5a0f6d', '#ff4f8b'], draw: (r, w, h) => {
    const cx = w * 0.68, hz = h * 0.62, S = h * 0.26, y = h * 0.93;
    return stars(r, w, h * 0.4, 90) + `<circle cx="${cx}" cy="${h * 0.42}" r="${h * 0.3}" fill="url(#sun)"/>` + [0.44, 0.5, 0.555, 0.6].map((k, i) => `<rect x="${cx - h * 0.32}" y="${h * k}" width="${h * 0.64}" height="${h * (0.008 + i * 0.006)}" fill="#8d1a72"/>`).join('')
      + ridge(r, w, h, hz, h * 0.13, 13, '#2a0a4a', true) + `<rect y="${hz}" width="${w}" height="${h}" fill="#12042b"/>`
      + Array.from({ length: 41 }, (_, i) => `<path d="M${f(cx + (i - 20) * w * 0.012)} ${hz}L${f(cx + (i - 20) * w * 0.12)} ${h}" stroke="#ff4fd0" stroke-width="2" opacity=".55"/>`).join('')
      + Array.from({ length: 11 }, (_, i) => `<rect y="${f(hz + (h - hz) * (i / 11) ** 2)}" width="${w}" height="2" fill="#ff4fd0" opacity=".55"/>`).join('')
      + glow(cx, y, S * 0.9, '#ff2fa8', 0.45)
      + `<path d="M${cx - S * 0.98} ${y}V${y - S * 0.34}C${cx - S * 0.95} ${y - S * 0.52} ${cx - S * 0.72} ${y - S * 0.52} ${cx - S * 0.68} ${y - S * 0.54}L${cx - S * 0.5} ${y - S * 0.84}H${cx + S * 0.5}L${cx + S * 0.68} ${y - S * 0.54}C${cx + S * 0.72} ${y - S * 0.52} ${cx + S * 0.95} ${y - S * 0.52} ${cx + S * 0.98} ${y - S * 0.34}V${y}Z" fill="#0a0318"/><path d="M${cx - S * 0.56} ${y - S * 0.54}L${cx - S * 0.43} ${y - S * 0.77}H${cx + S * 0.43}L${cx + S * 0.56} ${y - S * 0.54}Z" fill="#3b1364"/><rect x="${cx - S * 1.05}" y="${y - S * 0.68}" width="${S * 2.1}" height="${S * 0.07}" fill="#0a0318"/><rect x="${cx - S * 0.9}" y="${y - S * 0.38}" width="${S * 1.8}" height="${S * 0.06}" fill="#ff3b6b"/>` + glow(cx - S * 0.7, y - S * 0.35, S * 0.2, '#ff3b6b', 0.8) + glow(cx + S * 0.7, y - S * 0.35, S * 0.2, '#ff3b6b', 0.8)
      + `<rect x="${cx - S * 0.8}" y="${y - S * 0.02}" width="${S * 0.34}" height="${S * 0.14}" fill="#05010d"/><rect x="${cx + S * 0.46}" y="${y - S * 0.02}" width="${S * 0.34}" height="${S * 0.14}" fill="#05010d"/>`;
  }, defs: '<linearGradient id="sun" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffe45e"/><stop offset="1" stop-color="#ff3f86"/></linearGradient>', title: ['NEON RACER GT', "'Segoe UI Black', 'Arial Black', sans-serif", 900, '#fff', 0.1, 0, true] },
  hollow: { sky: ['#a9c9b4', '#dfe8c4', '#f7efcf'], draw: (r, w, h) => {
    const X = w * 0.71, Y = h * 0.77, S = h * 0.44;
    return glow(w * 0.52, h * 0.3, h * 0.2, '#fffbe0', 0.9) + ridge(r, w, h, h * 0.45, h * 0.16, 8, '#a3c2a4') + ridge(r, w, h, h * 0.55, h * 0.14, 7, '#7da888') + pines(r, w, h * 0.66, h * 0.12, 60, '#5c8c72')
      + ridge(r, w, h, h * 0.65, h * 0.06, 6, '#578869') + ridge(r, w, h, h * 0.78, h * 0.06, 5, '#33614c')
      + `<path d="M${X - S * 0.05} ${Y + S * 0.12}C${X} ${Y - S * 0.2} ${X - S * 0.1} ${Y - S * 0.35} ${X - S * 0.2} ${Y - S * 0.6}L${X} ${Y - S * 0.38}L${X + S * 0.17} ${Y - S * 0.66}C${X + S * 0.09} ${Y - S * 0.3} ${X + S * 0.04} ${Y - S * 0.15} ${X + S * 0.08} ${Y + S * 0.12}Z" fill="#1d3529"/>`
      + Array.from({ length: 34 }, () => { const a = r() * 6.283, d = Math.sqrt(r()); return `<circle cx="${f(X + Math.cos(a) * d * S * 0.46)}" cy="${f(Y - S * 0.74 + Math.sin(a) * d * S * 0.27)}" r="${f(S * (0.08 + r() * 0.09))}" fill="${['#e2793c', '#c95a30', '#f09a4a', '#a94828'][Math.floor(r() * 4)]}"/>`; }).join('')
      + ridge(r, w, h, h * 0.93, h * 0.05, 6, '#1b3a2d') + pines(r, w, h * 1.03, h * 0.38, 16, '#122a20', (x) => x > w * 0.3 && x < w * 0.9);
  }, title: ['Quiet Hollow', "'Palatino Linotype', Georgia, serif", 700, '#17342a', 0.14, 0, false, true] },
  station: { sky: ['#03050f', '#0a1230', '#16244f'], draw: (r, w, h) => {
    const X = w * 0.66, Y = h * 0.4, S = h * 0.27;
    return stars(r, w, h, 260) + glow(w * 0.75, h * 1.3, h * 0.75, '#4fa3ff', 0.55) + `<circle cx="${w * 0.75}" cy="${h * 1.72}" r="${h * 1.05}" fill="url(#pl)"/>`
      + `<g transform="rotate(-18 ${X} ${Y})"><ellipse cx="${X}" cy="${Y}" rx="${S * 1.25}" ry="${S * 0.42}" fill="none" stroke="#c9d4e8" stroke-width="${S * 0.12}"/><ellipse cx="${X}" cy="${Y}" rx="${S * 1.25}" ry="${S * 0.42}" fill="none" stroke="#ffcf7a" stroke-width="${S * 0.03}" stroke-dasharray="${S * 0.06} ${S * 0.05}"/><rect x="${X - S * 1.2}" y="${Y - S * 0.035}" width="${S * 2.4}" height="${S * 0.07}" fill="#8f9db8"/><rect x="${X - S * 0.13}" y="${Y - S * 0.85}" width="${S * 0.26}" height="${S * 1.7}" rx="${S * 0.12}" fill="#e6ecf7"/><rect x="${X - S * 0.13}" y="${Y - S * 0.85}" width="${S * 0.1}" height="${S * 1.7}" rx="${S * 0.05}" fill="#fff"/>`
      + [-1, 1].map((k) => `<rect x="${X + (k < 0 ? -S * 0.75 : S * 0.17)}" y="${Y - S * 0.8}" width="${S * 0.58}" height="${S * 0.24}" fill="#2a57b8" stroke="#9cc0ff" stroke-width="2"/>`).join('') + '</g>';
  }, defs: '<radialGradient id="pl" cx=".4" cy=".1" r=".6"><stop offset="0" stop-color="#8fd0ff"/><stop offset=".5" stop-color="#2f6fc2"/><stop offset="1" stop-color="#0a1c45"/></radialGradient>', title: ['MOONLIGHT STATION', "'Bahnschrift', 'Segoe UI', sans-serif", 300, '#fff', 0.095, 7] },
  harbor: { sky: ['#f8d9b8', '#f6c3a0', '#f0a58c'], draw: (r, w, h) => {
    const boat = (x, y, s, c) => `<g filter="url(#sh)"><path d="M${x - s} ${y - s * 0.3}H${x + s}L${x + s * 0.55} ${y}H${x - s * 0.55}Z" fill="${c}"/><path d="M${x} ${y - s * 1.35}L${x + s * 0.62} ${y - s * 0.38}H${x - s * 0.5}Z" fill="#fffaf0"/></g>`;
    const house = (x, y, s, c, k) => `<g><path d="M${x} ${y}V${y - s * k}L${x + s / 2} ${y - s * (k + 0.5)}L${x + s} ${y - s * k}V${y}Z" fill="${c}" filter="url(#sh)"/><rect x="${x + s * 0.36}" y="${y - s * (k - 0.1)}" width="${s * 0.28}" height="${s * 0.34}" fill="#fff3c9"/></g>`;
    const C = ['#d9604c', '#f3efe0', '#3f7f8c', '#efb04a', '#7c5b8c', '#f3efe0', '#d9604c', '#3f7f8c'];
    return `<circle cx="${w * 0.78}" cy="${h * 0.27}" r="${h * 0.13}" fill="#fff4d9" filter="url(#sh)"/>` + `<g filter="url(#sh)">${ridge(r, w, h, h * 0.47, h * 0.14, 6, '#d98a83')}</g><g filter="url(#sh)">${ridge(r, w, h, h * 0.56, h * 0.1, 5, '#a5677c')}</g>`
      + C.map((c, i) => house(w * (0.42 + i * 0.072), h * 0.74, w * 0.066, c, 0.75 + r() * 0.75)).join('')
      + `<g filter="url(#sh)">${ridge(r, w, h, h * 0.76, h * 0.04, 12, '#58a0a6')}</g>` + boat(w * 0.63, h * 0.87, h * 0.13, '#d9604c') + `<g filter="url(#sh)">${ridge(r, w, h, h * 0.86, h * 0.04, 10, '#3b7f8c')}</g>` + boat(w * 0.85, h * 0.97, h * 0.17, '#efb04a') + `<g filter="url(#sh)">${ridge(r, w, h, h * 0.95, h * 0.04, 9, '#265f70')}</g>`;
  }, defs: '<filter id="sh" x="-10%" y="-10%" width="120%" height="130%"><feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#40202a" flood-opacity=".4"/></filter>', title: ['Paper Harbor', "'Segoe Print', 'Trebuchet MS', sans-serif", 700, '#4a2436', 0.125, 0, false, true] },
  orchard: { sky: ['#3b1a2b', '#b5452f', '#ffc062'], draw: (r, w, h) => {
    const tree = (x, y, s, c, lit) => `<rect x="${f(x - s * 0.035)}" y="${f(y - s * 0.62)}" width="${f(s * 0.07)}" height="${f(s * 0.64)}" fill="${c}"/>` + [[-0.3, 0.5], [0.3, 0.58], [-0.2, 0.78], [0.2, 0.86], [0, 0.98]].map(([a, b]) => `<path d="M${f(x)} ${f(y - s * (b - 0.22))}L${f(x + s * a)} ${f(y - s * b)}" stroke="${c}" stroke-width="${f(s * 0.035)}"/><circle cx="${f(x + s * a)}" cy="${f(y - s * b)}" r="${f(s * 0.12)}" fill="${c}"/><circle cx="${f(x + s * a)}" cy="${f(y - s * b)}" r="${f(s * 0.075)}" fill="none" stroke="${lit}" stroke-width="${f(s * 0.018)}"/><circle cx="${f(x + s * a)}" cy="${f(y - s * b)}" r="${f(s * 0.03)}" fill="${lit}"/>`).join('');
    const X = w * 0.6, Y = h * 0.93, S = h * 0.2;
    return `<circle cx="${w * 0.72}" cy="${h * 0.56}" r="${h * 0.22}" fill="#fff0b8"/>` + glow(w * 0.72, h * 0.56, h * 0.32, '#ffd977', 0.6) + ridge(r, w, h, h * 0.6, h * 0.1, 10, '#a63c30', true) + ridge(r, w, h, h * 0.71, h * 0.05, 7, '#7a2a2c')
      + [0.42, 0.5, 0.57, 0.83, 0.9, 0.97].map((x) => tree(w * x, h * 0.75, h * 0.24, '#561d28', '#ffb35c')).join('') + ridge(r, w, h, h * 0.84, h * 0.05, 6, '#42151f')
      + tree(w * 0.79, h * 0.95, h * 0.62, '#250b14', '#ffd27a') + tree(w * 0.96, h * 0.99, h * 0.8, '#1d0810', '#ffd27a') + ridge(r, w, h, h * 0.94, h * 0.04, 6, '#1d0810')
      + `<g fill="#1d0810"><rect x="${X - S * 0.3}" y="${Y - S * 0.75}" width="${S * 0.6}" height="${S * 0.62}" rx="${S * 0.1}"/><rect x="${X - S * 0.24}" y="${Y - S * 1.2}" width="${S * 0.48}" height="${S * 0.38}" rx="${S * 0.12}"/><path d="M${X - S * 0.2} ${Y - S * 0.2}h${S * 0.12}v${S * 0.3}h${-S * 0.12}ZM${X + S * 0.08} ${Y - S * 0.2}h${S * 0.12}v${S * 0.3}h${-S * 0.12}ZM${X - S * 0.03} ${Y - S * 1.45}h${S * 0.06}v${S * 0.3}h${-S * 0.06}Z"/></g><circle cx="${X + S * 0.1}" cy="${Y - S * 1.02}" r="${S * 0.07}" fill="#ffe08a"/>`;
  }, title: ['TIN ORCHARD', "Rockwell, 'Trebuchet MS', serif", 700, '#ffe7b5', 0.125, 3] },
  frontier: { sky: ['#1b2c4d', '#5d86b3', '#f1d5cf'], draw: (r, w, h) => {
    const X = w * 0.6, Y = h * 0.8, S = h * 0.12;
    const car = (i) => `<rect x="${f(X + S * (1.75 + i * 2.05))}" y="${f(Y - S)}" width="${f(S * 1.9)}" height="${f(S * 0.85)}" rx="${f(S * 0.08)}" fill="#7d2c2a"/>` + [0.2, 0.75, 1.3].map((k) => `<rect x="${f(X + S * (1.75 + i * 2.05 + k))}" y="${f(Y - S * 0.8)}" width="${f(S * 0.36)}" height="${f(S * 0.3)}" fill="#ffd98a"/>`).join('');
    return ridge(r, w, h, h * 0.4, h * 0.2, 9, '#9db7d3', true) + ridge(r, w, h, h * 0.5, h * 0.22, 8, '#dfe8f2', true) + ridge(r, w, h, h * 0.6, h * 0.12, 9, '#7f9cbc', true) + pines(r, w, h * 0.72, h * 0.15, 70, '#3b5876') + `<rect y="${h * 0.7}" width="${w}" height="${h}" fill="#dbe6f0"/>`
      + Array.from({ length: 9 }, (_, i) => glow(X + S * (0.3 + i * 0.9), Y - S * (1.9 + i * 0.32 + r() * 0.3), S * (0.35 + i * 0.12), '#fff', 0.75 - i * 0.06)).join('')
      + `<rect y="${Y + S * 0.12}" width="${w}" height="${S * 0.1}" fill="#5a4a4a"/>` + [0, 1, 2, 3].map(car).join('')
      + `<g fill="#17202e"><rect x="${X - S * 0.9}" y="${Y - S * 0.85}" width="${S * 1.7}" height="${S * 0.62}" rx="${S * 0.28}"/><rect x="${X + S * 0.6}" y="${Y - S * 1.3}" width="${S * 0.95}" height="${S * 1.2}" rx="${S * 0.08}"/><rect x="${X - S * 0.62}" y="${Y - S * 1.35}" width="${S * 0.24}" height="${S * 0.55}"/><path d="M${X - S * 1.3} ${Y + S * 0.12}L${X - S * 0.8} ${Y - S * 0.3}V${Y + S * 0.12}Z"/></g><rect x="${X + S * 0.8}" y="${Y - S * 1.1}" width="${S * 0.5}" height="${S * 0.4}" fill="#ffd98a"/>` + [-0.55, -0.05, 0.45, 1.05].map((k) => `<circle cx="${f(X + S * k)}" cy="${f(Y - S * 0.08)}" r="${f(S * 0.24)}" fill="#0c121b" stroke="#7d2c2a" stroke-width="${f(S * 0.05)}"/>`).join('') + glow(X - S * 1, Y - S * 0.55, S * 0.4, '#ffe9a8', 0.9)
      + pines(r, w, h * 1.02, h * 0.3, 20, '#22374f', (x) => x > w * 0.44) + stars(r, w, h, 120);
  }, title: ['IRON FRONTIER', "Impact, 'Arial Black', sans-serif", 400, '#fff', 0.145, 3] },
};

export const NAMES = { lantern: 'Lantern Road', tidal: 'Tidal Odyssey', neon: 'Neon Racer GT', hollow: 'Quiet Hollow', station: 'Moonlight Station', harbor: 'Paper Harbor', orchard: 'Tin Orchard', frontier: 'Iron Frontier' };

export function art(key, wide = false) {
  const s = SCENES[key], w = wide ? 1920 : 920, h = wide ? 1080 : 430, [text, font, weight, color, size, space = 0, slant = false, light = false] = s.title;
  const words = text.split(' '), lines = words.length > 2 ? [words.slice(0, 2).join(' '), words[2]] : words, px = h * size * 1.35;
  const title = wide ? '' : `<g font-family="${font}" font-weight="${weight}" font-size="${f(px)}" letter-spacing="${space}" fill="${color}"${slant ? ' font-style="italic"' : ''} style="paint-order:stroke" stroke="${light ? '#fff' : '#000'}" stroke-opacity="${light ? 0.25 : 0.3}" stroke-width="${light ? 5 : 6}">${lines.map((l, i) => `<text x="${w * 0.06}" y="${f(h * 0.5 - (lines.length - 1) * px * 0.5 + i * px * 1.02 + px * 0.33)}">${l}</text>`).join('')}</g>`;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${s.sky[0]}"/><stop offset=".4" stop-color="${s.sky[1]}"/><stop offset=".72" stop-color="${s.sky[2]}"/></linearGradient><filter id="b" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="${h * 0.045}"/></filter>${s.defs || ''}</defs><rect width="${w}" height="${h}" fill="url(#s)"/>${s.draw(rngOf(key), w, h)}${title}</svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}
