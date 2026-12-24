// "Try the controller" (Settings > Controller): a drawing that lights what is pressed, both sticks with their dead zone, the vibration and
// the charge. "Yes" plays the vibration, "back" leaves; every other button only lights.
import { h, ico } from '../dom.js';
import { patchSettings } from '../actions.js';
import { openMenu } from '../parts/menu.js';
import { state, set, subscribe } from '../state.js';
import { buzz } from '../haptics.js';
import { t } from '../i18n.js';
import { faceSign } from '../parts/glyphs.js';
import { padKindOf, padName, readPad, past } from '../padlogic.js';
import { connected, entryOf, readPads } from '../pads.js';

const NS = 'http://www.w3.org/2000/svg';
const el = (tag, attrs, ...kids) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); e.append(...kids); return e; };

const BODY = 'M300 128C375 112 625 112 700 128C790 138 850 200 885 312C925 432 952 540 916 588C880 628 822 604 780 534C750 478 720 456 670 456L330 456C280 456 250 478 220 534C178 604 120 628 84 588C48 540 75 432 115 312C150 200 210 138 300 128Z';
const WAY = 54;                 // how far the dot goes from the middle of a stick
const HIGH = [265, 262], LOW = [385, 370], RIGHT = [615, 370], FACE = [735, 262];
const ZONES = { small: 8, standard: 15, large: 25 };
const CHARGE_EVERY = 15000, DRIFT_AFTER = 2500, LEAVE_AFTER = 120;

let from = null;
export const openPadTest = (origin = null) => { from = origin; set({ overlay: 'padtest' }); };

export function mountPadTest(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const name = h('span'), note = h('div', { class: 'pt-note' });
  const say = h('div', { class: 'pt-say', role: 'status' }, name, note);
  const go = h('button', { class: 'cbtn', type: 'button', tabindex: '-1', onclick: () => buzz('preview', true) }, t('ctl.buzz'));
  const zone = h('button', { class: 'cbtn', type: 'button', tabindex: '-1', onclick: () => pickZone() });
  const acts = h('div', { class: 'pt-acts' }, go, zone);
  const svg = el('svg', { viewBox: '0 0 1000 650', class: 'pt-pad', 'aria-hidden': 'true' });
  root.append(back, h('h1', { class: 'st-title' }, t('ctl.title')), svg, say, acts);

  let kind = null, dead = 0, raf = 0, timer = 0, leaving = 0, list = [], shown = null, saidAt = null;
  let parts = {};
  const raw = { mask: 0, lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0 };
  const drift = { L: { x: 0, y: 0, since: 0 }, R: { x: 0, y: 0, since: 0 } };

  /** How far a stick moves before it counts: chosen here, where its ring shows it. */
  const zoneNow = () => Object.keys(ZONES).find((k) => (state.settings.padDeadZone || 15) <= ZONES[k]) || 'large';
  function pickZone() {
    openMenu(zone, Object.keys(ZONES).map((k) => ({ check: zoneNow() === k, label: t('ctl.d.' + k), run: () => patchSettings({ padDeadZone: ZONES[k] }) })), { title: t('ctl.dead') });
  }

  function draw() {
    parts = { keys: [], L: null, R: null, lt: null, rt: null };
    const key = (bit, node, ...on) => { node.classList.add('k'); parts.keys.push([bit, node]); return [node, ...on]; };
    const ps = kind === 'ps' || kind === 'generic';
    const stick = (side, bit, [x, y]) => {
      const ring = el('circle', { cx: x, cy: y, r: WAY + 14 }), dot = el('circle', { cx: x, cy: y, r: 7, class: 'dot' });
      parts[side] = dot;
      return [el('g', {}, ...key(bit, ring, el('circle', { cx: x, cy: y, r: WAY * dead, class: 'dead' }), dot))];
    };
    const [px, py] = ps ? HIGH : LOW;
    const arm = (bit, dx, dy) => key(bit, el('rect', { x: px + dx * 44 - 22, y: py + dy * 44 - 22, width: 44, height: 44, rx: 10 }));
    const face = (bit, id, dx, dy) => {
      const x = FACE[0] + dx * 62, y = FACE[1] + dy * 62;
      return [el('g', {}, ...key(bit, el('circle', { cx: x, cy: y, r: 34 }), faceSign(kind, id, x, y)))];
    };
    const trigger = (side, x) => {
      const id = 'pt-' + side, fill = el('rect', { x, y: 2, width: 150, height: 62, class: 'fill' });
      parts[side] = fill;
      return [el('clipPath', { id }, el('rect', { x, y: 2, width: 150, height: 62, rx: 24 })), el('rect', { x, y: 2, width: 150, height: 62, rx: 24, class: 'k' }), el('g', { 'clip-path': `url(#${id})` }, fill)];
    };
    svg.replaceChildren(
      ...trigger('lt', 190), ...trigger('rt', 660),
      ...key(4, el('rect', { x: 190, y: 76, width: 150, height: 32, rx: 16 })), ...key(5, el('rect', { x: 660, y: 76, width: 150, height: 32, rx: 16 })),
      el('path', { d: BODY, class: 'body' }),
      ...key(8, el('rect', { x: 408, y: 196, width: 52, height: 24, rx: 12 })), ...key(9, el('rect', { x: 540, y: 196, width: 52, height: 24, rx: 12 })),
      ...arm(12, 0, -1), ...arm(13, 0, 1), ...arm(14, -1, 0), ...arm(15, 1, 0),
      ...stick('L', 10, ps ? LOW : HIGH), ...stick('R', 11, RIGHT),
      ...face(3, 'search', 0, -1), ...face(2, 'menu', -1, 0), ...face(1, 'back', 1, 0), ...face(0, 'accept', 0, 1),
    );
  }

  /** A stick that is held still outside its dead zone for a while is worn, not used: a thumb is never that calm. */
  function worn(side, x, y, now) {
    const d = drift[side];
    if (Math.hypot(x, y) <= dead || Math.hypot(x, y) > 0.6 || Math.hypot(x - d.x, y - d.y) > 0.03) { d.x = x; d.y = y; d.since = now; }
    return now - d.since > DRIFT_AFTER;
  }

  function moveDot(side, x, y) {
    const len = Math.hypot(x, y), k = len > 1 ? WAY / len : WAY;
    parts[side].setAttribute('transform', `translate(${(x * k).toFixed(1)} ${(y * k).toFixed(1)})`);
    parts[side].classList.toggle('out', past(len, dead) > 0);
  }

  function frame(now) {
    raf = requestAnimationFrame(frame);
    const all = connected();
    // the one that is used right now, else the one shown so far
    const busy = all.find((p) => p.buttons.some((b) => b.pressed) || p.axes.slice(0, 4).some((a) => Math.abs(a) > 0.5));
    const pad = busy || all.find((p) => p.index === shown) || all[0] || null;
    const k = pad ? padKindOf(pad.id) : 'generic', dz = Math.min(0.6, (state.settings.padDeadZone || 15) / 100);
    if (k !== kind || dz !== dead) { kind = k; dead = dz; draw(); }
    if (pad && pad.index !== shown) load();
    shown = pad ? pad.index : null;
    root.classList.toggle('none', !pad);
    if (pad) readPad(pad, raw); else Object.assign(raw, { mask: 0, lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0 });
    for (const [bit, node] of parts.keys) node.classList.toggle('lit', !!(raw.mask >> bit & 1));
    parts.lt.style.transform = `scaleY(${raw.lt.toFixed(2)})`;
    parts.rt.style.transform = `scaleY(${raw.rt.toFixed(2)})`;
    moveDot('L', raw.lx, raw.ly);
    moveDot('R', raw.rx, raw.ry);
    const own = pad ? entryOf(list, pad) : null, wl = worn('L', raw.lx, raw.ly, now), wr = worn('R', raw.rx, raw.ry, now);
    const text = pad ? [own ? own.name : padName(pad.id) || t('set.cat.gamepad'), own && own.charge].filter(Boolean).join('  ·  ') : t('ctl.none');
    const more = wl ? t('ctl.driftL') : wr ? t('ctl.driftR') : '';
    if (saidAt !== text + more) { saidAt = text + more; name.textContent = text; note.textContent = more; }
    const held = !pad || state.input === 'pad', mute = held || state.settings.vibration === 'off';   // with the pad in the hand its buttons do it, see the hints
    if (go.hidden !== mute) go.hidden = mute;
    if (zone.hidden !== held) zone.hidden = held;
    const says = t('ctl.dead') + ': ' + t('ctl.d.' + zoneNow());
    if (zone.textContent !== says) zone.textContent = says;
  }

  async function load() { const r = await readPads(); list = r.list; }

  const leave = () => { set({ overlay: from ? 'settings' : null, ...(from ? { settingsPage: 'gamepad' } : {}) }); };

  subscribe((keys) => {
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'padtest';
    root.hidden = !on;
    cancelAnimationFrame(raf); clearInterval(timer); clearTimeout(leaving);
    leaving = 0;
    if (!on) { root.classList.remove('shown'); return; }
    shown = null; kind = null;
    go.classList.add('on');
    load();
    timer = setInterval(() => { if (!document.hidden) load(); }, CHARGE_EVERY);
    frame(performance.now());
    requestAnimationFrame(() => root.classList.add('shown'));
  });

  return {
    command(cmd) {
      if (cmd === 'accept') buzz('preview', true);
      else if (cmd === 'menu') pickZone();
      // the button lights first, then the page goes
      else if (cmd === 'back' && !leaving) { if (state.input === 'pad') leaving = setTimeout(leave, LEAVE_AFTER); else leave(); }
      return true;
    },
  };
}
