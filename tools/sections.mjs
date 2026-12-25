// LB / RB on every screen (docs/ui-rules.md): they switch the sections of the screen one is on, stop at the first and the last, bring the
// focus into the section or back to where one was, and do nothing on a screen without sections or behind a menu, a sheet or a viewer.
//   node tools/sections.mjs [--port=<n>]      Node 22+. One headless Edge on the mock UI, about two minutes. The profile goes to TEMP.
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const at = +(process.argv.find((x) => x.startsWith('--port='))?.slice(7) || 0);
const srv = await serve(path.join(ROOT, 'crates/hex-app/ui'), { port: at, base: '/' }), port = srv.address().port;
const b = await launch({ port: at && at + 1, browser: 'edge', width: 1280, height: 800 });
let failed = 0, nr = 0;
const ok = (name, yes, note = '') => { if (!yes) failed++; console.log(`${yes ? 'ok  ' : 'FAIL'} ${name}${note ? '  ' + note : ''}`); };
const open = (route) => b.go(`http://127.0.0.1:${port}/?n=${++nr}#${route}&lang=en&kbd`, 2200);
const press = async (dir) => { for (const type of ['rawKeyDown', 'keyUp']) await b.send('Input.dispatchKeyEvent', { type, key: 'Arrow' + dir, code: 'Arrow' + dir, windowsVirtualKeyCode: dir === 'Left' ? 37 : 39, modifiers: 2 }); await b.sleep(900); };
/** What a person sees: the screen, the section, the focused thing, the scroll positions, whether the bar names the buttons. */
const look = () => b.js(`(() => {
  const a = document.getElementById('app').dataset, layer = a.overlay ? document.getElementById(a.overlay) : document.querySelector('.screen.active');
  const seen = (e) => e.checkVisibility({ opacityProperty: true }), text = (e) => (e ? (e.dataset.id || e.getAttribute('aria-label') || e.innerText).replace(/\\s+/g, ' ').trim().slice(0, 50) : '');
  const tabs = [...layer.querySelectorAll('.lseg, #store-tabs button, .st-tab, [role=tab]')].filter(seen), on = tabs.find((e) => e.classList.contains('active'));
  const mark = [...layer.querySelectorAll('.focus, .is-focus, .on')].filter((e) => seen(e) && e.matches('button, [role=option], .mcell, .stt-day'))[0], r = mark && mark.getBoundingClientRect();
  return { place: a.screen + '>' + (a.overlay || ''), tabs: tabs.length, at: on ? tabs.indexOf(on) : -1, mark: text(mark), inTab: !!mark && tabs.includes(mark), inView: !r || r.top >= 0 && r.bottom <= innerHeight,
    top: [...layer.querySelectorAll('*')].filter((e) => e.scrollTop > 0).map((e) => Math.round(e.scrollTop)).join(), said: document.getElementById('hints').innerText.match(/Tabs|Month/) !== null };
})()`);
const same = (x, y) => JSON.stringify([x.place, x.at, x.mark, x.top]) === JSON.stringify([y.place, y.at, y.mark, y.top]);
const say = (x) => `${x.place} section ${x.at + 1}/${x.tabs} "${x.mark}"`;

try {
  await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });

  await open('home/0');
  let s = await look(); await press('Left');
  ok('home: nothing left of Games', same(s, await look()));
  await press('Right'); s = await look();
  ok('home: Store', s.place === 'store>', say(s));
  await b.key('Escape', 900); ok('store: Back leads to Home', (await look()).place === 'home>');

  // [route, keys that move away from the first item]
  for (const [route, keys] of [['library/installed', ['ArrowRight', 'ArrowDown']], ['library/installed&huge', ['ArrowRight', ...Array(6).fill('ArrowDown')]], ['store/wishlist', ['ArrowRight']], ['stats', []], ['page/1&trolist&tropins', ['ArrowDown', 'ArrowDown']], ['whatplay&next', []], ['settings', ['ArrowRight', 'ArrowDown']]]) {
    await open(route);
    s = await look();
    if (s.tabs < 2) { ok(route + ': has sections', false, say(s)); continue; }
    ok(route + ': the bar names the buttons', s.said);
    for (let i = 0; i < s.tabs && (await look()).at > 0; i++) await press('Left');
    s = await look(); await press('Left');
    ok(route + ': stops at the first', s.at === 0 && same(s, await look()), say(s));
    for (const k of keys) await b.key(k, 250);
    const from = await look();
    for (let i = 1; i < from.tabs; i++) {
      await press('Right');
      const n = await look();
      ok(`${route}: section ${i + 1}`, n.place === from.place && n.at === i && n.said && n.inView && !n.inTab, say(n));
    }
    s = await look(); await press('Right');
    ok(route + ': stops at the last', same(s, await look()), say(s));
    for (let i = 1; i < from.tabs; i++) await press('Left');
    s = await look();
    ok(route + ': back in the first' + (keys.length ? ', where one was' : ''), s.at === 0 && s.inView && (!keys.length || s.mark === from.mark), `${say(s)}, was "${from.mark}"`);
  }

  await open('media');
  s = await look(); ok('media: the bar names the buttons', s.said);
  await press('Left'); ok('media: stops at the first month', same(s, await look()));
  await press('Right'); let n = await look();
  ok('media: the next month', n.mark !== s.mark && n.inView, n.mark);
  for (let i = 0; i < 40; i++) { const was = await look(); await press('Right'); n = await look(); if (same(was, n)) break; }
  ok('media: stops at the last month', !!n.mark, n.mark);
  await b.key('Enter', 1200); s = await look(); await press('Left'); await press('Right'); await b.key('Escape', 900);
  ok('media: nothing moves behind the viewer', !s.said && (await look()).mark === n.mark);

  for (const route of ['trophies', 'friends&fmock', 'settings/screen', 'downloads', 'page/0', 'page/0&info', 'storepage/steam:1245620', 'search/an', 'storage', 'page/0&manage', 'page/1&news', 'library/all&pick=3']) {
    await open(route);
    s = await look(); await press('Right'); await press('Left'); await press('Left');
    n = await look(); ok(route + ': no sections', !s.said && !n.said && same(s, n), say(n));
  }
  for (const [name, route, act] of [['a menu', 'library/all', () => b.key('ContextMenu', 700)], ['a sheet', 'library/all', () => b.key('F2', 900)], ['the system menu', 'store/deals', () => b.key('F10', 900)]]) {
    await open(route); s = await look();
    await act(); const said = (await look()).said;
    await press('Right'); n = await look();
    ok('behind ' + name + ': nothing moves', !said && s.at === n.at && s.place === n.place && s.mark === n.mark, say(n));
  }
  const bad = b.logs.filter((l) => /^\[(exception|error)\]/.test(l));
  ok('no errors of the page', !bad.length, bad.slice(0, 3).join(' | ').slice(0, 300));
} finally { b.close(); srv.close(); }
console.log(failed ? `\n${failed} failed` : '\nall well');
setTimeout(() => process.exit(failed ? 1 : 0), 1600);
