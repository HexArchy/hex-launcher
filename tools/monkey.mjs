// The endurance of the interface: one headless Edge on the mocks and a player who presses quickly and without sense, a thousand times a minute, with a pad, the
// keyboard and the mouse, while games start and end, downloads run, questions come, the network goes and the library is suddenly empty or huge.
// After every few presses it looks at what must always hold (see `check` and `goHome` below). About a minute.
//   node tools/monkey.mjs                       a new seed, about a minute
//   node tools/monkey.mjs --seed=42 --secs=300  the same player again, longer
//   node tools/monkey.mjs --world='home/0&child' --lang=en
//   node tools/monkey.mjs --world=... --play='pad:A key:Escape wait:200'   one sequence, as a finding prints it
// A finding prints its seed, its world and the shortest sequence that still shows it. Node 22+; the browser profile goes to TEMP.
// Options: --most=8 (findings after which it stops), --shrink=<seconds per finding, 0 = none>, --shots=<folder> (a picture of each finding), --verbose.
import path from 'node:path';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, launch } from './site/cdp.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const arg = (k, d) => { const a = process.argv.find((x) => x === '--' + k || x.startsWith('--' + k + '=')); return a ? a.split('=').slice(1).join('=') || true : d; };
const SEED = +arg('seed', Date.now() % 1e6), SECS = +arg('secs', 60), SHRINK = +arg('shrink', 25), MOST = +arg('most', 8), VERBOSE = !!arg('verbose', false), SHOTS = arg('shots', '');

/** Where a stretch begins. Every one is played for PRESSES presses; the first ones are what most people have. */
const WORLDS = ['home/0', 'home/0&many&dlall&fon', 'home/0&child&kids', 'home/0&few=0', 'home/0&offline&nonet', 'settings', 'home/0&colls&pins&longplay', 'page/1&tmock', 'library/all&huge', 'store/deals', 'friends&fmock&social',
  'home/0&kidparent', 'media&favs', 'downloads&dlall', 'search/an', 'stats', 'whatplay', 'storage', 'home/0&manage', 'settings/profiles&kidparent', 'store/catalog', 'home/0&few=1', 'trophies&tmock', 'page/0&info', 'settings/stores&emus',
  'home/0&fail=get_stats.trophies_.media_.friends_.shop_', 'home/0&playfail', 'home/0&prelaunch', 'home/0&nostart', 'arrange&colls&pins', 'settings/system', 'library/all&colls', 'stats&histp', 'home/0&macos', 'home/0&linux&deck', 'home/0&onegame', 'settings/sync&syncon', 'settings/phone&phon', 'store/wishlist', 'home/0&mods', 'home/0&saves&syncon', 'home/0&gamescreen', 'page/1&help', 'settings/addons', 'home/8&copies'];
const PRESSES = 220;

const PAD = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7, V: 8, S: 9, L3: 10, R3: 11, U: 12, D: 13, L: 14, R: 15 };
/** What the player likes, with weights: enough "yes" to get deep, enough "back" to come out again. */
const PADS = [['D', 9], ['A', 9], ['R', 7], ['U', 4], ['L', 4], ['B', 3], ['X', 3], ['S', 1], ['Y', 1], ['V', 2], ['LB', 1], ['RB', 2], ['LT', .5], ['RT', .7], ['L3', .7], ['R3', .8]];
const KEYS = [['ArrowDown', 9], ['Enter', 9], ['ArrowRight', 7], ['ArrowUp', 4], ['ArrowLeft', 4], ['Escape', 3], ['ContextMenu', 3], ['Tab', 2], ['Shift+Tab', 1], [' ', 1], ['F2', 1.5], ['F10', .7], ['Home', .5], ['End', 1], ['PageDown', .7], ['PageUp', .5], ['Ctrl+k', .6], ['Ctrl+,', .6], ['Ctrl+z', .6], ['Ctrl+ArrowRight', 1], ['Ctrl+ArrowLeft', .5], ['Ctrl+a', .3], ['Backspace', .5], ['h', .5], ['1', .6], ['2', .3]];
const EVENTS = ['net-off', 'net-on', 'note', 'prompt', 'prompt-end', 'game-on', 'game-off', 'lib-empty', 'lib-huge', 'lib-back', 'download', 'download-done', 'update', 'agent', 'night', 'night-off', 'join', 'trophy', 'account', 'blur', 'child', 'grown'];
/** Errors that the worlds ask for: a game that has just gone from the library, a call that was on its way when the lock screen came. */
const EXPECTED = /mock: failed|mock failure|no answer in time|network error|launcher (is )?not installed|Clipboard|requestFullscreen|Fullscreen request|unknown game|game is not installed|family:locked/;

function rng(seed) { let a = seed >>> 0; return () => { a = (a + 0x6D2B79F5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }

// ---- runs in the page
/* eslint-disable no-undef -- browser globals */
function inPage() {
  let a = 7; Math.random = () => { a = (a * 1664525 + 1013904223) >>> 0; return a / 4294967296; };   // the same page for the same sequence
  const bs = Array.from({ length: 17 }, () => ({ pressed: false, value: 0 })), axes = [0, 0, 0, 0];
  const pad = { id: 'monkey (STANDARD GAMEPAD)', index: 0, connected: true, mapping: 'standard', axes, buttons: bs, timestamp: 0 };
  let reads = [];
  navigator.getGamepads = () => { const r = reads; reads = []; if (r.length) queueMicrotask(() => r.forEach((f) => f())); return [pad]; };
  /** Until the launcher has read the pad once more; at most `ms` (while a game is in front it does not read it at all). */
  const read = (ms = 90) => new Promise((ok) => { const t = setTimeout(ok, ms); reads.push(() => { clearTimeout(t); ok(); }); });
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const seen = (e) => e.isConnected && !e.closest('[inert],[hidden]') && e.getClientRects().length > 0 && e.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  const words = (e) => (e.getAttribute('aria-label') || e.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 50);
  const name = (e) => e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).filter((c) => !/^(focus|is-focus|on|shown)$/.test(c)).slice(0, 2).join('.') : '');
  let m = null;
  if (!location.protocol.startsWith('http')) return;
  addEventListener('DOMContentLoaded', async () => {
    const [st, menu, ask, sheet, osk, a11y, hints, glyphs, mock, couch] = await Promise.all(['js/state.js', 'js/parts/menu.js', 'js/parts/ask.js', 'js/parts/filtersheet.js', 'js/parts/osk.js', 'js/parts/a11y.js', 'js/parts/hints.js', 'js/parts/glyphs.js', 'mock.js', 'js/parts/couch.js'].map((f) => import('/' + f)));
    m = { ...st, ...menu, ...ask, ...sheet, ...osk, ...a11y, ...hints, ...glyphs, ...couch, mock };
  });
  const HOLES = /\bundefined\b|\bNaN\b|\[object |\bnull\b|\{[a-z]{1,6}\}|Invalid Date/;
  const KEY = /^[a-z]{1,8}(\.[a-zA-Z0-9]+){1,3}$/, FILES = /\.(io|gg|ru|exe|net|com|json|md|js|txt|dll|shortcuts)$/;
  let had = null;
  const changes = { n: 0 };
  let hinting = false;
  document.addEventListener('DOMContentLoaded', () => new MutationObserver((l) => { if (hinting) for (const r of l) { const e = r.target.nodeType === 1 ? r.target : r.target.parentElement; if (e && !e.closest('#hints, .clock, time') && r.attributeName !== 'aria-hidden') changes.n++; } }).observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true }));
  addEventListener('scroll', () => { if (hinting) changes.n++; }, true);
  /** What the player sees: the layer with the keys, the ring, the place. */
  function look() {
    const s = m.state, root = document.documentElement, layer = m.top();
    const where = [s.screen, s.overlay, s.overlay && document.querySelector(`#${s.overlay} .st-title`)?.textContent, layer && layer.id !== s.screen && layer.id !== s.overlay ? layer.id || layer.className : null].filter(Boolean).join('>');
    const home = s.screen === 'home' && !s.overlay && !s.homeRows && !s.homeMove && layer?.id === 'home' && !root.classList.contains('osk-open') && !s.opening;
    return { where, home, input: s.input, layer };
  }
  const MARKED = ':is(.is-focus, .focus, .on):not(.sw, i, svg *)';
  const typing = (layer) => m.oskHasKeys(layer);
  function rings() {
    const { layer } = look(), ae = document.activeElement;
    const zone = document.documentElement.classList.contains('in-zone');
    if (typing(layer)) return [...document.querySelectorAll('.osk .on, .osk .focus')].filter(seen);
    if (zone && layer.matches('.screen')) return ae && seen(ae) ? [ae] : [];
    const head = layer.querySelector(':is(.st-back, .st-tab).is-focus');   // the arrow has the ring; the row it was reached from keeps a grey mark (js/backarrow.js)
    if (head && seen(head)) return [head];
    let all = [...layer.querySelectorAll(MARKED)].filter((e) => e instanceof HTMLElement && seen(e) && !e.closest('.no-games .row'));
    if (!all.length && ae && layer.contains(ae) && ae !== layer && seen(ae)) all = [ae];
    return all.filter((e) => !all.some((x) => x !== e && x.contains(e)));   // a tile and its button are one
  }
  function check() {
    const bad = [], s = m.state, { layer, home, where } = look(), root = document.documentElement;
    if (!document.getElementById('fatal').hidden) bad.push('the error page is shown');
    const stage = root.classList.contains('staging') || s.stage;
    if (!layer) bad.push('no layer has the keys');
    if (layer && !seen(layer) && !stage) bad.push('the layer with the keys cannot be seen: ' + name(layer));
    const keys = s.input !== 'mouse' && root.classList.contains('kbd') && !root.classList.contains('quiet');
    if (layer && keys && !stage) {
      const r = rings(), can = [...(typing(layer) ? document.querySelectorAll('.osk button') : layer.querySelectorAll('button:not(:disabled), input, textarea'))].filter((e) => seen(e) && !e.closest('.winctl') && !e.matches('.st-back'));
      if (!r.length && can.length && !layer.matches('.mv, .pview')) bad.push(`nothing has the focus in ${where}, but there is ${name(can[0])}`);
      if (r.length > 1) bad.push(`${r.length} things have the focus in ${where}: ${r.slice(0, 3).map((e) => name(e) + ' "' + words(e).slice(0, 20) + '"').join(', ')}`);
      if (r.length === 1) {
        const b = r[0].getBoundingClientRect(), pts = [];
        for (const x of [.5, .1, .9]) for (const y of [.5, .1, .9]) pts.push([b.left + b.width * x, b.top + b.height * y]);
        const hit = pts.some(([x, y]) => { if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return false; const e = document.elementsFromPoint(x, y).find((q) => getComputedStyle(q).pointerEvents !== 'none' && !q.closest('#toast, #hints')); return e && (r[0].contains(e) || e.contains(r[0]) || getComputedStyle(r[0]).pointerEvents === 'none'); });
        if (!hit) bad.push(`the focus is not on the screen in ${where}: ${name(r[0])} "${words(r[0])}" at ${[b.left, b.top, b.width, b.height].map(Math.round)}`);
      }
    }
    if (keys) {
      const list = m.currentHints(), bar = document.getElementById('hints'), text = (n) => n.map((e) => e.textContent).join('|');
      if (!stage && text([...bar.children]) !== text([].concat(...m.hintNodes(list, s.input === 'pad' ? 'pad' : 'kbd', s.padKind)))) bad.push(`the hint bar is old in ${where}: "${bar.innerText.replace(/\s+/g, ' ')}"`);
      if (!stage && !home && layer.id !== 'home' && !typing(layer) && !layer.matches('.upd-full.last, #arrange.moving, #goodnight') && !list.some(([b]) => b === 'back') && !/^(wizard|edges)$/.test(s.overlay) ) bad.push(`the hint bar does not say "back" in ${where}`);
    }
    const it = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = it.nextNode(); n; n = it.nextNode()) {
      const x = n.data; if (x.length < 3 || x.length > 400) continue;
      const v = x.trim();
      if ((HOLES.test(v) || KEY.test(v) && !FILES.test(v)) && !n.parentElement.closest('script, style, pre, input') && seen(n.parentElement)) bad.push(`a hole in a text in ${where}: "${v.slice(0, 60)}" in ${name(n.parentElement)}`);
    }
    for (const e of document.querySelectorAll('[aria-label], [title], [placeholder]')) for (const k of ['aria-label', 'title', 'placeholder']) { const v = e.getAttribute(k); if (v && (HOLES.test(v) || KEY.test(v) && !FILES.test(v))) bad.push(`a hole in ${k} in ${where}: "${v.slice(0, 60)}" of ${name(e)}`); }
    if (document.documentElement.scrollLeft || document.documentElement.scrollTop || document.body.scrollLeft || document.body.scrollTop) bad.push(`the page itself is scrolled in ${where}`);
    return bad;
  }
  /** A fingerprint of what stands there, to see whether Back did something. */
  const print = () => { const { where, layer } = look(); return where + '|' + rings().map((e) => words(e)).join() + '|' + (layer ? layer.innerText.length + ':' + layer.querySelectorAll('*').length + ':' + layer.querySelectorAll('.pin-dots .on').length : ''); };
  const game = () => m.state.games.find((g) => g.installed) || null;
  let up = -1, all = null;
  const library = async (e, list) => { all ||= [...m.mock.games]; m.mock.games.splice(0, Infinity, ...list(all)); e('library-changed', await m.mock.mockInvoke('get_library')); };
  const say = {
    'net-off': (e) => e('network-gone', true), 'net-on': (e) => e('network-gone', false),
    note: (e) => { e('notes-changed', 3); e('phone-note', game()?.id); },
    prompt: (e) => e('prompts-changed', { items: [{ source: 'steam', id: game()?.id || null, title: game()?.title || null, kind: 'agreement', canShow: true }], died: null }),
    'prompt-end': (e) => e('prompts-changed', { items: [], died: 'steam' }),
    'game-on': (e) => { const g = game(); if (g) { window.__ran = g.id; e('game-state', { id: g.id, state: 'running' }); } },
    'game-off': (e) => { if (window.__ran) e('game-state', { id: window.__ran, state: 'stopped' }); },
    quit: async () => { for (const id of Object.keys(m.state.running)) await m.mock.mockInvoke('quit_game', { id, force: true }).catch(() => {}); },
    // the library itself changes, so that everything asks for the same games
    'lib-empty': (e) => library(e, () => []),
    'lib-huge': (e) => library(e, (all) => Array.from({ length: all.length ? 3000 : 0 }, (_, i) => { const g = all[i % all.length]; return i < all.length ? g : { ...g, id: g.id + '-h' + i, title: g.title + ' ' + i }; })),
    'lib-back': (e) => library(e, (all) => all),
    'update-end': (e) => e('update-changed', null),
    download: async () => { const g = m.state.games.find((x) => !x.installed && x.source === 'steam'); if (g) await m.mock.mockInvoke('downloads_request', { id: g.id, action: 'install', target: 'E:\\SteamLibrary' }).catch(() => {}); },
    'download-done': (e) => { const g = game(); if (g) e('download-done', { id: g.id, title: g.title, kind: 'install', more: 0 }); },
    update: (e) => e('update-changed', { version: '0.5.0', current: '0.4.9', notes: '### In short\n- One\n\n### Коротко\n- Раз\n', progress: null, error: null, phase: 'ask' }),
    agent: (e) => { const g = game(); if (g) e('mcp-confirm', { id: 1, client: 'Claude Desktop', gameId: g.id, title: g.title }); },
    night: (e) => e('couch-later', { action: 'sleep', left: 60, timer: true }), 'night-off': (e) => e('couch-later', null),
    join: (e) => e('social-joinable', { key: 'steam:1', name: 'neon_fox', title: "Baldur's Gate 3", platform: 'steam', gameId: 'steam:1086940' }),
    trophy: (e) => { const g = game(); if (g) e('trophies-changed', { gameId: g.id, title: g.title, gained: ['Неудержимый'], count: 1 }); },
    account: async (e) => { const l = await m.mock.mockInvoke('get_accounts').catch(() => []); if (l[0]) e('account-changed', { ...l[0], state: 'expired' }); },
    blur: () => { dispatchEvent(new Event('blur')); dispatchEvent(new Event('focus')); },
    child: () => { if (!/&child/.test(location.hash)) { history.replaceState(null, '', '#home/0&child&static' + (/&lang=\w+/.exec(location.hash) || [''])[0]); location.reload(); } },
    grown: () => { if (/&child/.test(location.hash)) { history.replaceState(null, '', location.hash.replace(/&child/, '')); location.reload(); } },
  };
  window.__mk = {
    ready: () => !!m && window.__hexIsReady === true,
    async pad(i, hold = 0) {   // quick hands: the next button goes down when the last one comes up; only the same one again needs a moment in between
      if (up === i) await read();
      bs[i].pressed = true; bs[i].value = 1; await read(); if (hold) await wait(hold); bs[i].pressed = false; bs[i].value = 0; up = i;
    },
    async stick(v, ms) { axes[3] = v; await wait(ms); axes[3] = 0; await read(); },
    say: (k) => (m.state.family?.child && /^(agent|join|account|download|download-done|update|note)$/.test(k) ? 0 : say[k](m.mock.emit)),   // what the backend keeps from a child
    /** Something to click: a thing that can be seen, of the layer in front. `r` chooses. */
    target(r) {
      const { layer } = look(); if (!layer) return null;
      const all = [...layer.querySelectorAll('button:not(:disabled), input, a[href]'), ...(layer.matches('.screen') ? document.querySelectorAll('#topbar button') : [])].filter(seen).map((e) => e.getBoundingClientRect()).filter((b) => b.left + b.width / 2 > 0 && b.top + b.height / 2 > 0 && b.left + b.width / 2 < innerWidth && b.top + b.height / 2 < innerHeight);
      const b = all[Math.floor(r * all.length)]; return b ? [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)] : null;
    },
    check,
    look: () => { const { where, home, input } = look(); return { where, home, input, stage: m.state.stage, locked: m.state.family?.mode === 'locked', swap: m.state.padSwap, print: print() }; },
    /** The buttons the hint bar promises now. */
    hints: () => (m.state.input === 'mouse' ? [] : m.currentHints().map(([b]) => b)),
    began() { hinting = true; changes.n = 0; had = print(); },
    did() { return changes.n > 0 || print() !== had; },
    ended() { hinting = false; },
    /** How many children each lasting container has. */
    sizes() { const o = { '(all)': document.querySelectorAll('*').length }; for (const e of [document.body, document.head, ...document.querySelectorAll('[id]')]) o[e === document.body ? 'body' : e === document.head ? 'head' : '#' + e.id] = e.childElementCount; return o; },
  };
}
/* eslint-enable no-undef */

// ---- the hands

/** One step of a sequence: `pad:A`, `pad:D*600` (held), `stick:0.9*300`, `key:Escape`, `key:Ctrl+k`, `type:ab`, `click:10,20`, `right:10,20`, `move:10,20`, `wheel:10,20,120`, `say:net-off`, `wait:300`, and the looks `check`, `home`, `hint:accept`. */
function hands(b) {
  const VK = { ArrowRight: 39, ArrowLeft: 37, ArrowUp: 38, ArrowDown: 40, Enter: 13, Escape: 27, Tab: 9, ' ': 32, Backspace: 8, Home: 36, End: 35, PageUp: 33, PageDown: 34, ContextMenu: 93, F2: 113, F10: 121, ',': 188 };
  const mouse = (type, x, y, more = {}) => b.send('Input.dispatchMouseEvent', { type, x, y, ...more });
  const ready = async (ms = 12000) => { for (const end = Date.now() + ms; Date.now() < end;) { if (await b.js('!!window.__mk && __mk.ready()').catch(() => false)) return true; await b.sleep(40); } return false; };
  const call = async (expr) => { const v = await b.js(expr).catch(() => undefined); if (v === undefined && !await ready()) throw new Error('the page does not come back'); return v; };
  async function key(spec) {
    const p = spec.split('+'), k = p.pop() || '+', mods = (p.includes('Alt') ? 1 : 0) + (p.includes('Ctrl') ? 2 : 0) + (p.includes('Shift') ? 8 : 0);
    const text = mods & 3 ? undefined : k === 'Enter' ? '\r' : k.length === 1 ? k : undefined, vk = VK[k] || k.toUpperCase().charCodeAt(0);
    const e = { key: k, code: k === ' ' ? 'Space' : k === ',' ? 'Comma' : /^[a-z]$/.test(k) ? 'Key' + k.toUpperCase() : /^\d$/.test(k) ? 'Digit' + k : k, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods };
    await b.send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', text, ...e });
    await b.send('Input.dispatchKeyEvent', { type: 'keyUp', ...e });
  }
  async function act(step) {
    const [, kind, rest] = /^(\w+):?([^]*)$/.exec(step), n = rest.split(',').map(Number);
    if (kind === 'pad') { const [k, hold] = rest.split('*'); return call(`__mk.pad(${PAD[k]}, ${+hold || 0}).then(() => 1)`); }
    if (kind === 'stick') { const [v, ms] = rest.split('*'); return call(`__mk.stick(${+v}, ${+ms}).then(() => 1)`); }
    if (kind === 'key') return key(rest === 'Space' ? ' ' : rest.replace('Space', ' '));
    if (kind === 'type') { for (const c of rest) await key(c); return null; }
    if (kind === 'click' || kind === 'right') { const button = kind === 'click' ? 'left' : 'right'; await mouse('mouseMoved', n[0], n[1]); await mouse('mousePressed', n[0], n[1], { button, clickCount: 1 }); return mouse('mouseReleased', n[0], n[1], { button, clickCount: 1 }); }
    if (kind === 'move') { await mouse('mouseMoved', n[0] - 30, n[1] - 20); return mouse('mouseMoved', n[0], n[1]); }
    if (kind === 'wheel') return mouse('mouseWheel', n[0], n[1], { deltaX: 0, deltaY: n[2] });
    if (kind === 'say') { await call(`Promise.resolve(__mk.say(${JSON.stringify(rest)})).then(() => 1)`); if (/^(child|grown)$/.test(rest)) { await b.sleep(60); await ready(); } return null; }
    if (kind === 'wait') return b.sleep(+rest);
    throw new Error('unknown step: ' + step);
  }
  return { act, ready, call };
}

// ---- what must hold

/** The same fault says the same thing: numbers, names of games and places in the list do not count. */
const kindOf = (t) => t.replace(/"[^"]*"/g, '""').replace(/ at [-\d,]+$/, '').replace(/\d+/g, '#').replace(/:#:#/g, '').slice(0, 170);

class Player {
  constructor(b, base) { this.b = b; this.base = base; this.h = hands(b); this.n = 0; this.sizes = []; }

  /** `&live`: with its animations, and with downloads that go on; without it everything stands still where it can. */
  async open(world, lang) {
    this.sizes = [];
    await this.b.send('Page.navigate', { url: 'about:blank' });
    this.b.logs.length = 0;
    await this.b.send('Page.navigate', { url: `${this.base}?n=${++this.n}#${world}${/static|live/.test(world) ? '' : '&static'}&lang=${lang}` });
    if (!await this.h.ready()) return ['the interface does not start'];
    await this.b.sleep(/manage|saves|mods|gamescreen|help|copies/.test(world) ? 1500 : 450);
    return [];
  }

  logs() {
    const l = this.b.logs.splice(0).filter((x) => /^\[(exception|error)\]/.test(x) && !EXPECTED.test(x));
    return l.map((x) => x.replace(/http:\/\/127\.0\.0\.1:\d+\//g, '').split('\n').slice(0, 3).join(' ').slice(0, 260));
  }

  /** A fault counts when it is still there after a while: a page that is loading has no focus yet. */
  async check() {
    const { b, h } = this;
    let bad = await h.call('__mk.check()') || [];
    for (const ms of [120, 300, 700, 1200, 2500]) { if (!bad.length) break; await b.sleep(ms); bad = await h.call('__mk.check()') || []; }
    return [...this.logs(), ...bad];
  }

  /** From anywhere Back leads to Home, in a bounded number of steps, and each of them does something. */
  async goHome() {
    const { b, h } = this, path = [];
    let s = await h.call('__mk.look()'), idle = 0;
    for (let i = 0; i < 24 && s && !s.home; i++) {
      if (s.locked) return [];
      if (/upd-full.*last/.test(s.where)) { await h.act('say:update-end'); await b.sleep(300); s = await h.call('__mk.look()'); continue; }
      if (s.stage === 'play') await h.act('say:quit');   // the game is in front and has the pad
      for (let w = 0; w < 60 && s && /play|return/.test(s.stage); w++) { await b.sleep(100); s = await h.call('__mk.look()'); }
      if (!s || s.home) break;
      path.push(s.where);
      const was = s.print;
      await h.act(i % 2 ? 'key:Escape' : s.swap ? 'pad:A' : 'pad:B');
      for (const ms of [30, 60, 120, 250, 500]) { await b.sleep(ms); s = await h.call('__mk.look()'); if (!s || s.print !== was) break; }
      if (s && s.print === was) { if (++idle === 3) return [...this.logs(), `Back does nothing in ${s.where}`]; } else idle = 0;
    }
    if (s && !s.home) return [...this.logs(), `Back does not reach Home from ${path[0]}: ${path.slice(-4).join(' <- ')}`];
    return [...this.logs(), ...await this.grown()];
  }

  /** At Home again: does something get longer every time? */
  async grown() {
    this.sizes.push(await this.h.call('__mk.sizes()') || {});
    const l = this.sizes.slice(-5), bad = [];
    if (l.length === 5) for (const k of Object.keys(l[4])) if (l.every((x, i) => x[k] != null && (!i || x[k] > l[i - 1][k])) && l[4][k] > l[0][k] + 8 && k !== '(all)') bad.push(`${k} gets longer with every way back to Home: ${l.map((x) => x[k]).join(', ')}`);
    return bad;
  }

  /** What the hint bar promises happens: the button changes something on the screen. */
  async hint(k) {
    const { b, h } = this, BUTTONS = { accept: ['A'], back: ['B'], menu: ['X'], filters: ['V'], search: ['Y'], settings: ['S'], undo: ['L3'], system: ['R3'], tabs: ['RB', 'LB'], page: ['RT', 'LT'], move: ['R', 'D', 'L', 'U'], sides: ['R', 'L'] };
    const all = await h.call('__mk.hints()') || [];
    if (!all.includes(k) || !BUTTONS[k]) return [];
    const { where, swap } = await h.call('__mk.look()') || {};
    if (swap) [BUTTONS.accept, BUTTONS.back] = [BUTTONS.back, BUTTONS.accept];   // "yes" is the right button, as the player chose in the settings
    await h.call('__mk.began(), 1');
    let did = false;
    for (const p of BUTTONS[k]) {
      await h.act('pad:' + p);
      for (const ms of [30, 100, 250, 600, 1200]) { did = await h.call('__mk.did()') ?? true; if (did) break; await b.sleep(ms); }
      if (did) break;
    }
    await h.call('__mk.ended?.(), 1');
    return [...this.logs(), ...(did ? [] : [`the hint bar promises "${k}" in ${where}, and nothing happens`])];
  }

  async step(s) {
    const t = performance.now(), k = s.split(/[:*]/)[0]; try { return await this.step0(s); } finally { const q = (this.took ||= {})[k] ||= [0, 0]; q[0]++; q[1] += performance.now() - t; }
  }
  async step0(s) {
    if (s === 'check') return this.check();
    if (s === 'home') return this.goHome();
    if (s.startsWith('hint:')) return this.hint(s.slice(5));
    await this.h.act(s);
    return [];
  }

  /** Plays a sequence from the start; the findings of `kind` (or all), and at which step. */
  async play(world, lang, steps, kind = null, until = Infinity) {
    const first = await this.open(world, lang);
    if (first.length) return { bad: first, at: 0 };
    for (let i = 0; i < steps.length; i++) {
      if (Date.now() > until) return { bad: [], at: i, late: true };
      const bad = (await this.step(steps[i])).filter((x) => !kind || kindOf(x) === kind);
      if (bad.length) return { bad, at: i };
    }
    return { bad: [], at: steps.length };
  }

  /** The shortest sequence that still shows the fault: first only its end, then without each piece in turn. */
  async shrink(world, lang, steps, kind) {
    const until = Date.now() + SHRINK * 1000, last = steps[steps.length - 1];
    const looks = /^(check|home|hint)/;
    const shows = async (list) => { const r = await this.play(world, lang, list, kind, until); return r.bad.length ? list.slice(0, r.at + 1) : null; };
    let best = steps, sure = false;
    const clean = (l) => [...l.filter((x) => !looks.test(x)), last];   // the looks in between cost time and rarely matter
    for (const n of [4, 10, 25, 60, 1e9]) { const got = Date.now() < until && await shows(clean(steps.slice(-n - 1, -1))); if (got) { best = got; sure = true; break; } if (n > steps.length) break; }
    if (!sure) { const got = await shows(steps); if (!got) return { steps, sure: false }; best = got; }
    for (let size = Math.ceil((best.length - 1) / 2); size >= 1 && Date.now() < until; size = size === 1 ? 0 : Math.ceil(size / 2)) {
      for (let i = 0; i < best.length - 1 && Date.now() < until;) {
        const got = await shows([...best.slice(0, i), ...best.slice(Math.min(i + size, best.length - 1))]);
        if (got) best = got; else i += size;
      }
    }
    return { steps: best, sure: true };
  }
}

/** The next few steps of the player, and a look at the end of them. */
async function next(rnd, p, stretch) {
  const s = await p.h.call('__mk.look()');
  if (s?.stage === 'play' && rnd() < .5) return ['say:quit', 'wait:900', 'check'];   // the game is in front: nothing of Hex can be seen
  if (/upd-full.*last/.test(s?.where)) return ['say:update-end', 'check'];   // here Hex would close for its installer
  const pick = (list) => { let r = rnd() * list.reduce((n, [, w]) => n + w, 0); for (const [k, w] of list) if ((r -= w) < 0) return k; return list[0][0]; };
  const out = [], r = rnd();
  const device = r < .36 ? 'pad' : r < .88 ? 'key' : 'mouse';
  for (let i = 4 + Math.floor(rnd() * 12); i > 0; i--) {
    if (device === 'pad') { const q = rnd(); out.push(q < .04 ? `stick:${rnd() < .5 ? -1 : 1}*${80 + Math.floor(rnd() * 160)}` : q < .08 ? `pad:${pick([['D', 3], ['R', 2], ['U', 1], ['L', 1]])}*${350 + Math.floor(rnd() * 250)}` : 'pad:' + pick(PADS)); } else if (device === 'key') { const k = pick(KEYS); out.push('key:' + (k === ' ' ? 'Space' : k)); } else {
      const q = rnd(), at = rnd() < .85 && !out.length ? await p.h.call(`__mk.target(${rnd()}) || 0`) : null, [x, y] = at || [Math.floor(rnd() * 1920), Math.floor(rnd() * 1080)];
      out.push(q < .55 ? `click:${x},${y}` : q < .7 ? `right:${x},${y}` : q < .85 ? `move:${x},${y}` : `wheel:${x},${y},${rnd() < .6 ? 300 : -300}`);
      if (out.length > 1 && q < .7) out[out.length - 1] = `move:${x},${y}`;   // where the next click goes is only known when the last one is done
      if (i > 2) i = 2;
    }
    if (rnd() < .05) out.push('wait:' + Math.floor(rnd() * 200));
  }
  if (rnd() < .16) out.push('say:' + EVENTS[Math.floor(rnd() * EVENTS.length)]);
  out.push('check');
  if (rnd() < .3) { const hs = await p.h.call('__mk.hints()') || []; if (hs.length) out.push('hint:' + hs[Math.floor(rnd() * hs.length)], 'check'); }
  if (stretch > 0 && stretch % 7 === 0) out.push('home');
  return out;
}

async function main() {
  const t0 = Date.now(), srv = await serve(arg('ui', path.join(ROOT, 'crates/hex-app/ui')), { base: '/' });
  const b = await launch({ browser: 'edge', width: 1920, height: 1080 });
  const found = new Map();
  let presses = 0, looks = 0, stretches = 0, broken = null;
  try {
    await b.send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await b.send('Page.setInterceptFileChooserDialog', { enabled: true });
    b.on('Page.javascriptDialogOpening', () => b.send('Page.handleJavaScriptDialog', { accept: true }));
    b.on('Runtime.consoleAPICalled', (e) => { if (e.type === 'error' && b.logs.length) b.logs[b.logs.length - 1] += (e.stackTrace?.callFrames || []).slice(0, 4).map((f) => ` < ${f.functionName || '?'} ${f.url.split('/').pop()}:${f.lineNumber + 1}`).join(''); });
    await b.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${inPage})()` });
    const p = global.p = new Player(b, `http://127.0.0.1:${srv.address().port}/`);
    const one = arg('world', ''), play = arg('play', '');
    if (play) {
      const r = await p.play(one || 'home/0', arg('lang', 'ru'), play.split(' ').filter(Boolean).concat(/(check|home|hint:\w+)$/.test(play) ? [] : ['check']));
      console.log(r.bad.length ? r.bad.join('\n') : 'nothing found', '\nnow in', (await b.js('__mk.look()'))?.where);
      if (SHOTS) { fs.mkdirSync(SHOTS, { recursive: true }); await b.shot(path.join(SHOTS, 'play.png')); }
      if (r.bad.length) found.set('play', 1);
      return;
    }
    const rnd = rng(SEED), order = one ? [one] : [WORLDS[0], ...WORLDS.slice(1).map((w) => [rnd(), w]).sort((x, y) => x[0] - y[0]).map((x) => x[1])];
    let spent = 0;   // finding the shortest sequence does not cost playing time
    const left = () => SECS * 1000 - (Date.now() - t0 - spent);
    for (let w = 0; left() > 0 && found.size < MOST; w++) {
      const world = order[w % order.length] + (!one && rnd() < .3 ? '&live' : ''), lang = arg('lang', rnd() < .5 ? 'ru' : 'en'), steps = [];
      stretches++;
      let bad = await p.open(world, lang), did = 0, known = false;
      if (VERBOSE) console.log(`-- ${world} [${lang}] ${Math.round(left() / 1000)} s left`);
      for (let k = 1; did < PRESSES && left() > 0 && !bad.length && !known; k++) {
        for (const s of await next(rnd, p, k)) {
          steps.push(s);
          if (/^(check|home|hint)/.test(s)) looks++; else if (!/^(wait|say)/.test(s)) { did++; presses++; }
          bad = await p.step(s);
          known = bad.length > 0 && bad.every((x) => found.has(kindOf(x)));
          if (bad.length) break;
        }
      }
      const fresh = bad.filter((x) => !found.has(kindOf(x)));
      if (!fresh.length) continue;
      const at = Date.now();
      for (const x of fresh) found.set(kindOf(x), 1);
      if (SHOTS) { fs.mkdirSync(SHOTS, { recursive: true }); await b.shot(path.join(SHOTS, found.size + '.png')); }
      const short = SHRINK && steps.length ? await p.shrink(world, lang, steps, kindOf(fresh[0])) : { steps, sure: false };
      console.log(`\n${found.size}. ${fresh.join('\n   ')}\n   seed ${SEED}, ${short.sure ? short.steps.length + ' steps:' : 'not seen again when repeated, the last steps:'}\n   node tools/monkey.mjs --lang=${lang} --world='${world}' --play='${(short.sure ? short.steps : steps.slice(-40)).join(' ')}'`);
      spent += Date.now() - at;
    }
  } catch (e) { broken = e; } finally { b.close(); srv.close(); }
  if (VERBOSE) for (const [k, [n, ms]] of Object.entries(global.p.took)) console.log(k, n, Math.round(ms / n));
  if (broken) console.log('the monkey stopped: ' + (broken.stack || broken));
  if (!arg('play', '')) console.log(`\nseed ${SEED}: ${presses} presses, ${looks} looks in ${stretches} worlds, ${Math.round((Date.now() - t0) / 1000)} s, ${found.size} findings`);
  setTimeout(() => process.exit(found.size || broken ? 1 : 0), 1700);   // the profile is removed after the browser is gone
}
main();
