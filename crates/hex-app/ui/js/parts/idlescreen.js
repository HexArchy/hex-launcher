// Idle screen, the pictures: art of the user's games (and their screenshots), one at a time, each moving very slowly, with the time and the
// name in a corner that changes with every picture, so nothing stays on one spot of the panel. The first one is the art behind the current
// screen: the interface seems to dissolve and leave it. Once the pictures cover the window, the interface under them is not drawn.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { state, gameById, launcherOn, isChild } from '../state.js';
import { pickHero, loadImg, analyze, focusPos, devW } from './art.js';
import { goodBackdrop } from '../views/background.js';
import { isEdited } from '../edits.js';
import { loadMedia, canShow } from '../media.js';
import { clockText } from '../util.js';

const HOLD_MS = 24000, FADE_MS = 2400, COVER_MS = 1500, LEAVE_MS = 280;
const SHOTS = 60;
const root = document.documentElement;

const visible = (g) => !!g && !g.hidden && !g.addon && launcherOn(g.source);
function shuffle(list) {
  const a = [...list];
  for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; }
  return a;
}
/** The game whose art is behind the current screen. */
const current = () => gameById(state.screen === 'page' ? state.pageId : state.screen === 'library' ? state.libFocusId : state.lastGameId);

/** What to show, in order: [{ id, src, shot }]. Games that are here or were played come before the rest of what the user owns.
 *  `only`: the shots and nothing else, as long as there is one. */
export function pictures(games, cur, shots = [], only = false) {
  const seen = shots.filter((s) => visible(s.game));
  if (only && seen.length) return shuffle(seen).map((s) => ({ id: s.game.id, src: imgUrl(s.path, devW()), shot: true }));
  const art = games.filter((g) => visible(g) && pickHero(g));
  const own = art.filter((g) => g.installed || g.lastPlayed);
  const list = shuffle(own.length > 5 ? own : art).map((g) => ({ id: g.id, src: imgUrl(pickHero(g), devW()), shot: false }));
  const mine = shuffle(seen).slice(0, SHOTS).map((s) => ({ id: s.game.id, src: imgUrl(s.path, devW()), shot: true }));
  const out = [];
  while (list.length || mine.length) { out.push(...list.splice(0, 2), ...mine.splice(0, 1)); }   // two of the games, one of the user's own
  const i = visible(cur) ? out.findIndex((x) => x.id === cur.id && !x.shot) : -1;
  if (i > 0) out.unshift(...out.splice(i, 1));
  return out;
}

/** `favs`: the favourites of the gallery only. For a child the backend lists the pictures of its own games and no others. */
export async function createIdleScreen({ shots, favs = false, still }) {
  let files = [];
  if (favs || (shots && !isChild())) { try { files = (await loadMedia()).items.filter((x) => !x.clip && x.game && canShow(x) && (!favs || x.fav)).map((x) => ({ path: x.path, game: gameById(x.game) })); } catch (e) { console.warn('idle', e); } }
  let deck = pictures(state.games, current(), files, favs);
  const el = h('div', { class: 'idle', id: 'idle', 'aria-hidden': 'true' });
  let n = -1, slides = 0, timer = 0, clockTimer = 0, cur = null, gone = false;

  /** The next good picture as a slide, or null when there is none. Weak ones leave the list. */
  async function next() {
    while (deck.length && !gone && still()) {
      n = (n + 1) % deck.length;
      const it = deck[n], g = gameById(it.id);
      let img = null;
      if (visible(g)) { try { img = await loadImg(it.src); } catch { /* skipped below */ } }
      const a = img && goodBackdrop(img) ? analyze(img, 'h:' + it.src) : null;
      if (!img || !goodBackdrop(img) || (a && a.logo && !it.shot && !isEdited(g, 'hero'))) { deck = deck.filter((x) => x !== it); n--; continue; }
      const ia = img.naturalWidth / img.naturalHeight, va = innerWidth / innerHeight;
      img.alt = ''; img.draggable = false;
      img.style.objectPosition = `${ia > va && a ? focusPos(a.p[0], va / ia, 50, 35, 65) : 50}% ${ia < va && a ? focusPos(a.p[1], ia / va, 30, 0, 22) : 40}%`;   // as background.js crops it
      await img.decode?.().catch(() => {});
      return { id: it.id, title: g.title, img };
    }
    return null;
  }
  function put(s) {
    const time = h('b', null, clockText());
    const box = h('div', { class: 'idle-slide c' + slides % 4 + (s ? '' : ' bare') }, s && s.img, h('div', { class: 'idle-text' }, time, s && h('span', null, s.title)));
    const old = [...el.children];
    el.append(box);
    cur = { id: s && slides ? s.id : null, time };   // the first picture is where the user already was
    slides++;
    void box.offsetWidth;   // commits opacity 0, so the fade runs
    box.classList.add('in');
    setTimeout(() => old.forEach((o) => o.remove()), FADE_MS + 100);
  }
  const queue = () => { timer = setTimeout(async () => {
    const s = await next();
    if (gone) return;
    if (s || !deck.length) put(s);
    queue();
  }, HOLD_MS); };
  const tick = () => { clockTimer = setTimeout(() => { cur.time.textContent = clockText(); tick(); }, 60000 - Date.now() % 60000 + 50); };

  put(await next());   // without any picture: the time alone on black, moving from corner to corner

  return {
    /** The game in the picture, or null when confirm has nothing to open. */
    game: () => cur.id,
    show() {
      document.body.append(el);
      void el.offsetWidth;
      el.classList.add('shown');
      timer = setTimeout(() => { root.classList.add('idling'); queue(); }, COVER_MS);
      tick();
    },
    leave() {
      gone = true;
      clearTimeout(timer); clearTimeout(clockTimer);
      root.classList.remove('idling');
      el.classList.remove('shown');
      setTimeout(() => el.remove(), LEAVE_MS + 40);
    },
  };
}
