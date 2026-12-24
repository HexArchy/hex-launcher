// The phone page in a headless browser of phone size against the real server with made-up games (crates/hex-phone/examples/demo.rs, 127.0.0.1
// only): pairs with the code of the link, swipes, taps, types, starts a game, asks before sleep, is removed. Fails on a wrong step or a console error.
//   node tools/phone-page.mjs [--shots=<folder>] [--size=390x844] [--lang=ru]
// Node 22+. Needs `cargo build -p hex-phone --example demo` first (or lets cargo do it).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => process.argv.find((x) => x.startsWith('--' + k + '='))?.split('=').slice(1).join('=') || d;
const SHOTS = arg('shots', ''), [W, H] = arg('size', '390x844').split('x').map(Number), LANG = arg('lang', 'ru');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hexphone-'));
let bad = 0;
const check = (name, ok, more = '') => { console.log((ok ? 'ok   ' : 'FAIL ') + name + (ok ? '' : '  ' + more)); if (!ok) bad++; };

const b = await launch({ port: 9360 + (process.pid % 200), width: W, height: H, scale: 3, browser: process.platform === 'win32' ? 'edge' : 'chrome', mobile: true });
await b.send('Emulation.setUserAgentOverride', { userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1', acceptLanguage: LANG });
// covers to look at
for (let i = 0; i < 9; i++) {
  const wide = i > 6, [w, h] = wide ? [1280, 720] : [320, 480];
  const data = await b.js(`(() => { const c = document.createElement('canvas'); c.width = ${w}; c.height = ${h}; const x = c.getContext('2d'); const hue = ${(i * 67) % 360};
    const g = x.createLinearGradient(0, 0, ${w}, ${h}); g.addColorStop(0, 'hsl(' + hue + ' 45% 46%)'); g.addColorStop(1, 'hsl(' + (hue + 50) + ' 55% 12%)'); x.fillStyle = g; x.fillRect(0, 0, ${w}, ${h});
    x.globalAlpha = .25; x.fillStyle = '#fff'; x.beginPath(); x.arc(${w} * .68, ${h} * .32, ${h} * .2, 0, 7); x.fill(); x.globalAlpha = .5; x.fillStyle = '#000'; x.beginPath(); x.moveTo(0, ${h}); x.lineTo(${w} * .35, ${h} * .5); x.lineTo(${w} * .6, ${h} * .75); x.lineTo(${w}, ${h} * .45); x.lineTo(${w}, ${h}); x.fill();
    return c.toDataURL('image/jpeg', .85).split(',')[1]; })()`);
  fs.writeFileSync(path.join(tmp, (wide ? 'wide' : 'cover') + i + '.jpg'), Buffer.from(data, 'base64'));
}

// a small clip when ffmpeg is here, else only its size matters
if (spawnSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=s=1280x720:r=30:d=6', '-b:v', '4M', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', path.join(tmp, 'clip.mp4')], { windowsHide: true }).status !== 0) fs.writeFileSync(path.join(tmp, 'clip.mp4'), Buffer.alloc(2.5e6, 7));

const pc = spawn('cargo', ['run', '-q', '-p', 'hex-phone', '--example', 'demo', '--', tmp, LANG], { cwd: ROOT, stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true });
const lines = [];
let rest = '';
pc.stdout.on('data', (d) => { rest += d; const l = rest.split('\n'); rest = l.pop(); lines.push(...l.map((x) => x.trim())); });
const until = async (test, ms = 8000) => { for (let i = 0; i < ms / 50; i++) { const r = await test(); if (r) return r; await b.sleep(50); } return null; };
const said = (start, ms) => until(() => { const i = lines.findIndex((l) => l.startsWith(start)); return i >= 0 && lines.splice(0, i + 1).pop(); }, ms);
const show = (what) => pc.stdin.write(what + '\n');
const seen = (id) => b.js(`(() => { const e = document.getElementById('${id}'); return !!e && e.checkVisibility(); })()`);
const text = (id) => b.js(`document.getElementById('${id}').textContent.trim()`);
const box = (sel) => b.js(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
const touch = (type, x, y) => b.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] });
const tap = async (sel) => { const p = await box(sel); await touch('touchStart', p.x, p.y); await b.sleep(40); await touch('touchEnd'); await b.sleep(250); };
const swipe = async (dx, dy) => { const p = await box('#pad'); await touch('touchStart', p.x, p.y); for (let i = 1; i <= 6; i++) { await touch('touchMove', p.x + (dx * i) / 6, p.y + (dy * i) / 6); await b.sleep(12); } await touch('touchEnd'); };
const shot = async (name) => { if (!SHOTS) return; await b.sleep(700); fs.mkdirSync(SHOTS, { recursive: true }); await b.shot(path.join(SHOTS, `${name}-${W}x${H}.png`)); };
const fits = async (name) => check(name + ': nothing wider than the screen, controls at least 40 px', await b.js(`document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('button, input, textarea')].filter((e) => e.checkVisibility()).every((e) => e.getBoundingClientRect().height >= 40)`));

try {
  const link = (await said('open ', 300000)).slice(5), origin = new URL(link).origin;
  // without a code first
  await b.go(origin + '/', 700);
  check('an unknown phone is asked for the code', await seen('pair'));
  await fits('pairing');
  await shot('pair');
  await b.js(`document.getElementById('code').value = 'WRONGC0D'; document.querySelector('#pairForm .main').click()`);
  check('a wrong code is said', await until(() => text('pairError')));
  await b.js(`location.replace(${JSON.stringify(link)}); setTimeout(() => location.reload(), 50)`);
  check('the link pairs', await said('paired iPhone'));
  await until(() => seen('remote'));
  check('the code is out of the address and the history', !(await b.js('location.href')).includes('#') && (await b.js('history.length')) <= 3);
  await fits('remote');
  await shot('remote');

  await swipe(80, 0); check('swipe right', await said('step Right'));
  await swipe(0, -80); check('swipe up', await said('step Up'));
  await swipe(0, 170); check('a long swipe is several steps', (await said('step Down')) && (await said('step Down')));
  await tap('#pad'); check('tap is confirm', await said('step Ok'));
  await tap('#back'); check('back', await said('step Back'));
  await b.js(`const l = document.getElementById('level'); l.value = 20; l.dispatchEvent(new Event('input'))`); check('volume', await said('volume 20'));
  await tap('#mute'); check('mute', (await said('mute true')) && (await until(() => b.js(`document.getElementById('volume').classList.contains('off')`))));

  show('ask');
  check('a field on the TV opens the text line', await until(() => seen('field')));
  await b.js(`document.getElementById('fieldText').focus()`);
  await b.send('Input.insertText', { text: 'Привет, Hades' });
  check('typing arrives', await said('text 6 "Привет, Hades" false'));
  await shot('typing');
  await b.key('Enter', 100);
  check('Enter confirms', await said('text 6 "Привет, Hades" true'));
  show('settings');
  await until(async () => (await text('fieldLabel')) === 'Ключ Steam');
  check('a field in settings does not show what is in it', (await b.js(`document.getElementById('fieldText').value`)) === '');
  lines.length = 0;
  await b.js(`document.getElementById('fieldText').focus()`); await b.send('Input.insertText', { text: 'KEY' }); await said('text 5 "KEY" false'); await b.key('Enter', 100); await tap('#pad');
  await b.sleep(300);
  check('and is not confirmed from here, nor steered', !lines.some((l) => l.endsWith('true') || l.startsWith('step')), lines.join('; '));
  show('away'); await b.sleep(400); await shot('away');
  show('home'); await b.sleep(300);

  await tap('#tabGames');
  await until(() => b.js(`document.querySelectorAll('.game img.on').length > 5`));
  await fits('games');
  await shot('games');
  await b.js('scrollTo(0, document.body.scrollHeight)');
  check('more games while scrolling', await until(() => b.js(`document.querySelectorAll('.game').length > 45`)));
  await b.js(`scrollTo(0, 0); const q = document.getElementById('query'); q.value = 'hades'; q.dispatchEvent(new Event('input'))`);
  check('search', await until(() => b.js(`[...document.querySelectorAll('.game')].length === 10 && [...document.querySelectorAll('.game')].every((g) => /Hades/.test(g.textContent))`)));
  await tap('.game');
  await until(() => b.js(`!document.querySelector('#sheetBody .note').hidden`));
  await fits('game');
  await shot('game');
  // "Play next": from a game's sheet, then its own page
  check('without games in it there is no "Play next"', !(await seen('tabNext')));
  await tap('#sheetBody .plain'); check('added to "Play next"', await said('place demo:0 true last'));
  for (const id of [1, 2]) {
    await b.js(`(() => { const q = document.getElementById('query'); q.value = ${JSON.stringify(['', "baldur", 'balatro'][id])}; q.dispatchEvent(new Event('input')); })()`);
    await until(() => b.js(`document.querySelector('.game')?.dataset.id === 'demo:${id}'`));
    await tap('.game'); await tap('#sheetBody .plain'); check('and another', await said(`place demo:${id} true last`));
  }
  await until(() => seen('tabNext'));
  await tap('#tabNext');
  const order = () => b.js(`[...document.querySelectorAll('#queue li .open')].map((e) => e.textContent).join('|')`);
  check('it has its own page, in order', await until(async () => (await order()) === "Hades II|Baldur's Gate 3|Balatro"), await order());
  await b.sleep(2300); await fits('play next'); await shot('next');
  await tap('#queue li:nth-child(3) .icon'); check('one up', await said("place demo:2 true demo:1") && (await order()) === "Hades II|Balatro|Baldur's Gate 3", await order());
  await tap('#queue li:nth-child(1) .icon:last-child'); check('one down', await said('place demo:0 true demo:1') && (await order()) === "Balatro|Hades II|Baldur's Gate 3", await order());
  await tap('#queue li:nth-child(2) .icon:last-child'); check('down to the end', await said('place demo:0 true last'));
  await b.sleep(400); check('the PC agrees', (await order()) === "Balatro|Baldur's Gate 3|Hades II", await order());
  for (const id of [2, 1, 0]) { await tap('#queue .open'); await tap('#sheetBody .plain'); check('taken off', await said(`place demo:${id} false`)); await b.sleep(400); }
  check('an empty list is gone', !(await seen('tabNext')) && (await seen('games')));
  await b.js(`(() => { const q = document.getElementById('query'); q.value = 'hades'; q.dispatchEvent(new Event('input')); })()`);
  await until(() => b.js(`document.querySelector('.game')?.dataset.id === 'demo:0'`));
  await tap('.game');
  await tap('#sheetBody .main'); check('play', await said('play demo:0'));
  show('game');
  check('a running game takes the place of the pad', await until(async () => (await seen('playing')) && !(await seen('pad'))));
  check('with its clock', /1 .*13 /.test(await text('playTime')), await text('playTime'));
  await fits('playing');
  await b.sleep(500); await shot('playing');

  // a page sent from the TV: shown over whatever is there, opened by nobody but the finger
  await tap('#tabGames'); show('link');
  check('a link from the TV shows on the first page', await until(() => seen('link')));
  check('it is a plain link that says where it goes', await b.js(`(() => { const a = document.getElementById('linkOpen'); return a.href === 'https://eldenring.wiki.gg/' && a.rel === 'noopener noreferrer' && a.target === '_blank' && a.textContent.includes('eldenring.wiki.gg'); })()`));
  check('and nothing opened by itself', (await b.js('location.origin')) === origin);
  await fits('link'); await shot('link');
  await tap('#linkClose');
  check('it can be closed', !(await seen('link')));
  show('link');
  check('the next one shows again', await until(() => seen('link')));
  await tap('#linkClose');

  await tap('#powerButton'); await tap('#sheetBody .plain');
  check('sleep asks, and says that a game runs', await until(() => b.js(`document.querySelectorAll('#sheetBody p').length === 1`)));
  await shot('sleep');
  check('nothing yet', !lines.some((l) => l.startsWith('power')));
  await tap('#sheetBody .main'); check('yes', await said('power Sleep true'));
  show('stop');

  // a picture and a clip from the gallery of the PC
  await until(() => seen('pad'));
  show('send');
  check('a sent picture opens by itself', await until(() => b.js(`document.querySelector('#sheetBody img.gift')?.naturalWidth === 1280`)));
  check('and can be saved', await b.js(`document.querySelector('#sheetBody a[download]')?.download === 'Hades II.jpg'`));
  await fits('sent');
  await shot('sent');
  await tap('#sheetBody .plain');
  check('it closes', await until(async () => !(await seen('sheet'))));
  show('clip');
  check('a clip of several pieces arrives', await until(() => b.js(`!!document.querySelector('#sheetBody video.gift') && document.querySelector('#sheetBody a[download]')?.download === 'Hades II.mp4'`)));
  await b.sleep(400); await shot('clip');
  await tap('#sheetBody .plain');
  await until(async () => !(await seen('sheet')));
  // a child's profile is open: its question, and nothing else of Hex
  show('child');
  check('a child\'s question takes the whole page', await until(async () => (await seen('child')) && !(await seen('app')) && (await b.js(`document.querySelectorAll('#childAnswers button').length === 3`))));
  await fits('child'); await shot('child');
  await tap('#childAnswers .main'); check('a quarter of an hour', await said('reply Quarter true'));
  check('and the page says that it is done', await until(() => b.js(`!document.querySelector('#childAnswers button') && !document.getElementById('childWho').textContent`)));
  show('childgame');
  check('a game is asked for by name', await until(async () => /Silksong/.test(await text('childAsks'))));
  await fits('childgame'); await shot('childgame');
  await tap('#childAnswers .plain'); check('not now', await said('reply No true'));
  show('childshut');
  check('a phone that may not answer has no buttons', await until(async () => (await b.js(`!document.querySelector('#childAnswers button')`)) && (await text('childText')).length > 60));
  await shot('childshut');
  show('grown');
  check('the remote is back in a grown-up profile', await until(() => seen('remote')));

  await b.go(origin + '/', 700);
  check('nothing sent comes twice', (await until(() => seen('remote'))) && !(await seen('sheet')));
  check('the next visit needs no code', await until(() => seen('remote')));
  show('kick');
  check('a removed phone is back at the code', await until(() => seen('pair')));
  check('no errors in the console', !b.logs.some((l) => /error|exception/i.test(l)), b.logs.slice(0, 5).join('\n'));
} catch (e) {
  check('the run', false, String(e.stack || e) + '\n' + lines.join('\n'));
} finally {
  pc.stdin.write('end\n'); pc.stdin.end();
  b.close();
  fs.rmSync(tmp, { recursive: true, force: true });
}
console.log(bad ? `${bad} failed` : 'all good');
setTimeout(() => process.exit(bad ? 1 : 0), 1800);
