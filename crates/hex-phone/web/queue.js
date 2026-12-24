// "Play next": the PC keeps the order, this page shows it and asks for a change. A row is dragged by its handle; a tap on the handle brings
// two arrows instead, for a screen reader, a keyboard or a hand that cannot drag.
import { $, el, icon, image } from './page.js';
import { t } from './texts.js';

let ui = null; // { ask, picture, openGame }
let games = [];
let drawn = ''; // the order on the screen
let run = 0;
let moves = 0; // on their way: what the PC says before it has them all is old
let moving = Promise.resolve();
let arrows = ''; // the game whose arrows are shown
let drag = null;

export const startQueue = (parts) => (ui = parts);
/** Another language: the names of the buttons are written again. */
export const forgetQueue = () => (drawn = '');

/** Before the game `before`, or last. True when the PC did it. */
export function place(id, on, before) {
  const cmd = before ? { c: 'place', id, on, before } : { c: 'place', id, on };
  return (moving = moving.then(async () => !(await ui.ask(cmd)).e));
}

const key = (list) => list.map((g) => g.id).join('\n');

/** Shows the order `ids`; asks the PC only when it is another one. */
export async function showQueue(ids) {
  if (moves || drag || ids.join('\n') === drawn) return;
  const me = ++run;
  const r = await ui.ask({ c: 'next' });
  if (me !== run || r.e || drag || key(r.games) === drawn) return;
  games = r.games;
  draw();
}

function draw(focus) {
  drawn = key(games);
  $('queue').replaceChildren(...games.map(row));
  if (!focus) return;
  const li = $('queue').children[games.findIndex((g) => g.id === focus.id)];
  const b = li?.querySelector(`[data-dir="${focus.dir}"]`);
  (b && !b.disabled ? b : li?.querySelector('[data-dir]:not(:disabled), .grip'))?.focus({ preventScroll: true });
}

function row(g, i) {
  const li = el('li');
  const open = el('button', 'open');
  const thumb = el('span', 'thumb');
  open.append(thumb, el('span', '', g.title));
  open.addEventListener('click', () => ui.openGame(g));
  ui.picture(g.id, false).then((url) => image(url, thumb));
  li.append(open);
  if (arrows === g.id) {
    for (const dir of ['up', 'down']) {
      const to = dir === 'up' ? i - 1 : i + 1;
      const b = icon(dir, t(dir) + ': ' + g.title, () => move(i, to, dir));
      b.dataset.dir = dir;
      b.disabled = to < 0 || to >= games.length;
      li.append(b);
    }
  }
  if (games.length > 1) {
    const grip = icon('grip', t('reorder') + ': ' + g.title);
    grip.classList.add('grip');
    grip.setAttribute('aria-expanded', String(arrows === g.id));
    // a tap; after a drag the browser sends one too
    grip.addEventListener('click', () => {
      if (Date.now() - dragged < 400) return;
      arrows = arrows === g.id ? '' : g.id;
      draw({ id: g.id, dir: 'down' });
    });
    grip.addEventListener('pointerdown', (e) => lift(e, li, i));
    li.append(grip);
  }
  return li;
}

/** Shown at once; what the PC says afterwards counts. */
async function move(from, to, dir) {
  const [g] = games.splice(from, 1);
  games.splice(to, 0, g);
  run++;
  draw({ id: g.id, dir });
  $('say').textContent = t('nowAt', { name: g.title, n: to + 1, of: games.length });
  moves++;
  if (!(await place(g.id, true, games[to + 1]?.id))) drawn = '';
  moves--;
  ui.changed();
}

// ---------- dragging ----------

const FAR = 6; // less is a tap
const EDGE = 90;
let dragged = 0;

function lift(e, li, from) {
  if (drag || (e.pointerType === 'mouse' && e.button)) return;
  const all = [...$('queue').children];
  const tops = all.map((x) => x.offsetTop);
  const grip = e.currentTarget;
  grip.setPointerCapture(e.pointerId);
  drag = { id: e.pointerId, y: e.clientY, at: e.clientY, page: scrollY, on: false, to: from };
  const step = tops.length > 1 ? tops[1] - tops[0] : 0;

  const follow = () => {
    const by = drag.at - drag.y + scrollY - drag.page;
    if (!drag.on && Math.abs(by) < FAR) return;
    if (!drag.on) {
      drag.on = true;
      $('queue').classList.add('dragging');
      li.classList.add('held');
      navigator.vibrate?.(12);
    }
    li.style.transform = `translateY(${by}px)`;
    drag.to = Math.max(0, Math.min(all.length - 1, from + Math.round(by / step)));
    all.forEach((x, i) => {
      if (x === li) return;
      const by = i > from && i <= drag.to ? -step : i < from && i >= drag.to ? step : 0;
      x.style.transform = by ? `translateY(${by}px)` : '';
    });
  };
  // near an edge the page goes on under the finger
  const roll = () => {
    if (!drag) return;
    if (drag.on) {
      const by = drag.at < EDGE ? -7 : drag.at > innerHeight - EDGE ? 7 : 0;
      if (by) {
        scrollBy(0, by);
        follow();
      }
    }
    requestAnimationFrame(roll);
  };
  const go = (m) => {
    if (m.pointerId !== drag.id) return;
    drag.at = m.clientY;
    follow();
  };
  const end = (m) => {
    if (m.pointerId !== drag.id) return;
    for (const [k, f] of [['pointermove', go], ['pointerup', end], ['pointercancel', end]]) grip.removeEventListener(k, f);
    const { on, to } = drag;
    drag = null;
    $('queue').classList.remove('dragging');
    if (!on) return;
    dragged = Date.now();
    if (m.type === 'pointerup' && to !== from) {
      arrows = '';
      move(from, to);
    } else {
      draw();
      ui.changed();
    }
  };
  for (const [k, f] of [['pointermove', go], ['pointerup', end], ['pointercancel', end]]) grip.addEventListener(k, f);
  requestAnimationFrame(roll);
}
