// Does Hex work with a finger? Opens the mock UI in headless Edge at the size of a Steam Deck, sends real touch input over the DevTools
// protocol and checks: tap, long press (the "..." menu), flicks, swipe back, and how large the things to tap are in millimetres.
//   node tools/touch.mjs [--shots=<dir>] [--sizes] [--mouse]     --mouse: the finger arrives as a mouse, as gamescope may send it
// Node 22+. One browser, about a minute. The profile goes to TEMP.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const SHOTS = arg('shots', ''), MOUSE = !!arg('mouse', false), SIZES = !!arg('sizes', false), port = +arg('port', 8970);
const W = 1280, H = 800, MM = 25.4 * 7 / Math.hypot(W, H);   // a 7 inch panel: millimetres per pixel
const FINGER = 7;   // mm: the least a thumb hits every time

let failed = 0, nr = 0;
const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port, base: '/' });
const b = await launch({ port: port + 1, browser: 'edge', width: W, height: H });
const ok = (name, yes, note = '') => { if (!yes) failed++; console.log(`${yes ? 'ok  ' : 'FAIL'} ${name}${note ? '  ' + note : ''}`); };
const open = (route, settle = 1200) => b.go(`http://127.0.0.1:${port}/?n=${++nr}#${route}&lang=en${MOUSE ? '&deck' : ''}`, settle);

const touch = (type, x, y) => (MOUSE
  ? b.send('Input.dispatchMouseEvent', { type: { touchStart: 'mousePressed', touchMove: 'mouseMoved', touchEnd: 'mouseReleased' }[type], x, y, button: 'left', buttons: type === 'touchEnd' ? 0 : 1, clickCount: 1 })
  : b.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] }));
let last = [0, 0];
const down = async (x, y) => { last = [x, y]; if (MOUSE) await b.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y, buttons: 0 }); await touch('touchStart', x, y); };
const up = () => touch('touchEnd', ...last);
const tap = async (x, y, wait = 700) => { await down(x, y); await b.sleep(60); await up(); await b.sleep(wait); };
const hold = async (x, y, wait = 500) => { await down(x, y); await b.sleep(750); await up(); await b.sleep(wait); };
const swipe = async (x0, y0, x1, y1, { steps = 10, wait = 900 } = {}) => {
  await down(x0, y0);
  for (let i = 1; i <= steps; i++) { last = [x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps]; await touch('touchMove', ...last); await b.sleep(14); }
  await up(); await b.sleep(wait);
};
const at = (sel, n = 0) => b.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((x) => x.checkVisibility() && x.getBoundingClientRect().right > 0 && x.getBoundingClientRect().left < innerWidth && x.getBoundingClientRect().top > 0 && x.getBoundingClientRect().bottom < innerHeight)[${n}]; if (!e) return null; const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
const place = () => b.js(`(() => { const a = document.getElementById('app').dataset; return a.screen + (a.overlay ? '>' + a.overlay : ''); })()`);
const menu = () => b.js(`!document.getElementById('menu').hidden && document.querySelectorAll('#menu .menu-item').length`);
const shot = async (name) => { if (SHOTS) await b.shot(path.join(SHOTS, name + '.png')); };

try {
  await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });
  if (!MOUSE) await b.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });

  // Home
  await open('home/0');
  const focused = () => b.js(`document.querySelector('#home .tile.focus')?.dataset.id`);
  const f0 = await focused();
  let p = await at('#home .tile', 3);
  await tap(...p);
  const f1 = await focused();
  ok('Home: a tap chooses a tile', f1 !== f0 && await place() === 'home', `${await place()}`);
  await tap(...await at('#home .tile.focus'), 1100);
  ok('Home: a tap on the chosen tile acts', await b.js(`Object.keys((await import('/js/state.js')).state.running || {}).length > 0 || document.getElementById('app').dataset.screen === 'page' || !!document.querySelector('.stage:not([hidden])')`.replace(/^/, '(async () => ').concat(')()')), await place());
  await open('home/0');
  await hold(...await at('#home .tile', 2));
  ok('Home: a long press opens the menu', await menu() > 1);
  await shot('home-hold');
  await open('home/0');
  p = await at('#home .tile', 3);
  await swipe(p[0], p[1], p[0] - 500, p[1], { wait: 1300 });
  ok('Home: a flick moves the row', await focused() !== f0, `${f0} -> ${await focused()}`);
  await open('home/0');
  await swipe(700, 620, 700, 200);
  const info = () => b.js(`document.getElementById('app').dataset.details === '1'`);
  ok('Home: a swipe up shows the game', await place() === 'page' && await info(), await place());
  await swipe(700, 650, 700, 250);
  const rolled = await b.js(`document.querySelector('#page .pscroll').scrollTop`);
  ok('Details: a flick scrolls them', rolled > 100, `${Math.round(rolled)} px`);
  for (let i = 0; i < 4 && await place() !== 'home'; i++) await swipe(700, 250, 700, 700);
  ok('Details: pulled down at the top they lead back Home', await place() === 'home', await place());
  await open('home/0&colls&rows=', 2200);
  const row = () => b.js(`document.querySelector('#home .hr-row.cur')?.dataset.id`), r0 = await row();
  await swipe(700, 620, 700, 300);
  ok('Rows of Home: a swipe goes to the next one', await row() !== r0, `${r0} -> ${await row()}`);
  for (let i = 0; i < 6; i++) await swipe(700, 250, 700, 700, { wait: 400 });
  ok('Rows of Home: swiping down leads back to the tiles', !(await b.js(`(async () => { const s = (await import('/js/state.js')).state; return s.homeRows; })()`)));

  // a layer over Home takes the finger: nothing under a PIN pad moves
  await open('home/0&pinned');
  await b.js(`import('/js/parts/pinpad.js').then((m) => { m.askPin({ title: 'PIN', run: async () => 1 }); })`);
  const key = await at('.pin-key', 7);
  await swipe(...key, key[0], 100);
  ok('PIN pad: a swipe does not reach Home under it', await place() === 'home' && await b.js(`import('/js/parts/pinpad.js').then((m) => m.isPinOpen())`), await place());

  // Library
  await open('library/all');
  const top = (sel) => b.js(`document.querySelector('${sel}').scrollTop`);
  await swipe(640, 650, 640, 150);
  ok('Library: a flick scrolls', await top('#library .lib-scroll') > 300, `${Math.round(await top('#library .lib-scroll'))} px`);
  ok('Library: scrolling opened nothing', await place() === 'library' && !(await menu()));
  await hold(...await at('#library .lcell', 3));
  ok('Library: a long press opens the menu', await menu() > 1 && await place() === 'library');
  await shot('library-hold');
  await tap(20, 400);
  ok('Library: a tap beside the menu closes it, no more', !(await menu()) && await place() === 'library', await place());
  await tap(...await at('#library .lcell', 3), 1300);
  ok('Library: a tap opens the game', await place() === 'page');
  await swipe(640, 600, 640, 200);
  ok('Game page: a swipe up shows the details', await info(), await place());
  await shot('page-details');
  await swipe(4, 400, 420, 410);
  ok('Game page: a swipe from the left edge leads back', await place() === 'library', await place());

  // Rows and overlays
  await open('settings/launchers');
  const st = '#settings .st-list';
  await swipe(600, 650, 600, 200);
  ok('Settings: a flick scrolls', await top(st) > 30, `${Math.round(await top(st))} px`);
  await swipe(4, 400, 420, 410);
  await swipe(4, 400, 420, 410);
  ok('Settings: swipe back leaves', await place() === 'home', await place());
  await open('store/deals', 1800);
  await swipe(640, 650, 640, 150);
  ok('Store: a flick scrolls', await b.js(`Math.max(...[...document.querySelectorAll('#store *')].map((e) => e.scrollTop))`) > 100);
  await open('storepage/steam:1145350', 1800);
  await swipe(1000, 600, 1000, 100);
  await swipe(300, 600, 300, 200, { wait: 1200 });
  ok('Store page: a swipe up shows the details', await info());
  await swipe(300, 200, 300, 600, { wait: 1200 });
  ok('Store page: a swipe down hides them', !(await info()) && await place() === 'storepage', await place());
  await swipe(4, 400, 420, 410, { wait: 1200 });
  ok('Store page: a swipe from the edge leads back', await place() !== 'storepage', await place());
  await open('home/0');
  await tap(...await at('#topbar .round-btn[aria-label="Search"]'), 900);
  ok('Search opens with a tap', await place() === 'home>search');
  ok('Search: a finger gets a keyboard', MOUSE ? await b.js(`!!document.querySelector('.osk.shown')`) : await b.js(`document.activeElement.tagName === 'INPUT'`));
  await shot('search');
  await open('home/0');
  p = await at('#topbar .round-btn[aria-label="Search"]');
  await tap(p[0], p[1] + 30, 900);
  ok('A tap a little beside a small button counts for it', await place() === 'home>search', await place());
  for (const [name, route, sel] of [['Details', 'page/7&info', '#page .prow'], ['Store', 'store/catalog', '#store .crow-items']]) {
    await open(route, 2200);
    const row0 = `[...document.querySelectorAll('${sel}')].find((e) => e.scrollWidth > e.clientWidth + 40 && e.checkVisibility())`;
    const y = await b.js(`(() => { const e = ${row0}; if (!e) return 0; e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return r.top + r.height / 2; })()`);
    if (!y) { ok(name + ': a row to push sideways', false, 'none found'); continue; }
    await swipe(900, y, 400, y, { wait: 1200 });
    ok(name + ': a row follows the finger sideways', await b.js(`${row0}.scrollLeft`) > 100, `${Math.round(await b.js(`${row0}.scrollLeft`))} px`);
  }

  // the text size of a first start
  await b.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, screenWidth: 1280, screenHeight: 800, deviceScaleFactor: 1, mobile: false });
  for (const [mm, want] of [[178, '1.25'], [203, '1.12'], [340, '']]) {
    await open('wizard/0&panel=' + mm, 1500);
    ok(`First start on ${mm} mm: text size ${want || 'as usual'}`, await b.js(`document.documentElement.style.getPropertyValue('--text')`) === want);
  }
  await open('home/0&panel=178');
  ok('Later starts leave the text size alone', !(await b.js(`document.documentElement.style.getPropertyValue('--text')`)));

  if (SIZES) {
    for (const route of ['home/0', 'library/all', 'page/7', 'page/7&info', 'store/deals', 'store/wishlist', 'storepage/steam:1145350', 'settings', 'settings/window', 'settings/launchers', 'home/0&manage', 'downloads', 'storage', 'stats', 'trophies&tmock', 'friends&fmock', 'media', 'library/all&sheet', 'home/0&system', 'home/0&saves', 'wizard', 'whatplay']) {
      await open(route, 2200);
      const small = await b.js(`(() => {
        const seen = new Map(), layer = ['couch', 'fsheet', 'menu'].map((i) => document.getElementById(i)).find((e) => e && !e.hidden && e.checkVisibility()) || document;
        for (const e of layer.querySelectorAll('button, [role=button], input')) {
          const r = e.getBoundingClientRect();
          if (!r.width || r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left > innerWidth || e.closest('[inert], [hidden]') || !e.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) continue;
          const x = r.left + r.width / 2, y = r.top + r.height / 2, hit = (a, c) => { const t = document.elementFromPoint(a, c); return t && (t === e || e.contains(t)); };
          if (!hit(x, y)) continue;
          let u = 0, d = 0, l = 0, g = 0;
          while (u < 40 && hit(x, y - u - 1)) u++; while (d < 40 && hit(x, y + d + 1)) d++; while (l < 40 && hit(x - l - 1, y)) l++; while (g < 40 && hit(x + g + 1, y)) g++;
          const w = Math.min(l + g + 1, 81) * ${MM}, h = Math.min(u + d + 1, 81) * ${MM};
          if (Math.min(w, h) < ${FINGER}) seen.set((e.className || e.tagName).toString().split(' ').slice(0, 2).join('.'), [w.toFixed(1), h.toFixed(1), (e.getAttribute('aria-label') || e.innerText || '').trim().slice(0, 24)].join(' x ').replace(/ x (?=\\D*$)/, '  '));
        }
        return [...seen].map(([k, v]) => k + ' ' + v);
      })()`);
      console.log(`${route}: ${small.length ? small.join(' | ') : 'all at least ' + FINGER + ' mm'}`);
    }
  }
  const bad = b.logs.filter((l) => /^\[(exception|error)\]/.test(l));
  ok('no console errors', !bad.length, bad.slice(0, 3).join(' | ').slice(0, 300));
} finally {
  b.close(); srv.close();
}
console.log(failed ? `\n${failed} findings` : '\nall good');
setTimeout(() => process.exit(failed ? 1 : 0), 1700);
