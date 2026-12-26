// Is every screen built on the same grid? Opens the hash routes of legible.mjs in headless Edge and measures, in units of the 2560x1440 canvas,
// where titles, rows, values, buttons, sheets and icons stand and how large they are. docs/ui-rules.md "The grid" has the table it compares with.
//   node tools/align.mjs                               every route, five sizes; exit code 1 on something that is not in the table (about 15 minutes)
//   node tools/align.mjs --quick                       the routes of QUICK, two sizes (about a minute): what to run after a change of css
//   node tools/align.mjs --routes=home/0,stats --sizes=2560x1440 --shots=<dir>
//   node tools/align.mjs --table=<file.json>           also writes every measured text, box and icon, for looking at the numbers by class
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const FLAT = '*, *::before, *::after { transition: none !important; animation-duration: 1ms !important; animation-delay: 0s !important; animation-iteration-count: 1 !important; }';

// The table of docs/ui-rules.md. l, r: the edges; mid: the middle; t: the top; w, h: width and height; min: the least height; fs, fw: size and weight of the text.
// A list says "one of these". Every visible element of the selector is held to it, on every size of window.
const GRID = [
  { sel: '.st-back', l: 110, mid: 85, w: 96, h: 96 },
  { sel: '.st-title, .topbar .heading, .wp-tab', mid: 85, fs: 60, fw: [300, 400] },
  { sel: '.st-title, .topbar .heading', l: 230 },
  { sel: '.topbar .round-btn', mid: 85, w: 96, h: 96 },
  { sel: '.st-sub', l: 230, t: 123, fs: 30 },
  { sel: '.st-over', l: 230, fs: 28, fw: 400 },
  { sel: '.st-list:not(.tiled)', l: 230, t: 190 },
  { sel: '.st-list.tiled', l: 230, t: 250 },   // the menu: large tiles under its two sections
  { sel: '.stt-tabs, .lib-head, .wp-asks', t: 176 },
  { sel: '.stt-tab[role=tab]', h: 84, fs: 38 },   // a section: a word with a line under it
  { sel: '.stt-tab:not([role=tab]), .wp-ask, .cbtn:not(.pair *), .cgenre, .ptoggle, .fs-btn, .fs-tag, .menu-item:not(.two)', h: 84, fs: 34 },
  { sel: '.play:not(.busy, .stuck), .quit', h: 94, fs: 38 },
  { sel: '.st-row', min: 104 },
  { sel: '.st-row .st-l', fs: [38, 34] },
  { sel: '.st-row .st-v', fs: 34, fw: [400, 600] },
  { sel: '.st-row .st-d', fs: 28 },
  { sel: '.st-head, .fr-h', fs: 28, fw: 600 },
  { sel: '.fs-panel, .fr-panel', w: 960, r: 0 },
  { sel: '.cm-box', w: 960 },
  { sel: '.fs-title, .fr-title', fs: 60, fw: 400 },
  { sel: '.ask-box h2', fs: 48, fw: 600 },
  { sel: '#app > :not(.friends, .storepage) :not(.dsk-games) > .empty', centre: 0 },
];
const EXPECTED = /mock: failed|no answer in time|network error|could not be read|Clipboard|launcher is not installed|damaged|mock failure/;   // failures that a route asks for
const FONTS = [28, 30, 34, 38, 48, 60, 64];   // under 70: everything above is a number or a name that is a picture

// what may differ, and why. `what`: the start of a message; `route`: only there
const TOLERATED = [
  { what: 'text .gl', why: 'a letter drawn on a key: 26' },
  { what: 'a message lies over .pcard', why: 'the details of a game move under it as a whole' },
  { what: 'text .lmark', why: 'a letter inside a mark' },
  { what: 'text .tab', why: 'the two words at the top of Home: 44' },
  { what: 'text .clock', why: 'the clock beside them: 44' },
  { what: 'text .sphead', why: 'the small copy of the name while a page is scrolled' },
  { what: '', route: /^wizard/, why: 'first use: a stage of its own with larger type' },
  { what: '', route: /edges=/, why: 'the screen edges setting moves everything inwards on purpose' },
];

// after a change of css: one route of every kind of screen
const QUICK = ['home/0', 'home/0&manage', 'home/0&system=output', 'home/0&prompt=agreement&pad', 'page/0', 'library/all', 'library/all&sheet', 'store/catalog/grid', 'store/catalog/grid&catmany', 'store/wishlist/ask',
  'settings', 'settings/root', 'settings/system', 'settings/pictures', 'settings/gamepad', 'settings/net&fmock', 'settings/backups', 'settings/screen', 'settings/devices&sm', 'settings/addons', 'downloads', 'stats', 'storage', 'trophies&tmock', 'whatplay', 'friends&fmock', 'arrange&colls'];

/* eslint-disable no-undef -- browser globals */
function compare(grid, fonts) {
  const p = document.createElement('i'); p.style.cssText = 'position:absolute;width:calc(1000 * var(--u))'; document.body.append(p); const U = p.getBoundingClientRect().width / 1000; p.remove();
  const n1 = (n) => Math.round(n * 10) / 10, bad = [], say = (what) => bad.includes(what) || bad.push(what);
  const seen = (el) => { const r = el.getBoundingClientRect(); return !el.closest('[inert],[hidden],.sr-only') && r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }); };
  const all = (sel) => [...document.querySelectorAll('#app :is(' + sel + ')')].filter(seen);
  const name = (el) => '.' + ([...el.classList].filter((c) => !/^(on|focus|is-|active|shown|ringable)/.test(c)).join('.') || el.tagName.toLowerCase());
  const near = (v, want, by = 1.5) => [].concat(want).some((x) => Math.abs(v - x) <= by);
  for (const g of grid) for (const el of all(g.sel)) {
    const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
    const got = { l: r.left / U, r: (innerWidth - r.right) / U, t: r.top / U, mid: (r.top + r.height / 2) / U, w: r.width / U, h: el.offsetHeight / U, fs: parseFloat(cs.fontSize) / U, fw: +cs.fontWeight, centre: (r.left + r.width / 2 - innerWidth / 2) / U };
    for (const k in got) if (g[k] != null && !near(got[k], g[k])) say(name(el) + ' ' + k + ' ' + n1(got[k]) + ', not ' + g[k]);
    if (g.min && got.h < g.min - 1.5) say(name(el) + ' height ' + n1(got.h) + ', at least ' + g.min);
  }
  // values of one list end at one line before the signs (arrow, bin, lock), and at the outer edge of the row where there is no sign
  for (const list of all('.st-list')) {
    const ends = new Set();
    for (const v of [...list.querySelectorAll('.st-row:not([data-kind="tile"], .sub) > .st-v')].filter(seen)) {
      const row = v.closest('.st-row'), at = (row.getBoundingClientRect().right - v.getBoundingClientRect().right) / U;
      if ([...row.querySelectorAll('.st-go, .st-ck, .sw')].some(seen)) ends.add(Math.round(at / 3));
      else if (!near(at, 40, 2)) say('a value without a sign ends ' + n1(at) + ' from the edge of its row, not 40: ' + row.dataset.key);
    }
    if (ends.size > 1) say('values end at ' + ends.size + ' places in one list');
  }
  // a grid of tiles reaches from margin to margin
  for (const grid of all('.lib-grid, .sgrid, .sbody:is(.wishlist, .deals, .catalog.grid), .mg-row')) {
    const r = [...grid.querySelectorAll('.lface, .sfwrap, .mcell')].filter((e) => !e.closest('.focus')).map((e) => e.getBoundingClientRect()).filter((x) => x.width);
    const end = (innerWidth - Math.max(...r.map((x) => x.right))) / U;
    if (r.some((x) => x.top > r[0].top + 1) && !near(end, 230, 3)) say(name(grid) + ' ends ' + n1(end) + ' from the right edge, not 230');   // a second row: the first is full
  }
  // from heading to heading every row has a picture in front, or none
  for (const list of all('.st-list')) {
    let has = [], no = [];
    const end = () => { if (has.length && no.length) say('rows with and without a picture under one heading: ' + [...has.slice(0, 2), '|', ...no.slice(0, 2)].join(' ')); has = []; no = []; };
    for (const el of list.children) {
      if (el.matches('.st-head')) end();
      else if (el.matches('.st-row:not([data-kind="tile"], [data-kind="card"], [data-kind="status"], .sub)')) (el.querySelector('.st-lead:not([hidden])') ? has : no).push(el.dataset.key);
    }
    end();
  }
  // the right edge of a row says what it does, once
  for (const row of all('.st-row[data-kind="nav"]')) if (!['page', 'lock', 'bin'].includes(row.dataset.end)) say('a row that opens a page without the arrow: ' + row.dataset.key);
  for (const row of all('.st-row[data-kind="item"], .st-row[data-kind="toggle"]')) if (row.dataset.end) say('a mark too many: ' + row.dataset.key);
  // dialogs: the buttons at the right, the main one first
  for (const row of all('.ask-btns')) {
    const b = [...row.children].filter(seen); if (!b.length || row.closest('.pin, .pair')) continue;
    const box = row.getBoundingClientRect(); if (Math.abs(box.right - b.at(-1).getBoundingClientRect().right) > 8 * U) say('dialog buttons not at the right');
    const quiet = b.map((x) => x.classList.contains('ghost')); if (quiet[0] && quiet.includes(false)) say('dialog: the main button is not the first');
  }
  // no size of its own
  for (const el of document.querySelectorAll('#app *')) if ([...el.childNodes].some((n) => n.nodeType === 3 && n.data.trim()) && !el.closest('.ph, .pt-pad') && seen(el)) {   // .ph: the name on a drawn cover; .pt-pad: letters of the drawn gamepad, whichever way its page was opened
    const s = parseFloat(getComputedStyle(el).fontSize) / U; if (s < 69 && !near(s, fonts, .8)) say('text ' + name(el) + ' ' + n1(s));
  }
  return bad;
}

function inPage() {
  const U = (() => { const p = document.createElement('i'); p.style.cssText = 'position:absolute;width:calc(1000 * var(--u))'; document.body.append(p); const w = p.getBoundingClientRect().width / 1000; p.remove(); return w; })();
  const r1 = (n) => Math.round(n / U * 10) / 10;
  const shown = (el) => !el.closest('[inert],[hidden],.sr-only') && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  const cls = (el) => { for (let e = el, up = ''; e && e !== document.body; e = e.parentElement) { const c = [...e.classList].filter((x) => !/^(on|focus|is-|active|shown|ringable|in$)/.test(x)); if (c.length) return '.' + c.slice(0, 2).join('.') + up; if (e.id) return '#' + e.id + up; up = '>' + e.tagName.toLowerCase() + up; } return el.tagName; };
  const out = { u: U, w: r1(innerWidth), h: r1(innerHeight), texts: [], boxes: [], icons: [] };
  const inWin = (r) => r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight;
  for (const el of document.querySelectorAll('#app *')) {
    if (!shown(el)) continue;
    const r = el.getBoundingClientRect();
    if (!inWin(r)) continue;
    const cs = getComputedStyle(el);
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.data.trim());
    const at = { c: cls(el), l: r1(r.left), t: r1(r.top), w: r1(r.width), h: r1(r.height) };
    if (own || el.tagName === 'INPUT') {
      const m = /[\d.]+\)$/.exec(cs.color), a = cs.color.startsWith('rgba') ? parseFloat(m[0]) : 1;
      let o = 1; for (let e = el; e; e = e.parentElement) o *= +getComputedStyle(e).opacity;
      const g = document.createRange(); g.selectNodeContents(el); const q = g.getBoundingClientRect();
      out.texts.push({ ...at, tl: r1(q.left), tr: r1(q.right), fs: r1(parseFloat(cs.fontSize)), fw: +cs.fontWeight, a: Math.round(a * o * 100) / 100, x: el.textContent.trim().slice(0, 30) });
    }
    if (el.matches('button, input, a, [role="button"], [tabindex], .fs-panel, .fr-panel, .ask-box, .menu-list, .card, .hints, .st-row, .toast')) out.boxes.push({ ...at, tag: el.tagName.toLowerCase(), rad: r1(parseFloat(cs.borderTopLeftRadius)), x: (el.getAttribute('aria-label') || el.textContent || '').trim().slice(0, 30) });
    if (el.tagName.toLowerCase() === 'svg') { const b = el.closest('button, a, [role="button"]')?.getBoundingClientRect(); out.icons.push({ ...at, sw: parseFloat(cs.strokeWidth) || 0, dx: b ? r1(r.left + r.width / 2 - b.left - b.width / 2) : null, dy: b ? r1(r.top + r.height / 2 - b.top - b.height / 2) : null, bw: b ? r1(b.width) : 0 }); }
  }
  return out;
}
/** A message must not lie over anything that can be pressed (what scrolls under it is not meant). */
async function message() {
  const { toast, hideToast } = await import('/js/parts/toast.js'), el = document.getElementById('toast'), over = [];
  toast('A message of the usual length, with a button at its end', 60000, { action: { label: 'Undo', key: 'undo', run() {} } });
  await new Promise((r) => setTimeout(r, 60));
  const t = el.getBoundingClientRect(), rolls = (e) => { for (let x = e.parentElement; x; x = x.parentElement) if (/auto|scroll/.test(getComputedStyle(x).overflowY)) return true; return false; };
  for (const b of document.querySelectorAll('#app :is(button, input)')) {
    const r = b.getBoundingClientRect();
    if (el.contains(b) || b.closest('[inert],[hidden]') || !r.width || !b.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) || rolls(b)) continue;
    if (Math.min(r.right, t.right) - Math.max(r.left, t.left) > 2 && Math.min(r.bottom, t.bottom) - Math.max(r.top, t.top) > 2) over.push('a message lies over .' + [...b.classList].join('.'));
  }
  hideToast();
  return [...new Set(over)];
}
/* eslint-enable no-undef */

async function main() {
  const quick = !!arg('quick', false);
  const routes = arg('routes', null) ? String(arg('routes')).split(',') : quick ? QUICK : execFileSync(process.execPath, [path.join(ROOT, 'tools/legible.mjs'), '--list'], { encoding: 'utf8' }).trim().split(/\r?\n/).filter((x, i, all) => all.indexOf(x) === i);
  const sizes = String(arg('sizes', quick ? '1280x720,3440x1440' : '1280x720,1920x1080,2560x1440,3440x1440,5120x1440')).split(',').map((s) => s.split('x').map(Number));
  const at = +arg('port', 0), lang = arg('lang', 'ru'), shots = arg('shots', null), table = arg('table', null);
  const jobs = +arg('jobs', Math.max(1, Math.min(2, Math.floor(os.freemem() / 2 ** 30 / 2))));
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port: at, base: '/' }), port = srv.address().port, all = {}, todo = [...routes], found = new Map();
  let nr = 0;
  await Promise.all(Array.from({ length: jobs }, async (_, n) => {
    const b = await launch({ port: at && at + 1 + n, browser: 'edge', width: sizes[0][0], height: sizes[0][1] });
    try {
      for (let route = todo.shift(); route; route = todo.shift()) {
        await b.go(`http://127.0.0.1:${port}/?n=${++nr}#${route}${/&(pad|kbd)/.test(route) ? '' : '&kbd'}&lang=${lang}`, 1300 + 230 * (/keys=([^&]*)/.exec(route)?.[1].split('.').length || 0));
        await b.js(`{ const s = document.createElement('style'); s.textContent = ${JSON.stringify(FLAT)}; document.head.append(s); } 0`);
        for (const [w, h] of sizes) {
          await b.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
          await b.sleep(260);
          if (table) (all[route] ||= {})[`${w}x${h}`] = await b.js(`(${inPage})()`);
          for (const l of b.logs.splice(0)) if (/^\[(exception|error)\]/.test(l) && !EXPECTED.test(l)) found.set('console ' + l.slice(0, 160), [route]);   // a screen that did not open is not aligned
          const measure = () => b.js(`(${compare})(${JSON.stringify(GRID)}, ${JSON.stringify(FONTS)})`);
          let off = await measure();
          if (off.length) { await b.sleep(900); off = await measure(); }   // a slow machine may still be laying out the new size: what is wrong stays wrong
          for (const what of [...off, ...await b.js(`(${message})()`)]) {
            if (TOLERATED.some((x) => what.startsWith(x.what) && (!x.route || x.route.test(route)))) continue;
            if (!found.has(what)) found.set(what, []);
            found.get(what).push(`${route} ${w}x${h}`);
          }
          if (shots) await b.shot(path.join(shots, `${route.replace(/[^\w.-]+/g, '_')}-${w}x${h}.png`));
        }
      }
    } finally { await b.close(); }
  }));
  srv.close();
  if (table) fs.writeFileSync(table, JSON.stringify(all));
  for (const [what, at] of [...found].sort((a, b) => b[1].length - a[1].length)) console.log(`${what}   (${at.length}: ${at.slice(0, 3).join(', ')})`);
  console.log(`${routes.length} screens, ${sizes.length} sizes: ${found.size ? found.size + ' things off the grid (docs/ui-rules.md, "The grid")' : 'all on the grid'}`);
  return found.size ? 1 : 0;
}
process.exit(await main());
