// Does every screen still work with larger text and higher contrast? Opens the hash routes of the mock UI in headless Edge, switches
// the text size and the contrast in the open page (as Settings does) and reports what became worse than at the standard size:
// cut text, new ellipses, cut focus rings, overlaps, controls pushed off screen, text that did not grow, and text under 4.5:1.
//   node tools/legible.mjs                                 all routes, ru + en, 1280x800 + 1920x1080, all sizes
//   node tools/legible.mjs --routes=home/0,settings/window --langs=ru --sizes=1280x800 --shots=<dir> [--text=largest] [--jobs=3]
//   node tools/legible.mjs --contrast                      also measures every text against its real background, over a white picture
//   node tools/legible.mjs --contrast --low                and prints each one under 4.5:1 without "Higher contrast"
//   node tools/legible.mjs --list                          only prints the routes
//   node tools/legible.mjs --fit --langs=de,fr             does another language fit where English does? Every size is compared with English: new
//                                                          cuts, buttons whose text takes a second line, rows of buttons that break
// Node 22+. The browser profile goes to TEMP. The box checks are those of hex-e2e (crates/hex-e2e/js/checks.js).
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';
import os from 'node:os';

/** Browsers to run at once: a headless one takes about 1 GB, and other work needs room too. */
const spare = (most) => Math.max(1, Math.min(most, Math.floor(os.freemem() / 2 ** 30 / 2)));

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const list = (k, d) => String(arg(k, d)).split(',').filter(Boolean);

const ROUTES = [
  'home/0&locked', 'home/0&pinbroken', 'home/0&child', 'home/0&childnone', 'settings&child', 'settings/profiles&child', 'settings/profiles&kids&pinreset', 'profile/default&pinned', 'profile/p2&kidparent', 'profile/p2&kidparent&playlate', 'profile/p2&kids', 'kidgames&kidparent&keys=ArrowUp',
  'home/0', 'home/3', 'home/lib', 'home/0&rows&colls', 'home/0&pad', 'home/0&newuser', 'home/0&keys=Menu', 'home/0&manage', 'page/0', 'page/0&keys=ArrowDown.ArrowDown', 'page/0&tmock&keys=ArrowDown.ArrowDown.ArrowDown',
  'library/all', 'library/all&sheet', 'library/hidden', 'library/all/0&artpick', 'page/8&artedit&edited', 'search', 'search/an', 'search&pad&keys=Enter', 'arrange&colls',
  'store/wishlist', 'store/wishlist/ask', 'store/wishlist&wishsoon', 'page/1&tropins', 'page/1&trolist&tropins', 'page/1&trolist&trops3', 'trophies&trogone', 'settings/accounts&emus', 'settings/accounts&emus&ranokey', 'page/1&news', 'page/1&news=1', 'page/1&news&keys=End', 'page/1&updated', 'store/free', 'store/deals', 'store/catalog', 'store/catalog/grid', 'store/catalog/sheet', 'storepage/steam:1245620', 'storepage/steam:1245620&keys=ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown',
  'page/1&help', 'page/1&help&helpnone', 'page/1&help&helpfail', 'page/1&help&helppart', 'page/1&help&phonehere', 'page/1&phnote', 'page/1&tmock&trolist&phonehere', 'page/1&help&helpwait', 'page/1&keys=ContextMenu', 'page/1&help&phonehere&keys=Enter',
  'stats', 'stats&yrart', 'stats&month=2026-11', 'stats&year=2026', 'stats&year=2026&yp=1&yrlong', 'stats&year=2026&yp=2', 'stats&year=2026&yp=4&yrcover', 'stats&year=2026&yp=7', 'stats&year=2026&yp=8', 'stats/settings', 'stats&keys=ArrowRight', 'trophies&tmock', 'friends&fmock', 'friends/off&fmock',
  'friends&fmock&social&keys=ArrowDown.Enter', 'friends&fmock&keys=Enter.Enter', 'friends&fmock&social&nowait&keys=ArrowDown.Enter.ArrowDown.Enter', 'friends&fmock&social&nowait&verdict=limited&keys=ArrowDown.Enter.ArrowDown.Enter.ArrowDown.Enter', 'home/0&fmock&social&joincard&kbd',
  'library/all/28&keys=Enter.Enter', 'downloads', 'downloads&keys=ArrowDown.Enter', 'downloads&dlnone', 'home/0&manage&room', 'page/0&room', 'storage', 'storage&dskpaused', 'storage&dskfail', 'storage&dskempty', 'home/0&saves', 'home/0&saves&syncon', 'page/gog:1207658924&saves&syncon', 'home/0&play=gog:1207658924&svask', 'home/0&play=gog:1207658924&svwait', 'home/0&saves&savesnone', 'home/0&gamescreen', 'home/0&gamescreen&gsset', 'home/0&gamescreen&gsaway', 'home/0&gamescreen&gsothers', 'home/0&gamescreen&gsothers&keys=ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.Enter', 'home/0&gamescreen&gsstream', 'home/0&gamescreen&keys=ArrowDown.ArrowDown.Enter', 'home/0&mods', 'home/0&mods=mo2', 'home/0&mods=mo2&keys=ArrowDown.Enter', 'home/0&mods=warn', 'home/0&mods=older', 'home/0&mods=gone', 'home/0&mods=long&keys=Enter', 'home/0&manage&hasmods', 'home/0&copies', 'home/8&copies', 'home/0&copies=join',
  'media', 'media&kbd&keys=ArrowRight', 'media&medianone', 'media&mediafail', 'media&keys=Enter', 'media/0', 'media&favs&phon&kbd&keys=ContextMenu', 'media&kbd&keys=ArrowUp.Enter.ArrowDown.Enter', 'media&nohdr&kbd&keys=ArrowRight.ArrowRight.ArrowRight.ArrowRight.ArrowRight.Enter', 'page/0&shotsnew', 'media&kbd&keys=ArrowDown.Enter.ContextMenu.Enter', 'whatplay', 'whatplay&next', 'whatplay&next=9&kbd&keys=ContextMenu.ArrowRight', 'page/0&away', 'page/0&away&tmock', 'whatplay/60/new', 'whatplay&wpnone', 'whatplay&wpfew', 'stats&histp', 'stats&histp&kbd&keys=ArrowDown.ContextMenu', 'home/0&system', 'home/0&gamerun&system', 'home/0&system=output', 'home/0&system=restart', 'home/0&system=sleep&dlnow', 'home/0&dlnight',
  'home/0&system=shutdown', 'library/all&colls&lfsmart=0', 'library/all&colls&lfg=3&lfs=open', 'library/all&colls&sheet', 'library/all&pick=3', 'library/all&lfgood=sofa&sheet', 'library/all&lfgood=pad', 'home/1&manage&ptn&keys=ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.Enter', 'home/1&manage&ptn&keys=ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.Enter.ArrowDown.ArrowDown.Enter', 'home/1&manage&ptn&ptnhost&ptngone&keys=ArrowDown.ArrowDown.ArrowDown.ArrowDown.ArrowDown.Enter', 'storepage/steam:1145350&proton&anticheat', 'home/0&rows&colls&keys=ArrowDown', 'arrange&colls&pins', 'padtest', 'padtest&fakepad=ps', 'padtest&fakepad=xbox', 'home/0&prompt=agreement&pad',
  'library/all/31&gfn&keys=ContextMenu', 'library/all/31&gfn&lowram&keys=Enter.ArrowDown', 'settings/gamepad&keys=ArrowDown.Enter', 'settings/gamepad&keys=ArrowDown.Enter.Enter', 'settings', 'settings&offer', 'wizard&more', 'page/0&manage&keys=ArrowDown.ArrowDown.Enter', ...['launchers', 'accounts', 'friends', 'shop', 'pictures', 'extras', 'mcp', 'addons', 'notifications', 'language', 'window', 'gamepad', 'library', 'data', 'profiles', 'setup', 'phone', 'phone&phon', 'phone&phpublic'].map((p) => 'settings/' + p),
  'settings/addons&aupd&acat', 'settings/restore', 'settings/restore&keys=Enter', 'settings/restore&badbackup&keys=Enter', 'settings/restore&pinbackup&keys=Enter', 'settings/sync', 'settings/sync&syncon', 'settings/stream&sm&vpgames&syncon', 'settings/stream&smnone&vpown', 'settings/streamgames&vpgames', 'home/8&sm&keys=ContextMenu', 'home/14&smsleep&smrun', 'settings/window&keys=ArrowDown.ArrowDown.ArrowDown.Enter', 'wizard', ...['launchers', 'accounts', 'friends', 'playnite', 'quality', 'window', 'prepare'].map((p) => 'wizard/' + p),
];

// ---- runs in the page
/* eslint-disable no-undef -- browser globals */
function inPage() {
  const E = window.__e2e;
  const shown = (el) => el.isConnected && !el.closest('[inert],[hidden]') && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  const name = (el) => { const p = []; for (let e = el, i = 0; e && e !== document.body && i < 3; e = e.parentElement, i++) p.unshift(e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + [...e.classList].slice(0, 2).map((c) => '.' + c).join('')); return p.join('>') + ' "' + (el.textContent || '').trim().slice(0, 24) + '"'; };
  /** The part of `r` that its clipping ancestors leave visible; null when nothing is left. */
  const visiblePart = (el, r) => {
    let b = { l: Math.max(0, r.left), t: Math.max(0, r.top), r: Math.min(innerWidth, r.right), b: Math.min(innerHeight, r.bottom) };
    for (let p = el; p && p !== document.documentElement; p = p.parentElement) {
      const cs = getComputedStyle(p);
      if (cs.overflowX === 'visible' && cs.overflowY === 'visible') continue;
      const q = p.getBoundingClientRect();
      b = { l: Math.max(b.l, q.left), t: Math.max(b.t, q.top), r: Math.min(b.r, q.right), b: Math.min(b.b, q.bottom) };
    }
    return b.r - b.l > 1 && b.b - b.t > 1 ? b : null;
  };
  /** Every visible piece of text in the top layer: { el, fs, box }. */
  const texts = () => {
    const out = [], rng = document.createRange();
    const roots = E.layer() === document.body ? [document.body] : [E.layer(), document.getElementById('hints')].filter(Boolean);
    for (const root of roots) for (const el of root.querySelectorAll('*')) {
      if (['SCRIPT', 'STYLE'].includes(el.tagName) || el.closest('.sr-only, #toast, #winctl, #fatal')) continue;
      const own = [...el.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim());
      if (!own.length || !shown(el)) continue;
      const fs = parseFloat(getComputedStyle(el).fontSize);
      for (const n of own) {
        rng.selectNodeContents(n);
        for (const r of rng.getClientRects()) { const box = visiblePart(el, r); if (box) out.push({ el, fs, box, full: r.height }); }
      }
    }
    return out;
  };
  const overlaps = () => {
    const ts = texts().filter((x) => !x.el.closest('#hints, .tile'));
    const btns = [...E.layer().querySelectorAll('button, input')].filter((b) => shown(b)).map((el) => ({ el, box: visiblePart(el, el.getBoundingClientRect()) })).filter((x) => x.box);
    const hit = (a, b, m) => Math.min(a.r, b.r) - Math.max(a.l, b.l) > 2 && Math.min(a.b, b.b) - Math.max(a.t, b.t) > m;
    const out = [], bar = document.querySelector('html.kbd #hints:not([hidden])')?.getBoundingClientRect();
    if (bar) for (const b of btns) if (!b.el.closest('[data-in-scroller], .tile, .wtile, .pcard') && hit(b.box, { l: bar.left, t: bar.top, r: bar.right, b: bar.bottom }, 2)) out.push({ check: 'overlap', sel: name(b.el), msg: 'under the hint bar' });
    for (let i = 0; i < ts.length; i++) {
      const a = ts[i], pad = a.fs * 0.2;   // glyphs do not fill their line box
      for (let j = i + 1; j < ts.length; j++) if (a.el !== ts[j].el && hit(a.box, ts[j].box, pad + ts[j].fs * 0.2)) out.push({ check: 'overlap', sel: name(a.el), msg: 'over ' + name(ts[j].el) });
      for (const b of btns) if (!b.el.contains(a.el) && !a.el.contains(b.el) && hit(a.box, b.box, pad)) out.push({ check: 'overlap', sel: name(a.el), msg: 'under the button ' + name(b.el) });
    }
    return out;
  };
  /** Text that runs out of the plate it stands on, or is cut mid-word by its own box although it may wrap. */
  const spills = () => {
    const out = [];
    for (const { el } of texts()) {
      const cs = getComputedStyle(el), r = document.createRange();
      r.selectNodeContents(el);
      if (cs.overflowX !== 'visible') { if (cs.textOverflow !== 'ellipsis' && el.scrollWidth > el.clientWidth + 1) out.push({ check: 'spill', sel: name(el), msg: 'a word is wider than its box' }); continue; }
      let p = el;
      while (p && p !== document.body && !/\d/.test(getComputedStyle(p).borderRadius.replace(/^0px$/, ''))) { if (getComputedStyle(p).overflowX !== 'visible') break; p = p.parentElement; }
      if (!p || p === document.body || getComputedStyle(p).overflowX !== 'visible') continue;
      const a = r.getBoundingClientRect(), b = p.getBoundingClientRect();
      if (a.right > b.right + 1 || a.left < b.left - 1 || a.bottom > b.bottom + a.height * 0.1 + 1) out.push({ check: 'spill', sel: name(el), msg: 'runs out of ' + name(p).replace(/ ".*/, '') });
    }
    return out;
  };
  /** Controls completely outside the window with nothing to scroll them back in. */
  const lost = () => [...E.layer().querySelectorAll('button, input')].filter((el) => {
    if (!shown(el)) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 2 || (r.right > 2 && r.left < innerWidth - 2 && r.bottom > 2 && r.top < innerHeight - 2)) return false;
    for (let p = el.parentElement; p; p = p.parentElement) if (p.scrollHeight > p.clientHeight + 1 && getComputedStyle(p).overflowY !== 'visible' || p.scrollWidth > p.clientWidth + 1 && getComputedStyle(p).overflowX !== 'visible') return false;
    return !el.closest('.track, .hr-list');   // rows moved by transform
  }).map((el) => ({ check: 'off-screen', sel: name(el), msg: 'control outside the window' }));
  let sizes = new Map();
  window.__leg = {
    async find(lang) {
      // a row half scrolled out of its list is not cut: inside a scroller only the focused element counts (the second run)
      for (const el of E.layer().querySelectorAll('*')) {
        let p = el.parentElement;
        while (p && !(p.scrollHeight > p.clientHeight + 1 && getComputedStyle(p).overflowY !== 'visible')) p = p.parentElement;
        el.toggleAttribute('data-in-scroller', !!p);
      }
      // the last tile of a row looks in from outside the window on purpose: its caption is cut with it, at every text size
      for (const el of E.layer().querySelectorAll('.tile')) { const r = el.getBoundingClientRect(); el.toggleAttribute('data-peek', r.left < innerWidth && r.right > innerWidth + 1); }
      const a = await E.run({ checks: ['clip', 'text', 'ellipsis'], lang, allow: [{ check: 'clip', selector: '[data-in-scroller]' }, { check: 'text', selector: '[data-peek] *' }] });
      const below = new Set(a.findings), inside = (await E.run({ checks: ['text'], lang, allow: [{ check: 'text', selector: '[data-in-scroller], [data-in-scroller] *' }] })).findings.map((f) => f.sel + f.msg);
      a.findings = [...below].filter((f) => f.check !== 'text' || !/cut by the window: bottom/.test(f.msg) || inside.includes(f.sel + f.msg));
      const b = await E.run({ checks: ['clip'], focusOnly: true, lang });
      return [...a.findings, ...b.findings, ...overlaps(), ...spills(), ...lost()];
    },
    /** For --fit: button texts on more than one line, and buttons of one row that do not stand on one line. */
    broken() {
      const out = [], rng = document.createRange(), lines = (n) => { rng.selectNodeContents(n); const t = []; for (const r of rng.getClientRects()) if (r.width > 1 && !t.some((y) => Math.abs(y - r.top) < r.height * 0.6)) t.push(r.top); return t.length; };
      for (const el of E.layer().querySelectorAll('button')) {
        if (!shown(el)) continue;
        for (const x of [el, ...el.querySelectorAll('span, b, div')]) for (const n of x.childNodes) if (n.nodeType === 3 && n.textContent.trim() && lines(n) > 1) out.push({ check: 'two-lines', sel: name(x), msg: el.textContent.trim().slice(0, 60) });
      }
      for (const row of E.layer().querySelectorAll('*')) {
        const cs = getComputedStyle(row), kids = [...row.children].filter((k) => k.tagName === 'BUTTON' && shown(k));
        if (cs.display === 'flex' && cs.flexDirection === 'row' && cs.flexWrap === 'wrap' && kids.length > 1 && new Set(kids.map((k) => Math.round(k.offsetTop + k.offsetHeight / 2))).size > 1) out.push({ check: 'row-breaks', sel: name(row), msg: kids.map((k) => k.textContent.trim()).join(' / ').slice(0, 90) });
      }
      return out;
    },
    mark() { sizes = new Map(texts().map((x) => [x.el, x.fs])); },
    /** Text under 60u that kept its size although the setting changed. */
    stuck(u) { return texts().filter((x) => sizes.has(x.el) && x.fs < 59 * u && x.fs < sizes.get(x.el) * 1.03 && !x.el.closest('svg, .tile')).map((x) => ({ check: 'fixed-size', sel: name(x.el), msg: `stays at ${(x.fs / u).toFixed(0)}u` })); },
    /** Colour (with the opacity of all ancestors) and box of each text. */
    paint() {
      const bar = document.querySelector('html.kbd #hints:not([hidden])')?.getBoundingClientRect();
      // not measured: text under the hint bar, in the faded edge of a scroll area, or behind a picture (initials under an avatar)
      const seen = ({ el, box }) => {
        if (bar && !el.closest('#hints') && box.b > bar.top && box.r > bar.left && box.l < bar.right) return false;
        for (let p = el; p; p = p.parentElement) if (getComputedStyle(p).maskImage !== 'none') { const q = p.getBoundingClientRect(), e = innerWidth * 0.03; if (box.b > q.bottom - e || box.t < q.top + e / 3 || box.r > q.right - e * 4) return false; }
        return ![...(el.parentElement?.children || [])].some((x) => x !== el && x.tagName === 'IMG' && x.getBoundingClientRect().width >= el.getBoundingClientRect().width);
      };
      return texts().filter((x) => !x.el.closest('svg')).filter(seen).map(({ el, box, fs }) => {
        const c = getComputedStyle(el).color.match(/[\d.]+/g).map(Number);
        let o = c[3] ?? 1;
        for (let p = el; p; p = p.parentElement) o *= +getComputedStyle(p).opacity;
        return { sel: name(el), c: c.slice(0, 3), a: o, box, fs };
      });
    },
  };
}
/* eslint-enable no-undef */

// ---- contrast
function decodePng(buf) {   // 8-bit RGB / RGBA, as Page.captureScreenshot writes them
  let p = 8, w = 0, h = 0, ch = 4;
  const z = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p), type = buf.toString('latin1', p + 4, p + 8), d = buf.subarray(p + 8, p + 8 + len);
    if (type === 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); ch = d[9] === 6 ? 4 : 3; } else if (type === 'IDAT') z.push(d);
    p += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(z)), st = w * ch, px = Buffer.alloc(st * h);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (st + 1)];
    for (let x = 0; x < st; x++) {
      const a = x >= ch ? px[y * st + x - ch] : 0, b = y ? px[(y - 1) * st + x] : 0, c = x >= ch && y ? px[(y - 1) * st + x - ch] : 0;
      let v = raw[y * (st + 1) + 1 + x];
      if (f === 1) v += a; else if (f === 2) v += b; else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const q = a + b - c, pa = Math.abs(q - a), pb = Math.abs(q - b), pc = Math.abs(q - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      px[y * st + x] = v;
    }
  }
  return { w, h, ch, px };
}
const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
const lum = (r, g, b) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
/** The contrast that 95 % of the background under the text reaches at least (WCAG formula, shadows not counted). */
function ratioOf(img, t) {
  const all = [], pad = (t.box.b - t.box.t) * 0.15;   // the letters, not the whole line box
  for (let y = Math.ceil(t.box.t + pad); y < t.box.b - pad && y < img.h; y += 2) for (let x = Math.floor(t.box.l); x < t.box.r && x < img.w; x += 3) {
    const i = (y * img.w + x) * img.ch, bg = [img.px[i], img.px[i + 1], img.px[i + 2]];
    const fg = lum(...bg.map((v, k) => v + (t.c[k] - v) * t.a)), b = lum(...bg);
    all.push((Math.max(fg, b) + 0.05) / (Math.min(fg, b) + 0.05));
  }
  all.sort((a, b) => a - b);
  return all[Math.floor(all.length * 0.05)] ?? 21;
}

const FLAT = '*, *::before, *::after { transition: none !important; animation-duration: 1ms !important; animation-delay: 0s !important; animation-iteration-count: 1 !important; }';
const WHITE = '.bg-layer:has(img.hero) { background: #fff !important; } .bg-layer img, .wp-bg img, .mv-media, .mface img { opacity: 0 !important; } .wp-bg:has(img), .mv, .mface { background: #fff !important; } .mv.idle .mv-chrome { opacity: 1 !important; }';
const BLANK = '*, *::before, *::after { color: transparent !important; text-shadow: none !important; }';

async function main() {
  if (arg('list', false)) { console.log(ROUTES.join('\n')); return; }   // for tools/mac
  const langs = list('langs', 'ru,en'), sizes = list('sizes', '1280x800,1920x1080').map((s) => s.split('x').map(Number)), texts = list('text', 'large,largest');
  const routes = list('routes', ROUTES.join(',')), shots = arg('shots', null), contrast = !!arg('contrast', false), fit = !!arg('fit', false), jobs = +arg('jobs', spare(3)), port = +arg('port', 8870);
  const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port, base: '/' });
  const checks = fs.readFileSync(path.join(ROOT, 'crates/hex-e2e/js/checks.js'), 'utf8');
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const todo = langs.flatMap((lang) => routes.map((route) => ({ lang, route })));
  const report = [], ratios = [];
  let nr = 0;
  const worker = async (n) => {
    const b = await launch({ port: port + 1 + n, browser: 'edge', width: sizes[0][0], height: sizes[0][1] });
    try {
      await b.send('Page.addScriptToEvaluateOnNewDocument', { source: checks });
      for (let job = todo.shift(); job; job = todo.shift()) {
        const { lang, route } = job, at = (w, x) => `${route} ${lang} ${w}${x ? ' ' + x : ''}`, seen = new Set(), put = (where, fs) => { for (const f of fs) { const k = where + f.check + f.sel + f.msg; if (!seen.has(k)) { seen.add(k); report.push({ where, ...f }); } } };
        b.logs.length = 0;
        await b.send('Emulation.setDeviceMetricsOverride', { width: sizes[0][0], height: sizes[0][1], deviceScaleFactor: 1, mobile: false });
        const open = async (l) => {
          await b.go(`http://127.0.0.1:${port}/?n=${++nr}#${route}${/&(pad|kbd)/.test(route) ? '' : '&kbd'}${contrast ? '&brightart' : ''}&lang=${l}`, 1700 + 230 * (/keys=([^&]*)/.exec(route)?.[1].split('.').length || 0) + (/sheet|ask|manage|artpick|artedit|off/.test(route) ? 900 : 0));
          await b.js(`(${inPage})(); { const s = document.createElement('style'); s.textContent = ${JSON.stringify(FLAT)}; document.head.append(s); } 0`);
        };
        await open(lang);
        const text = (k) => b.js(`import('/js/scale.js').then((m) => { m.setTextSize('${k}'); return m.unitPx(); })`);
        const shot = async (tag) => { if (shots) await b.shot(path.join(shots, (route + '-' + lang + '-' + tag).replace(/[^\w.-]+/g, '_') + '.png')); };
        if (fit) {
          const look = async (l) => {
            const all = {};
            for (const [w, h] of sizes) {
              await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
              for (const k of ['standard', ...texts]) { await text(k); await b.sleep(450); all[`${w}x${h} ${k}`] = await b.js(`(async () => [...await __leg.find('${l}'), ...__leg.broken()])()`); if (l !== 'en') await shot(`${w}x${h}-${k}`); }
            }
            return all;
          };
          const mine = await look(lang), same = (f) => f.check + '|' + f.sel.replace(/ "[^]*$/, '');
          await b.send('Emulation.setDeviceMetricsOverride', { width: sizes[0][0], height: sizes[0][1], deviceScaleFactor: 1, mobile: false });
          await open('en');
          const english = await look('en'), told = new Set();
          for (const [where, fs] of Object.entries(mine)) {
            const left = english[where].map(same);
            for (const f of fs) { const i = left.indexOf(same(f)); if (i >= 0) { left.splice(i, 1); continue; } const k = f.check + f.sel; if (!told.has(k)) { told.add(k); put(at(where), [f]); } }
          }
          continue;
        }
        for (const [w, h] of sizes) {
          const sz = `${w}x${h}`;
          await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
          const u = await text('standard');
          await b.sleep(450);
          const key = (f) => f.check + '|' + f.sel, base = new Set((await b.js(`__leg.find('${lang}')`)).map(key));
          await b.js('__leg.mark()');
          await shot(`${sz}-standard`);
          for (const k of texts) {
            await text(k);
            await b.sleep(450);
            put(at(sz, k), (await b.js(`__leg.find('${lang}')`)).filter((f) => !base.has(key(f))));
            put(at(sz, k), await b.js(`__leg.stuck(${u})`));
            await shot(`${sz}-${k}`);
          }
          if (!contrast || w !== sizes[0][0]) continue;
          await text('standard');
          await b.js(`{ const a = document.createElement('style'); a.id = 'leg-w'; a.textContent = ${JSON.stringify(WHITE)}; document.head.append(a); } 0`);
          for (const hc of [false, true]) {
            await b.js(`document.documentElement.classList.toggle('hc', ${hc}); 0`);
            await b.sleep(250);
            const ts = await b.js('__leg.paint()');
            await shot(`${sz}-white${hc ? '-hc' : ''}`);
            await b.js(`{ const a = document.createElement('style'); a.id = 'leg-b'; a.textContent = ${JSON.stringify(BLANK)}; document.head.append(a); } 0`);
            await b.sleep(120);
            const img = decodePng(Buffer.from(await b.shot(null), 'base64'));
            await b.js(`document.getElementById('leg-b').remove(); 0`);
            for (const t of ts) { const r = ratioOf(img, t); ratios.push({ route, lang, hc, r, sel: t.sel }); if (hc && r < 4.5) put(at(sz, 'contrast'), [{ check: 'contrast', sel: t.sel, msg: r.toFixed(2) + ':1' }]); }
          }
          await b.js(`document.documentElement.classList.remove('hc'); document.getElementById('leg-w').remove(); 0`);
        }
        const errs = b.logs.filter((l) => /^\[(exception|error)\]/.test(l));
        put(at('console'), errs.map((m) => ({ check: 'console', sel: '', msg: m.slice(0, 200) })));
      }
    } finally { b.close(); }
  };
  await Promise.all(Array.from({ length: Math.min(jobs, todo.length) }, (_, i) => worker(i)));
  for (const f of report) console.log(`${f.where}: [${f.check}] ${f.sel} ${f.msg}`);
  const by = {};
  for (const f of report) by[f.check] = (by[f.check] || 0) + 1;
  console.log(`\n${report.length} findings`, by);
  for (const hc of contrast ? [false, true] : []) {
    const rs = ratios.filter((x) => x.hc === hc).map((x) => x.r).sort((a, b) => a - b);
    if (arg('low', false) && !hc) for (const x of ratios.filter((y) => !y.hc && y.r < 4.5).sort((a, b) => a.r - b.r)) console.log(`   ${x.r.toFixed(2)} ${x.route} ${x.lang} ${x.sel}`);
    console.log(`contrast ${hc ? 'higher  ' : 'standard'}: ${rs.length} texts, lowest ${rs[0]?.toFixed(2)}, 5th percentile ${rs[Math.floor(rs.length * 0.05)]?.toFixed(2)}, median ${rs[rs.length >> 1]?.toFixed(2)}, under 4.5:1 ${rs.filter((r) => r < 4.5).length}`);
  }
  srv.close();
  srv.closeAllConnections?.();
  setTimeout(() => process.exit(report.length ? 1 : 0), 2000);   // the browser profile is removed first
}
main();
