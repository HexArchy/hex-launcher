// The phone page: remote, games, what is running. Everything it knows comes from one held-open question (`wait`); hidden pages ask nothing.
import { LinkError, leave, pair, resume, send } from './link.js';
import { cleanCode } from './secure.js';
import { gifts, watchGifts } from './sent.js';
import { lang, phoneLang, setLang, span, t } from './texts.js';

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
const show = (id, on) => ($(id).hidden = !on);
const PAGE = 45;

let state = null;
let got = 0; // when the state came: the clock of a running game goes on from there
let tab = 'remote';
let run = 0; // the number of the loop that is allowed to go on

// ---------- texts, screens ----------

function label() {
  document.documentElement.lang = lang();
  for (const e of document.querySelectorAll('[data-t]')) e.textContent = t(e.dataset.t);
  for (const e of document.querySelectorAll('[data-label]')) e.setAttribute('aria-label', t(e.dataset.label));
  for (const e of document.querySelectorAll('[data-hint]')) {
    e.placeholder = t(e.dataset.hint);
    e.setAttribute('aria-label', t(e.dataset.hint));
  }
}

function screen(name) {
  for (const s of ['wait', 'pair', 'child', 'off', 'app']) show(s, s === name);
  if (name !== 'app') {
    closeSheet();
    art('');
  }
}

let toastTimer = 0;
function toast(text) {
  $('toast').textContent = text;
  $('toast').classList.add('on');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $('toast').classList.remove('on'), 2200);
}

/** Sends, says why not, and finds out what is wrong when nothing answers. */
async function ask(cmd) {
  try {
    const r = await send(cmd);
    if (r.e) toast(t('no.' + (r.e === 'bad' ? 'failed' : r.e)));
    return r;
  } catch (e) {
    lost(e);
    return { e: 'off' };
  }
}

// ---------- connection ----------

function lost(e) {
  run++;
  if (e instanceof LinkError && e.message === 'pair') {
    screen('pair');
    return;
  }
  // the PC closes the page after an answer: that is how it ends, not a fault
  if (told) return;
  screen('off');
}

async function connect() {
  const me = ++run;
  try {
    await resume();
    if (me === run) watch(me);
  } catch (e) {
    if (me === run) lost(e);
  }
}

async function watch(me) {
  let rev = null;
  while (me === run && !document.hidden) {
    const asked = Date.now();
    let s;
    try {
      s = await send(rev === null ? { c: 'wait' } : { c: 'wait', rev }, 35000);
    } catch (e) {
      // one lost answer is Wi-Fi, two are a PC that is gone
      if (me !== run || document.hidden) return;
      try {
        s = await send({ c: 'wait' });
      } catch {
        if (me === run) lost(e);
        return;
      }
    }
    if (me !== run) return;
    if (s.e) {
      // removed on the PC while the question was open: the next greeting tells
      connect();
      return;
    }
    // held open twice by two tabs of this phone they would answer each other at once
    if (s.rev === rev && Date.now() - asked < 1000) await new Promise((r) => setTimeout(r, 1000));
    rev = s.rev;
    if (s.child) {
      if (s.lang !== lang() && await setLang(s.lang)) label();
      child(s.child);
      continue;
    }
    told = asking = '';
    state = s;
    got = Date.now();
    if (s.lang !== lang() && await setLang(s.lang)) label();
    screen('app');
    paint();
    gifts(s.sent || []);
  }
}

document.addEventListener('visibilitychange', () => {
  if (document.hidden) { run++; told = ''; }
  else if ($('pair').hidden) connect();
});

function phoneName() {
  const ua = navigator.userAgent;
  if (/iPhone/.test(ua)) return 'iPhone';
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return 'iPad';
  // "Android 14; Pixel 8)"; newer browsers say "K" for every model
  const m = /Android [\d.]+; ([^;)]+?)(?: Build|\)|;)/.exec(ua);
  return m && m[1].length > 1 ? m[1] : /Android/.test(ua) ? 'Android' : 'Browser';
}

async function pairWith(raw) {
  const code = cleanCode(raw);
  $('pairError').textContent = code ? '' : t('err.format');
  if (!code) return;
  $('pairForm').classList.add('busy');
  try {
    await pair(code, phoneName());
    $('code').value = '';
    watch(++run);
  } catch (e) {
    screen('pair');
    $('pairError').textContent = t('err.' + (e instanceof LinkError ? e.message : 'off'));
  } finally {
    $('pairForm').classList.remove('busy');
  }
}

$('pairForm').addEventListener('submit', (e) => {
  e.preventDefault();
  pairWith($('code').value);
});
$('retry').addEventListener('click', () => {
  screen('wait');
  connect();
});

// ---------- a child asks (the PC has a child's profile open, and nothing else is to be seen here) ----------

let asking = ''; // the question on the screen
let told = ''; // the one that was answered here

function child({ may, question: q }) {
  screen('child');
  const now = q?.n || (may ? 'none' : 'shut');
  if (now === asking) return;
  asking = now;
  if (q || !may) told = '';
  $('childWho').textContent = q ? t(q.game ? 'asksGame' : 'asks', { who: q.who }) : '';
  $('childAsks').textContent = q ? q.game || t('moreTime') : t(told ? 'told' : 'childOpen');
  $('childText').textContent = q ? t('usedToday', { t: span(q.used * 60) }) : told ? '' : t(may ? 'noQuestion' : 'mayNot');
  const answer = (cls, text, a) =>
    button(cls, text, async () => {
      $('childAnswers').classList.add('busy');
      const r = await ask({ c: 'answer', n: q.n, a });
      $('childAnswers').classList.remove('busy');
      if (r.e && r.e !== 'gone') return;
      told = r.e ? '' : q.n;
      asking = '';
      child({ may, question: null });
    });
  $('childAnswers').replaceChildren(...(!q ? [] : [...(q.game ? [answer('main', 'allowGame', 'game')] : [answer('main', 'give15', '15'), answer('main', 'give30', '30')]), answer('plain', 'notNow', 'no')]));
}

// ---------- what the state looks like ----------

function paint() {
  const game = state.zone === 'game';
  show('remote', tab === 'remote');
  if (tab === 'next' && !state.next.length) {
    tab = 'games'; // the last one was taken off or finished
    which();
    if (!shown) list(true);
  }
  show('games', tab === 'games');
  show('next', tab === 'next');
  show('tabNext', !!state.next.length);
  for (const [id, name] of [['tabRemote', 'remote'], ['tabGames', 'games'], ['tabNext', 'next']]) {
    $(id).classList.toggle('on', tab === name);
    $(id).setAttribute('aria-pressed', String(tab === name));
  }
  if (tab === 'next') queue();
  show('pad', !game);
  show('playing', game);
  show('back', !game);
  const shut = state.zone !== 'open';
  $('pad').classList.toggle('shut', shut);
  $('padText').textContent = t(state.zone === 'away' ? 'padAway' : shut ? 'padClosed' : 'padHint');
  if (shut) $('pad').classList.remove('quiet');
  $('back').disabled = state.zone === 'away';
  field();
  volume();
  link();
  const can = state.power.sleep || state.power.shutdown;
  $('powerButton').dataset.can = String(can);
  const p = state.now[0];
  $('playNote').hidden = !p?.note;
  if (p) {
    $('playState').textContent = t(p.starting ? 'starting' : 'playing');
    $('playTitle').textContent = p.title || t('hiddenGame');
    $('playNote').lastElementChild.textContent = p.note;
  }
  clock();
  art(tab === 'remote' ? p?.id || '' : '');
}

// ---------- a page the TV sent here: only shown, a tap opens it ----------

let linkSeen = 0;
let linkClosed = 0;
function link() {
  const l = state.link;
  let url = null;
  try {
    url = l && l.n !== linkClosed ? new URL(l.url) : null;
  } catch { /* not an address */ }
  const ok = !!url && url.protocol === 'https:';
  show('link', ok);
  if (!ok) return;
  $('linkOpen').href = url.href;
  $('linkWhat').textContent = t('link.' + l.what);
  $('linkTitle').textContent = l.title;
  $('linkHost').textContent = url.host.replace(/^www\./, '');
  if (l.n === linkSeen) return;
  linkSeen = l.n;
  if (tab === 'remote') return;
  tab = 'remote';
  paint();
}
$('linkClose').addEventListener('click', () => {
  linkClosed = linkSeen;
  show('link', false);
});

function clock() {
  const p = state?.now[0];
  $('playTime').textContent = p && !p.starting ? span(p.secs + (Date.now() - got) / 1000) : '';
}
setInterval(() => {
  if (!document.hidden && state?.now.length) clock();
}, 20000);

let artOf = '';
async function art(id) {
  if (artOf === id) return;
  artOf = id;
  const img = $('art');
  img.classList.remove('on');
  if (!id) {
    img.hidden = true;
    return;
  }
  const url = await picture(id, true);
  if (artOf !== id || !url) return;
  img.hidden = false;
  img.onload = () => img.classList.add('on');
  img.src = url;
}

// ---------- pictures: they come through the encrypted channel, so they are fetched by hand ----------

const pictures = new Map();
const waiting = [];
let loading = 0;

function picture(id, wide) {
  const key = (wide ? 'w' : 'c') + id;
  const have = pictures.get(key);
  if (have) {
    pictures.delete(key);
    pictures.set(key, have);
    return have;
  }
  const p = new Promise((done) => {
    waiting[wide ? 'unshift' : 'push']({ id, wide, done });
    pump();
  });
  pictures.set(key, p);
  if (pictures.size > 160) {
    const [old, url] = pictures.entries().next().value;
    pictures.delete(old);
    url.then((u) => u && URL.revokeObjectURL(u));
  }
  return p;
}

function pump() {
  // three at a time: the others of the browser's six connections stay free for the remote
  while (loading < 3 && waiting.length) {
    const { id, wide, done } = waiting.shift();
    loading++;
    send({ c: 'cover', id, wide }, 15000)
      .then((r) => {
        if (r instanceof Blob) return done(URL.createObjectURL(r));
        // too fast: later once more; there is none: remembered
        if (r.e === 'slow') pictures.delete((wide ? 'w' : 'c') + id);
        return done('');
      })
      .catch(() => {
        pictures.delete((wide ? 'w' : 'c') + id);
        done('');
      })
      .finally(() => {
        loading--;
        pump();
      });
  }
}

// ---------- remote ----------

const pad = $('pad');
const dot = $('dot');
const STEP = 52;
let touch = null;
let steps = Promise.resolve();
let queued = 0;

function step(d) {
  // more than a few on their way: the finger is faster than the picture on the TV
  if (queued > 4 || !state || (state.zone !== 'open' && !(d === 'back' && state.zone === 'closed'))) return;
  queued++;
  navigator.vibrate?.(8);
  // one after the other: on two connections they could overtake each other
  steps = steps.then(() => ask({ c: 'nav', d })).finally(() => queued--);
}

pad.addEventListener('pointerdown', (e) => {
  if (touch) return;
  pad.setPointerCapture(e.pointerId);
  touch = { id: e.pointerId, x: e.clientX, y: e.clientY, at: Date.now(), moved: false };
  follow(e);
  dot.classList.add('on');
  if (state?.zone === 'open') pad.classList.add('quiet');
});
pad.addEventListener('pointermove', (e) => {
  if (!touch || e.pointerId !== touch.id) return;
  follow(e);
  const dx = e.clientX - touch.x;
  const dy = e.clientY - touch.y;
  if (Math.max(Math.abs(dx), Math.abs(dy)) < STEP) return;
  touch.moved = true;
  touch.x = e.clientX;
  touch.y = e.clientY;
  step(Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 'right' : 'left') : dy > 0 ? 'down' : 'up');
});
const lift = (e) => {
  if (!touch || e.pointerId !== touch.id) return;
  const tap = e.type === 'pointerup' && !touch.moved && Date.now() - touch.at < 400 && Math.hypot(e.clientX - touch.x, e.clientY - touch.y) < 14;
  touch = null;
  dot.classList.remove('on');
  if (tap) step('ok');
};
pad.addEventListener('pointerup', lift);
pad.addEventListener('pointercancel', lift);
function follow(e) {
  const r = pad.getBoundingClientRect();
  dot.style.transform = `translate(${e.clientX - r.left}px, ${e.clientY - r.top}px)`;
}
pad.addEventListener('keydown', (e) => {
  const d = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'ok', ' ': 'ok', Escape: 'back' }[e.key];
  if (!d) return;
  e.preventDefault();
  step(d);
});
$('back').addEventListener('click', () => step('back'));

// ---------- typing ----------

// Enter that takes a word of the input method (Chinese, Japanese, Korean); 229 is what Safari says after the word is taken
const composing = (e) => e.isComposing || e.keyCode === 229;
const input = $('fieldText');
let typing = null; // the number of the field on the PC
let mine = false; // typed here and not yet confirmed by the PC
let sendTimer = 0;

function field() {
  const f = state.field;
  show('field', !!f);
  if (!f) {
    if (typing !== null) input.blur();
    typing = null;
    return;
  }
  $('fieldLabel').textContent = f.label || t('typeHere');
  input.placeholder = t('typeHere');
  input.maxLength = f.max || 2000;
  input.enterKeyHint = f.lines ? 'enter' : 'done';
  // a key or an address is not a sentence
  input.setAttribute('autocapitalize', state.zone === 'open' ? 'sentences' : 'none');
  input.setAttribute('autocorrect', state.zone === 'open' ? 'on' : 'off');
  input.setAttribute('autocomplete', 'off');
  if (typing !== f.id) {
    typing = f.id;
    mine = false;
    input.value = f.value;
  } else if (!mine && document.activeElement !== input) {
    input.value = f.value;
  }
  grow();
}
function grow() {
  input.style.height = 'auto';
  input.style.height = input.scrollHeight + 'px';
}
function type(done) {
  clearTimeout(sendTimer);
  sendTimer = 0;
  if (typing === null) return;
  const cmd = { c: 'text', field: typing, v: input.value };
  if (done) cmd.done = true;
  steps = steps.then(() => ask(cmd)).then(() => (mine = sendTimer !== 0));
}
input.addEventListener('input', () => {
  mine = true;
  if (!state.field?.lines && input.value.includes('\n')) input.value = input.value.replace(/\n/g, ' ');
  grow();
  sendTimer ||= setTimeout(() => type(false), 120);
});
input.addEventListener('keydown', (e) => {
  if (e.key !== 'Enter' || composing(e) || state.field?.lines) return;
  e.preventDefault();
  const open = state.zone === 'open';
  type(open);
  input.blur();
  if (!open) toast(t('confirmOnPc'));
});
$('field').addEventListener('submit', (e) => e.preventDefault());

// ---------- volume ----------

const level = $('level');
let volBusy = false;
let volNext = null;
let volHeld = 0;

function volume() {
  const v = state.volume;
  show('volume', !!v);
  if (!v) return;
  $('volume').classList.toggle('off', v.muted);
  $('mute').setAttribute('aria-pressed', String(v.muted));
  if (Date.now() - volHeld > 1200) level.value = v.level;
}
async function sendVolume(v) {
  volNext = v;
  if (volBusy) return;
  volBusy = true;
  while (volNext !== null) {
    const now = volNext;
    volNext = null;
    if ((await ask({ c: 'volume', v: now })).e) volNext = null;
    // ten a second are smooth and far from the limit
    await new Promise((r) => setTimeout(r, 90));
  }
  volBusy = false;
}
level.addEventListener('input', () => {
  volHeld = Date.now();
  sendVolume(Number(level.value));
});
$('mute').addEventListener('click', () => ask({ c: 'mute', on: !state.volume.muted }));

// ---------- games ----------

let onlyInstalled = true;
let shown = 0;
let total = 0;
let listRun = 0;
let listBusy = false;
const seen = new IntersectionObserver(
  (list) => {
    for (const { target, isIntersecting } of list) {
      if (!isIntersecting) continue;
      seen.unobserve(target);
      picture(target.dataset.id, false).then((url) => {
        if (!url || !target.isConnected) return;
        const img = el('img');
        img.alt = '';
        img.onload = () => img.classList.add('on');
        img.src = url;
        target.append(img);
      });
    }
  },
  { rootMargin: '300px' },
);
new IntersectionObserver((l) => l.some((e) => e.isIntersecting) && tab === 'games' && shown < total && list(false)).observe($('more'));

async function list(fresh) {
  if (!fresh && listBusy) return;
  const me = fresh ? ++listRun : listRun;
  listBusy = true;
  const r = await ask({ c: 'games', q: $('query').value.trim(), installed: onlyInstalled, from: fresh ? 0 : shown, n: PAGE });
  if (me !== listRun) return;
  listBusy = false;
  if (r.e) return;
  if (fresh) {
    waiting.splice(0).forEach((w) => {
      pictures.delete((w.wide ? 'w' : 'c') + w.id);
      w.done('');
    });
    $('grid').textContent = '';
    shown = 0;
  }
  total = r.total;
  shown += r.games.length;
  for (const g of r.games) {
    const b = el('button', 'game' + (g.installed ? '' : ' away'));
    b.dataset.id = g.id;
    b.setAttribute('aria-label', g.title);
    b.append(el('span', '', g.title));
    b.addEventListener('click', () => openGame(g));
    $('grid').append(b);
    seen.observe(b);
  }
  show('empty', !total);
}

function which() {
  $('which').textContent = t(onlyInstalled ? 'installed' : 'all');
}
$('which').addEventListener('click', () => {
  onlyInstalled = !onlyInstalled;
  which();
  list(true);
});
let queryTimer = 0;
$('query').addEventListener('input', () => {
  clearTimeout(queryTimer);
  queryTimer = setTimeout(() => list(true), 250);
});
$('query').addEventListener('keydown', (e) => e.key === 'Enter' && !composing(e) && e.target.blur());

async function openGame(g) {
  const pic = el('img', 'wide');
  pic.alt = '';
  const note = el('p', 'note');
  note.hidden = true;
  const parts = [pic, el('h1', '', g.title), el('p', '', g.minutes ? t('played', { t: span(g.minutes * 60) }) : t('never')), note];
  const queued = state.next.includes(g.id);
  if (!g.installed) parts.push(el('p', '', t('notInstalled')));
  else if (state.zone === 'game') parts.push(el('p', '', t('no.game')));
  else {
    const play = el('button', 'main', t('play'));
    play.addEventListener('click', async () => {
      play.classList.add('busy');
      const r = await ask({ c: 'play', id: g.id });
      closeSheet();
      if (r.e) return;
      toast(t('started'));
      tab = 'remote';
      paint();
      scrollTo(0, 0);
    });
    parts.push(play);
  }
  parts.push(
    button('plain', queued ? 'offNext' : 'toNext', async () => {
      closeSheet();
      if (await place(g.id, !queued)) toast(t(queued ? 'removed' : 'added'));
    }),
    button('plain', 'close', closeSheet),
  );
  const mine = openSheet(parts, g.title);
  picture(g.id, true).then(async (url) => {
    const u = url || (await picture(g.id, false));
    if (u) pic.src = u;
    else pic.hidden = true;
  });
  const full = await send({ c: 'game', id: g.id }).catch(() => ({}));
  if (sheetRun === mine && full.game?.note) {
    note.textContent = full.game.note;
    note.hidden = false;
  }
}

// ---------- "Play next": the PC keeps the order, the page shows it and asks for a change ----------

let queueOf = ''; // the order that is drawn
let queueRun = 0;
let moves = 0; // on their way: what the PC says before it has them all is old
let moving = Promise.resolve();

/** Before the game `before`, or last. True when the PC did it. */
function place(id, on, before) {
  const cmd = before ? { c: 'place', id, on, before } : { c: 'place', id, on };
  return (moving = moving.then(async () => !(await ask(cmd)).e));
}

const arrow = (dir) => {
  const b = el('button', 'icon');
  b.innerHTML = `<svg viewBox="0 0 24 24"><path d="${dir === 'up' ? 'M6 15l6-6 6 6' : 'M6 9l6 6 6-6'}"/></svg>`;
  return b;
};

async function queue() {
  if (moves || state.next.join('\n') === queueOf) return;
  const me = ++queueRun;
  const r = await ask({ c: 'next' });
  if (me !== queueRun || r.e) return;
  const order = r.games.map((g) => g.id).join('\n');
  if (order === queueOf) return;
  queueOf = order;
  draw(r.games);
}

function draw(games, focus) {
  $('queue').replaceChildren(
    ...games.map((g, i) => {
      const li = el('li');
      const open = el('button', 'open');
      const thumb = el('span', 'thumb');
      open.append(thumb, el('span', '', g.title));
      open.addEventListener('click', () => openGame(g));
      picture(g.id, false).then((url) => {
        if (!url) return;
        const img = el('img');
        img.alt = '';
        img.src = url;
        thumb.append(img);
      });
      li.append(open);
      for (const dir of ['up', 'down']) {
        const to = dir === 'up' ? i - 1 : i + 1;
        const b = arrow(dir);
        b.disabled = to < 0 || to >= games.length;
        b.setAttribute('aria-label', t(dir) + ': ' + g.title);
        b.addEventListener('click', () => move(games, i, to, dir));
        if (focus && focus.id === g.id && focus.dir === dir) setTimeout(() => (b.disabled ? open : b).focus({ preventScroll: true }));
        li.append(b);
      }
      return li;
    }),
  );
}

/** Shown at once; what the PC says afterwards counts. */
async function move(games, from, to, dir) {
  const list = [...games];
  const [g] = list.splice(from, 1);
  list.splice(to, 0, g);
  queueRun++;
  queueOf = list.map((x) => x.id).join('\n');
  draw(list, { id: g.id, dir });
  moves++;
  if (!(await place(g.id, true, list[to + 1]?.id))) queueOf = '';
  moves--;
  if (tab === 'next') queue();
}

// ---------- sheets ----------

let sheetRun = 0;
let before = null;
const button = (cls, text, run) => {
  const b = el('button', cls, t(text));
  b.addEventListener('click', run);
  return b;
};
function openSheet(parts, name) {
  if ($('sheet').hidden) before = document.activeElement;
  $('sheetBody').replaceChildren(...parts);
  $('sheetBody').setAttribute('aria-label', name);
  show('sheet', true);
  document.body.style.overflow = 'hidden';
  $('sheetBody').querySelector('button')?.focus({ preventScroll: true });
  return ++sheetRun;
}
function closeSheet() {
  if ($('sheet').hidden) return;
  sheetRun++;
  show('sheet', false);
  document.body.style.overflow = '';
  before?.focus?.({ preventScroll: true });
}
$('sheetBack').addEventListener('click', closeSheet);
document.addEventListener('keydown', (e) => {
  if ($('sheet').hidden) return;
  if (e.key === 'Escape') closeSheet();
  if (e.key !== 'Tab') return;
  const all = [...$('sheetBody').querySelectorAll('button, a[href]')];
  const at = all.indexOf(document.activeElement) + (e.shiftKey ? -1 : 1);
  e.preventDefault();
  all[(at + all.length) % all.length]?.focus();
});

const question = (title, text, yes) =>
  openSheet([el('h1', '', t(title)), ...(text ? [el('p', '', t(text))] : []), button('main', 'yes', yes), button('plain', 'no', closeSheet)], t(title));

async function power(a) {
  const r = await ask({ c: 'power', a });
  if (r.e) return closeSheet();
  const what = a === 'sleep' ? 'Sleep' : 'Shutdown';
  question('ask' + what, r.game ? 'askGame' + what : '', async () => {
    closeSheet();
    await ask({ c: 'power', a, yes: r.ask });
  });
}
$('powerButton').addEventListener('click', () => {
  const list = [];
  if (state.power.sleep) list.push(button('plain', 'sleep', () => power('sleep')));
  if (state.power.shutdown) list.push(button('plain', 'shutdown', () => power('shutdown')));
  list.push(
    button('plain', 'leave', () =>
      question('askLeave', 'leaveText', async () => {
        run++;
        await leave().catch(() => {});
        screen('pair');
      }),
    ),
    button('main', 'close', closeSheet),
  );
  openSheet([el('h1', '', t('power')), ...list], t('power'));
});

watchGifts({ openSheet, closeSheet, button, el, toast });

// ---------- start ----------

$('tabRemote').addEventListener('click', () => {
  tab = 'remote';
  scrollTo(0, 0);
  paint();
});
$('tabGames').addEventListener('click', () => {
  tab = 'games';
  scrollTo(0, 0);
  paint();
  which();
  if (!shown) list(true);
});
$('tabNext').addEventListener('click', () => {
  tab = 'next';
  scrollTo(0, 0);
  paint();
});

await setLang(phoneLang(navigator.language));
label();
const code = /^#k=([0-9A-Za-z-]+)$/.exec(location.hash)?.[1];
if (location.hash) history.replaceState(null, '', location.pathname);
if (code) pairWith(code);
else connect();
