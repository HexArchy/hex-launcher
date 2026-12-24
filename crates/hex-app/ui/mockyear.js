// Mock of "Your year in games" (crates/hex-app/src/yearreview.rs, crates/hex-store/src/wrapup.rs): a rough stand-in with the same shapes.
// Design-time: #stats&year=2026[-11][&yp=<page>] opens it at a page; &yrart (also with &year=) paints landscapes instead of the plain mock
// art; &yrthin (too little to tell), &yrmin (six pages only), &yrnotro (no trophies), &yrlong (long names), &yrbefore (the year before was counted too), &yrnocopy (no clipboard).
import { playLog } from './mockextras.js';

const flag = (f) => location.hash.includes(f);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const pad2 = (n) => String(n).padStart(2, '0');
const ymd = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
const DAY = 86400;

/** Hills in the haze under a low sun, a different one for every game. */
function landscape(i, tall) {
  const w = tall ? 600 : 1920, h = tall ? 900 : 1080;
  const SKY = [['#f3c9a0', '#a3655a', '#2c2138'], ['#bfd8e6', '#5d86a4', '#142536'], ['#e8d9b0', '#8a8a5c', '#1c2718'], ['#d8b9d9', '#74618f', '#1b1730'], ['#f0b48a', '#8f4a3c', '#22121a'], ['#cfe3d2', '#5f9183', '#10272a'], ['#e9e4d8', '#8b8f9c', '#1c212b']];
  const [hi, mid, lo] = SKY[i % SKY.length];
  let s = i * 97 + 13;
  const rnd = () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; };
  const mix = (a, b, k) => '#' + [1, 3, 5].map((n) => Math.round(parseInt(a.slice(n, n + 2), 16) * (1 - k) + parseInt(b.slice(n, n + 2), 16) * k).toString(16).padStart(2, '0')).join('');
  const sx = w * (0.55 + rnd() * 0.25), sy = h * (0.26 + rnd() * 0.14);
  let hills = '';
  for (let k = 0; k < 6; k++) {
    const base = h * (0.42 + k * 0.1), a = h * (0.13 - k * 0.012), f1 = 1.5 + rnd() * 2, f2 = 5 + rnd() * 5, p1 = rnd() * 6, p2 = rnd() * 6;
    let d = `M0 ${h}`;
    for (let x = 0; x <= 60; x++) { const u = x / 60; d += ` L${Math.round(u * w)} ${Math.round(base - a * (0.6 * Math.sin(u * f1 * 3.1 + p1) + 0.28 * Math.sin(u * f2 * 3.1 + p2) + 0.12 * Math.sin(u * 41 + p1 * 3)))}`; }
    hills += `<path d="${d} L${w} ${h} Z" fill="${mix(mid, lo, k / 5)}" opacity="${0.72 + k * 0.05}"/>`;
  }
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${mix(mid, lo, 0.35)}"/><stop offset=".5" stop-color="${hi}"/></linearGradient>` +
    `<radialGradient id="g"><stop offset="0" stop-color="#fff" stop-opacity=".9"/><stop offset=".12" stop-color="#fff" stop-opacity=".5"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient></defs>` +
    `<rect width="${w}" height="${h}" fill="url(#s)"/><circle cx="${sx}" cy="${sy}" r="${h * 0.42}" fill="url(#g)"/>${hills}</svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

export function makeYearCommands({ games }) {
  if (flag('year=') || flag('yrart')) {
    games.forEach((g, i) => { g.hero = landscape(i, false); g.cover = landscape(i, true); });
    if (flag('yrcover')) for (const g of games) g.hero = null;
  }
  const inside = (period) => playLog().filter((r) => ymd(new Date(r.start * 1000)).startsWith(period)).sort((a, b) => a.start - b.start);

  function review(period) {
    const rows = inside(period), month = period.length > 4;
    const by = new Map(), months = new Map(), days = new Map();
    for (const r of rows) {
      const k = r.title.toLowerCase(), g = by.get(k) || { id: r.id, title: r.title, secs: 0, days: new Set(), first: r.start, last: r.start }, d = ymd(new Date(r.start * 1000));
      g.secs += r.secs; g.days.add(d); g.last = r.start; by.set(k, g);
      months.set(d.slice(0, 7), (months.get(d.slice(0, 7)) || 0) + r.secs);
      const e = days.get(d) || { secs: 0, title: r.title, id: r.id, late: new Date(r.start * 1000).getHours() >= 15 }; e.secs += r.secs; days.set(d, e);
    }
    const now = new Date(), secs = rows.reduce((a, r) => a + r.secs, 0);
    const early = month ? period >= ymd(now).slice(0, 7) : +period > now.getFullYear() || (+period === now.getFullYear() && now.getMonth() < 11);
    if (flag('yrthin') || early || secs < (month ? 3 : 5) * 3600 || days.size < (month ? 3 : 5)) return null;
    const top = [...by.values()].sort((a, b) => b.secs - a.secs), at = (n) => top[Math.min(n, top.length - 1)];
    if (flag('yrlong')) at(0).title = 'World of Warcraft: The War Within With A Very Long Title For Layout Tests';
    const [bm, bs] = [...months].sort((a, b) => b[1] - a[1])[0], [ed, e] = [...days].sort((a, b) => b[1].secs - a[1].secs)[0];
    const date = (ts) => ymd(new Date(ts * 1000));
    const page = (kind, g, x) => ({ kind, id: g.id, title: g.title, secs: 0, date: '', count: 0, late: false, ...x });
    const log = playLog().reduce((a, r) => Math.min(a, r.start), Infinity);
    const pages = [
      page('hours', at(3), { title: '', secs, count: days.size }),
      page('top', at(0), { secs: at(0).secs, count: at(0).days.size }),
      ...(month ? [] : [page('month', at(1), { secs: bs, date: bm })]),
      page('evening', e, { secs: e.secs, date: ed, late: e.late }),
      ...(flag('yrmin') || month ? [] : [
        page('find', at(4), { secs: at(4).secs, date: date(at(4).first) }),
        page('back', at(5), { secs: 9 * 3600, date: date(at(5).first + 40 * DAY), count: 305 }),
        page('finished', at(6), { secs: at(6).secs + 12 * 3600, date: date(at(6).last), count: 2 }),
      ]),
      page('games', at(7), { title: '', count: by.size }),
    ];
    return { period, since: date(log), soFar: false, secs, games: by.size, activeDays: days.size, before: !month && flag('yrbefore') ? { year: +period - 1, secs: secs - 38 * 3600, games: by.size + 2 } : null, top: top.slice(0, 5).map(({ id, title, secs: s }) => ({ id, title, secs: s })), pages };
  }

  return {
    /** For get_stats of mockextras.js. */
    told: (month) => {
      const years = [...new Set(playLog().map((r) => new Date(r.start * 1000).getFullYear()))].sort().reverse();
      return { years: years.filter((y) => review(String(y))), monthTold: !!review(month) };
    },
    commands: {
      year_review: async ({ period }) => { await sleep(120); return review(period); },
      year_trophies: async ({ period }) => {
        await sleep(200);
        if (flag('yrnotro')) return null;
        const g = games.find((x) => x.title === 'ELDEN RING') || games[0], ru = document.documentElement.lang === 'ru';
        return { count: period.length > 4 ? 9 : 87, name: ru ? 'Повелитель пламени' : 'Lord of the Flame', id: g.id, game: g.title, rarity: 1.4 };
      },
      year_picture_can_copy: async () => !flag('yrnocopy'),
      year_picture_save: async ({ period, png }) => { await sleep(200); if (!png.startsWith('iVBOR')) throw 'not a png'; window.__yearPng = png; return `C:\\Users\\Player\\Pictures\\Hex Launcher\\Hex ${period}.png`; },
      year_picture_copy: async ({ png }) => { await sleep(120); if (!png.startsWith('iVBOR')) throw 'not a png'; },
      year_picture_show: async () => {},
    },
  };
}
