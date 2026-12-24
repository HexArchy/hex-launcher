// The phone page: remote, games, what is running. Everything it knows comes from one held-open question (`wait`); hidden pages ask nothing.
import { LinkError, endWait, leave, pair, resume, send } from './link.js';
import { editNote, isWriting, paintNote } from './note.js';
import { settle, startBack } from './back.js';
import { $, button, closeSheet, cross, el, image, isSheet, openSheet, show, toast } from './page.js';
import { forgetQueue, place, showQueue, startQueue } from './queue.js';
import { cleanCode } from './secure.js';
import { gifts, watchGifts } from './sent.js';
import { lang, phoneLang, setLang, span, t } from './texts.js';

const PAGE = 45;
const SPOKE = 'hex-phone-lang';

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
  forgetQueue();
  try {
    localStorage.setItem(SPOKE, lang()); // "no connection" in the language of Hex too
  } catch { /* a private window */ }
}

function screen(name) {
  for (const s of ['wait', 'pair', 'child', 'off', 'app']) show(s, s === name);
  if (name !== 'app') {
    closeSheet();
    art('');
  }
  settle();
}

/** Sends, says why not, and finds out what is wrong when nothing answers. */
async function ask(cmd) {
  const me = run;
  try {
    const r = await send(cmd);
    if (r.e) toast(t('no.' + (r.e === 'bad' ? 'failed' : r.e)));
    return r;
  } catch (e) {
    if (me === run) lost(e);
    return { e: 'off' };
  }
}

// ---------- connection ----------

const LONGEST = 10000; // for one try, whatever hangs
let tries = 0;
let again = 0;
let going = ''; // the PC was sent to sleep or shut down from here: its silence is no fault
let wentAt = 0;

/** Nothing of Hex to be seen: why, and what helps. */
function offPage(title, text, button) {
  $('offTitle').textContent = t(title);
  $('offText').textContent = text ? t(text) : '';
  show('offText', !!text);
  show('retry', button);
  screen('off');
}

/** Tries at once a second time, then says what is wrong and goes on trying by itself, less and less often. */
function lost(e) {
  run++;
  clearTimeout(again);
  if (e instanceof LinkError && e.message === 'pair') {
    tries = 0;
    going = '';
    screen('pair');
    return;
  }
  if (document.hidden) return;
  tries++;
  if (tries === 1) {
    connect();
    return;
  }
  // the PC closes the page after an answer: that is how it ends, not a fault. And nobody is interrupted in the middle of a note.
  if (!told && !going && !isWriting()) offPage('offTitle', tries > 5 ? 'offLong' : 'offText', true);
  again = setTimeout(connect, Math.min(15000, 1000 * 2 ** (tries - 1)));
}

async function connect() {
  const me = ++run;
  clearTimeout(again);
  let late = 0;
  try {
    await Promise.race([resume(), new Promise((_, no) => (late = setTimeout(() => no(new LinkError('off')), LONGEST)))]);
    if (me === run) watch(me);
  } catch (e) {
    if (me === run) lost(e);
  } finally {
    clearTimeout(late);
  }
}

/** The phone woke up, or is in another network: what was on its way is lost, and nobody would say so for half a minute. */
function wake() {
  if (document.hidden) return;
  // the code is being typed
  if (!$('pair').hidden && ($('code').value || document.activeElement === $('code'))) return;
  // opened again later: "going to sleep" is no longer true, "no connection" is
  if (Date.now() - wentAt > 60000) going = '';
  tries = 0;
  endWait();
  connect();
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
    tries = 0;
    going = '';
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
  if (!document.hidden) return wake();
  run++;
  told = '';
  clearTimeout(again);
});
addEventListener('online', wake);
addEventListener('pageshow', (e) => e.persisted && wake());
navigator.connection?.addEventListener?.('change', wake);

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
  tries = 1;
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
  $('childAnswers').replaceChildren(...(!q ? [] : [...(q.game ? [answer('main', 'allowGame', 'game')] : [answer('main', 'give15', '15'), answer('plain', 'give30', '30')]), answer('quiet', 'notNow', 'no')]));
}

// ---------- what the state looks like ----------

function paint() {
  const game = state.zone === 'game';
  show('remote', tab === 'remote');
  if (tab === 'next' && !state.next.length) {
    tab = 'games'; // the last one was taken off or finished
    if (!shown) list(true);
  }
  show('games', tab === 'games');
  show('next', tab === 'next');
  for (const [id, on] of [['tabRemote', tab === 'remote'], ['tabGames', tab !== 'remote']]) {
    $(id).classList.toggle('on', on);
    $(id).setAttribute('aria-pressed', String(on));
  }
  settle();
  nextLine();
  if (tab === 'next') showQueue(state.next);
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
  // of a hidden game nothing is known here, so nothing can be written
  $('playNote').hidden = !p?.id;
  if (p) {
    $('playState').textContent = t(p.starting ? 'starting' : 'playing');
    $('playTitle').textContent = p.title || t('hiddenGame');
    paintNote($('playNote'), p.note);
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

$('playNote').addEventListener('click', () => {
  const p = state?.now[0];
  if (p?.id) editNote(p, p.note, () => {});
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
  touch = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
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
  const tap = e.type === 'pointerup' && !touch.moved && Math.hypot(e.clientX - touch.x, e.clientY - touch.y) < 14;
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
for (const b of $('keys').children) b.addEventListener('click', () => step(b.dataset.step));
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
  const fresh = typing !== f.id;
  if (fresh) {
    typing = f.id;
    mine = false;
    input.value = f.value;
  } else if (!mine && document.activeElement !== input) {
    input.value = f.value;
  }
  grow();
  // it was opened on the TV just now: the phone is its keyboard, unless something is being done here
  if (!fresh || tab === 'remote' || !$('sheet').hidden || document.activeElement === $('query')) return;
  tab = 'remote';
  scrollTo(0, 0);
  paint();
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

let everything = false; // games that are not installed too; a search always looks at all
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
        if (target.isConnected) image(url, target);
      });
    }
  },
  { rootMargin: '300px' },
);
let atEnd = false; // the end of the list is in sight: the next part is fetched now, or as soon as this one is there
const more = () => atEnd && tab === 'games' && shown < total && list(false);
new IntersectionObserver((l) => {
  atEnd = l[l.length - 1].isIntersecting;
  more();
}, { rootMargin: '400px' }).observe($('more'));

async function list(fresh) {
  if (!fresh && listBusy) return;
  const me = fresh ? ++listRun : listRun;
  listBusy = true;
  const q = $('query').value.trim();
  const r = await ask({ c: 'games', q, installed: !q && !everything, from: fresh ? 0 : shown, n: PAGE });
  if (me !== listRun) return;
  listBusy = false;
  if (r.e) {
    if (!fresh) setTimeout(more, 1000);
    return;
  }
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
  nextLine();
  show('others', false);
  // after the observer has seen where the end is now
  if (shown < total) setTimeout(more, 100);
  if (q || everything || shown < total) return;
  // the end of the installed ones: are there others at all?
  const all = await send({ c: 'games', from: 0, n: 1 }).catch(() => ({}));
  if (me === listRun) show('others', all.total > total);
}

$('others').addEventListener('click', () => {
  everything = true;
  list(true);
});

/** One line above the games as long as something is in "Play next". */
let lineOf = '';
function nextLine() {
  const ids = state?.next || [];
  show('nextLine', !!ids.length && !$('query').value.trim());
  if (ids.join('\n') === lineOf) return;
  lineOf = ids.join('\n');
  $('nextCount').textContent = ids.length;
  $('nextArt').replaceChildren(
    ...ids.slice(0, 3).map((id) => {
      const s = el('span', 'thumb');
      picture(id, false).then((url) => image(url, s));
      return s;
    }),
  );
}
let queryTimer = 0;
$('query').addEventListener('input', () => {
  clearTimeout(queryTimer);
  queryTimer = setTimeout(() => list(true), 250);
});
$('query').addEventListener('keydown', (e) => e.key === 'Enter' && !composing(e) && e.target.blur());

async function openGame(g) {
  const pic = el('img', 'wide');
  pic.alt = '';
  const note = el('button', 'note');
  note.type = 'button';
  note.hidden = true;
  const parts = [cross(), pic, el('h1', '', g.title), el('p', '', g.minutes ? t('played', { t: span(g.minutes * 60) }) : t('never')), note];
  const queued = state.next.includes(g.id);
  if (!g.installed) parts.push(el('p', '', t(g.away ? 'driveOff' : 'notInstalled')));
  else if (state.zone === 'game') parts.push(el('p', '', t(state.now[0]?.id === g.id ? 'playing' : 'closeFirst')));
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
  );
  const mine = openSheet(parts, g.title);
  picture(g.id, true).then(async (url) => {
    const u = url || (await picture(g.id, false));
    pic.onerror = () => (pic.hidden = true);
    if (u) pic.src = u;
    else pic.hidden = true;
  });
  const full = await send({ c: 'game', id: g.id }).catch(() => ({}));
  if (!isSheet(mine) || !full.game) return;
  paintNote(note, full.game.note || '');
  note.hidden = false;
  note.addEventListener('click', () => editNote(g, full.game.note || '', () => {}));
}

// ---------- power ----------

/** `does`: the word on the button, what a yes does. */
const question = (title, text, does, yes) =>
  openSheet([el('h1', '', t(title)), ...(text ? [el('p', '', t(text))] : []), button('main', does, yes), button('plain', 'cancel', closeSheet)], t(title));

async function power(a) {
  const r = await ask({ c: 'power', a });
  if (r.e) return closeSheet();
  const what = a === 'sleep' ? 'Sleep' : 'Shutdown';
  question('ask' + what, r.game ? 'askGame' + what : '', 'do' + what, async () => {
    closeSheet();
    if ((await ask({ c: 'power', a, yes: r.ask })).e) return;
    wentAt = Date.now();
    going = 'going' + what; // until the PC says something again
    offPage(going, '', false);
  });
}
$('powerButton').addEventListener('click', () => {
  const list = [];
  if (state.power.sleep) list.push(button('plain', 'sleep', () => power('sleep')));
  if (state.power.shutdown) list.push(button('plain', 'shutdown', () => power('shutdown')));
  list.push(
    button('quiet', 'leave', () =>
      question('askLeave', 'leaveText', 'doLeave', async () => {
        run++;
        await leave().catch(() => {});
        screen('pair');
      }),
    ),
  );
  openSheet([cross(), el('h1', '', t('power')), ...list], t('power'));
});

watchGifts({ openSheet, closeSheet, button, el, toast });
startQueue({ ask, picture, openGame, changed: () => tab === 'next' && paint() });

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
  if (!shown) list(true);
});
$('nextLine').addEventListener('click', () => {
  tab = 'next';
  scrollTo(0, 0);
  paint();
  $('nextBack').focus({ preventScroll: true });
});
function leaveNext() {
  tab = 'games';
  paint();
  if (!shown) list(true);
}
$('nextBack').addEventListener('click', leaveNext);

await setLang(phoneLang(navigator.language));
try {
  const spoke = localStorage.getItem(SPOKE);
  if (spoke) await setLang(spoke);
} catch { /* a private window */ }
label();
const code = /^#k=([0-9A-Za-z-]+)$/.exec(location.hash)?.[1];
if (location.hash) history.replaceState(null, '', location.pathname);
// "Play next" lies under a sheet, and counts only while it can be seen
startBack({ count: () => ($('sheet').hidden ? 0 : 1) + (tab === 'next' && !$('app').hidden ? 1 : 0), close: () => ($('sheet').hidden ? leaveNext() : closeSheet()) });
if (code) pairWith(code);
else connect();
