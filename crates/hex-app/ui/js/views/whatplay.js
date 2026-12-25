// "What to play" (overlay). With games in "Play next" that list is the first page (playnext.js) and two tabs stand in the title line; without
// them there is only this: three games you own with one plain reason each, Play and "another one". Two answers narrow it:
// how much time there is, and whether to go on with something or start something new. The picking is in the backend (hex-store/src/suggest.rs).
import { h, ico, enter } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { state, set, subscribe, gameById, screenFromOverlay, backFromMenu } from '../state.js';
import { t, steamLang, locale, midSentence } from '../i18n.js';
import { play, install } from '../actions.js';
import { openMenu } from '../parts/menu.js';
import { emptyState } from '../parts/empty.js';
import { childEmpty, childHasNone } from '../family.js';
import { fillFace, heroSrc, devW, analyze, brightness, CORS } from '../parts/art.js';
import { fmtDur, fmtLastPlayed } from '../util.js';
import { columns } from '../scale.js';
import { nextGames } from '../playnext.js';
import { undoLast } from '../undo.js';
import { onNetworkBack } from '../offline.js';
import { toast } from '../parts/toast.js';
import { createNextPage } from './playnext.js';

/** Cards in a row, as wide as in css/whatplay.css: three on a 16:9 screen, more on a wider one. The backend picks eight. */
const shownMax = () => Math.min(8, columns(720, 60));
const TIMES = [null, 30, 60, 120, 240], MODES = ['any', 'continue', 'new', 'together'];

let from = null;   // 'settings' when opened from the menu
export const openWhatPlay = (origin = null) => { from = origin === 'settings' ? origin : null; set({ overlay: 'whatplay' }); };

const about = (hours) => (hours < 1 ? t('fmt.min', { n: 30 }) : t('fmt.h', { h: Math.round(hours).toLocaleString(locale()) }));

/** One plain sentence for a pick. `works`: there is no network, and the game should not need one. */
function why(p, works) {
  const r = p.reason;
  const text = {
    left: () => t('wp.why.left', { h: about(r.hours) }),
    usual: () => t('wp.why.usual', { n: r.minutes >= 60 ? fmtDur(Math.round(r.minutes / 10) * 600) : t('fmt.min', { n: Math.max(5, Math.round(r.minutes / 5) * 5) }) }),
    lastPlayed: () => t('wp.why.last', { when: midSentence(fmtLastPlayed(r.at)) }),
    played: () => t(r.viaHex ? 'wp.why.playedHex' : 'wp.why.played', { h: fmtDur(r.secs) }),
    playing: () => t('wp.why.playing'),
    story: () => t('wp.why.story', { h: about(r.hours) }),
    planned: () => t('wp.why.planned'),
    added: () => t('wp.why.added'),
    together: () => t('wp.why.with.' + r.with),
    likeGame: () => t('wp.why.like', { g: r.genre, t: r.title }),
    neverStarted: () => t(!r.sure ? 'wp.why.neverHex' : p.installed ? 'wp.why.neverInst' : 'wp.why.never'),
  }[r.kind];
  const s = text ? text() : '';
  return p.installed ? [s, works ? t('off.works') : ''].filter(Boolean).join(' · ') : s + ' · ' + t('wp.notInstalled');
}

export function mountWhatPlay(root) {
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const bg = h('div', { class: 'wp-bg', 'aria-hidden': 'true' });
  const title = h('h1', { class: 'st-title' });
  const tabEls = ['next', 'picks'].map((id, i) => h('button', { class: 'wp-tab ringable', type: 'button', role: 'tab', onclick: () => { zone = 'tab'; openTab(id); k = i; paint(); } }, t(i ? 'wp.title' : 'nx.title')));
  const tabs = h('div', { class: 'wp-tabs', role: 'tablist', hidden: true }, tabEls);
  const asks = h('div', { class: 'wp-asks' });
  const row = h('div', { class: 'wp-row' });
  root.append(bg, h('i', { class: 'wp-scrim' }), back, title, tabs, asks, row);

  let data = null, failed = false, seq = 0;
  let shown = [];                        // the picks on screen
  const gone = new Set();                // turned down since the screen was opened
  let tab = 'picks';                     // next | picks
  let zone = 'card', k = 0, b = 0;       // zone: tab | ask | card | btn (Play / another one) | empty
  let askEls = [], cards = [], emptyBtn = null, bgSrc = null;

  const next = createNextPage({ start: (id) => start({ id }), changed: () => { if (tab === 'next') { mark(); backdrop(next.game); } }, on: () => state.overlay === 'whatplay' && tab === 'next' });
  root.append(next.el);
  const two = () => nextGames().length > 0;

  /** What the page is, for the styles and the hint bar. */
  function mark() {
    const has = two();
    root.classList.toggle('next', tab === 'next');
    root.classList.toggle('two', has);
    root.classList.toggle('moving', next.moving);
    title.textContent = t(tab === 'next' ? 'nx.title' : 'wp.title'); title.classList.toggle('sr-only', has); tabs.hidden = !has;
    asks.hidden = row.hidden = tab === 'next'; next.el.hidden = tab !== 'next';
    tabEls.forEach((e, i) => { const on = (i === 0) === (tab === 'next'); e.classList.toggle('active', on); e.setAttribute('aria-selected', String(on)); e.classList.toggle('is-focus', zone === 'tab' && on); });
  }
  function openTab(id) {
    if (tab === id || (id === 'next' && !two())) return;
    tab = id;
    if (zone !== 'tab') { zone = 'card'; k = b = 0; }
    if (id === 'next') { next.render(); next.focus(zone !== 'tab'); } else if (!data && !failed) { render(); load(); } else render(true);
    mark();
  }

  const leave = () => set(from ? { overlay: from, settingsPage: 'whatplay' } : { overlay: null });
  const usable = (p) => { const g = gameById(p.id); return !!g && !g.hidden && !gone.has(p.id); };

  async function load(ask = null) {
    const my = ++seq;
    failed = false;
    let d = null;
    try { d = await api.suggestGames(ask, steamLang()); } catch (e) { console.error(e); failed = true; }
    if (my !== seq || state.overlay !== 'whatplay') return;
    data = d;
    shown = d ? d.picks.filter(usable).slice(0, shownMax()) : [];
    if (zone === 'ask' || zone === 'tab') paint.cur = 0; else { zone = 'card'; k = b = 0; }   // an answered question keeps the mark
    if (tab === 'picks') render(true);
  }

  function choose(patch) {
    const ask = { minutes: data ? data.minutes : null, mode: data ? data.mode : 'any', ...patch };
    if (data) { data.minutes = ask.minutes; data.mode = ask.mode; paintAsks(); }
    load(ask);
  }

  function askMenu(i, el) {
    const list = i === 0
      ? TIMES.map((m) => ({ label: t('wp.time.' + (m || 'any')), check: data.minutes === m, run: () => choose({ minutes: m }) }))
      : [...MODES.filter((m) => m !== 'together' || data.together).map((m) => ({ label: t('wp.mode.' + m), check: data.mode === m, run: () => choose({ mode: m }) })),
        ...(data.learned ? [{ label: t('wp.forget'), sep: true, run: () => forget().then(() => toast(t('wp.forgot'))) }] : [])];
    openMenu(el, list);
  }

  function start(p) {
    const g = gameById(p.id);
    if (!g) return;
    if (!g.installed) { install(g.id); return; }
    set({ overlay: null, screen: 'home', focusId: g.id, lastGameId: g.id });   // the launch screen grows out of the game's own backdrop
    play(g.id);
  }

  /** Swaps one card for the next best game at once; the backend remembers the refusal for a few days. */
  async function another(i) {
    const p = shown[i];
    if (!p) return;
    gone.add(p.id);
    const next = spare();
    if (next) shown[i] = next; else shown.splice(i, 1);
    k = Math.max(0, Math.min(i, shown.length - 1));
    render();
    if (next && cards[k]) enter([cards[k].el], 0);
    const my = seq;
    try {
      await api.suggestRefuse(p.id);
      const d = await api.suggestGames(null, steamLang());
      if (my !== seq || state.overlay !== 'whatplay') return;
      data = d;   // more games to swap in; the cards on screen stay
      if (shown.length < shownMax() && (fill() || !shown.length)) render(); else paint();
    } catch (e) { console.error(e); }
  }

  /** A game to swap in: it fits and has no card yet. */
  const spare = () => data.picks.find((x) => usable(x) && !shown.some((s) => s.id === x.id));   // by id: every refusal fetches the list again

  /** Puts more games beside those on the screen while there is room; how many came. */
  function fill() {
    const more = data.picks.filter((x) => usable(x) && !shown.some((s) => s.id === x.id)).slice(0, Math.max(0, shownMax() - shown.length));
    shown.push(...more);
    return more.length;
  }

  async function forget() {
    try { await api.suggestReset(); } catch (e) { console.error(e); }
    gone.clear();
    await load();
  }

  // ---- pieces
  /** `hide`: nothing is narrowed and nothing is there, so there is nothing to ask. */
  function paintAsks(hide = false) {
    const mk = (i, label, value) => {
      const el = h('button', { class: 'wp-ask', type: 'button', 'aria-haspopup': 'menu', onclick: () => { zone = 'ask'; k = i; paint(); askMenu(i, el); } }, h('span', null, label), h('b', null, value), ico('chevron'));
      return el;
    };
    askEls = data && data.library && !hide ? [mk(0, t('wp.time'), t('wp.time.' + (TIMES.includes(data.minutes) && data.minutes || 'any'))), mk(1, t('wp.mode'), t('wp.mode.' + data.mode))] : [];
    asks.replaceChildren(...askEls);
  }

  function card(p, i) {
    const g = gameById(p.id), text = why(p, !!data.offline && data.offline.includes(p.id));
    const face = h('span', { class: 'face' });
    const art = h('button', { class: 'wp-art', type: 'button', dataset: { id: p.id }, 'aria-label': `${g.title}. ${text}`, onclick: () => start(p) }, face, h('span', { class: 'wp-ring' }));
    fillFace(face, g, { lazy: false, wide: true });
    const go = h('button', { class: 'play ringable', type: 'button', dataset: { id: p.id }, onclick: () => start(p) }, h('span', { class: 'plbl' }, t(g.installed ? 'play.play' : 'play.install')));
    const no = h('button', { class: 'wp-no ringable', type: 'button', onclick: () => another(shown.indexOf(p)) });   // paint() names it
    const el = h('div', { class: 'wp-card' }, art, h('div', { class: 'wp-t' }, g.title), h('div', { class: 'wp-w' }, text), h('div', { class: 'wp-btns' }, go, no));
    el.addEventListener('pointerenter', () => { if (state.input !== 'mouse') return; zone = 'card'; k = i; paint(); });
    return { el, art, btns: [go, no], game: g };
  }

  /** Why there is nothing to show, with the one thing to do about it. */
  function empty() {
    const library = () => screenFromOverlay({ screen: 'library' }, null);
    if (failed) return [t('wp.fail'), t('cat.retry'), () => load()];
    if (!data.library) return [t('wp.noLibrary'), t('fs.library'), library];
    if (data.refused || gone.size) return [t('wp.allRefused'), t('wp.showAgain'), forget];
    if (data.offline) return [t('wp.none.offline'), ...(data.mode !== 'any' ? [t('wp.showAny'), () => choose({ mode: 'any' })] : [t('fs.library'), library])];
    if (data.mode !== 'any') return [t('wp.none.' + data.mode), t('wp.showAny'), () => choose({ mode: 'any' })];
    return [t('wp.none.any'), t('fs.library'), library];
  }

  function render(animate = false) {
    paintAsks(!shown.length && !!data && !data.minutes && data.mode === 'any');
    if (zone === 'ask' && !askEls.length && data) { zone = 'card'; k = 0; }
    cards = shown.map(card);
    row.classList.toggle('full', cards.length >= shownMax());
    emptyBtn = null;
    if (cards.length) {
      row.replaceChildren(...cards.map((c) => c.el));
      if (zone === 'empty') zone = 'card';
    } else if (data || failed) {
      const [text, label, run] = empty();
      const e = emptyState(childHasNone() ? childEmpty() : { title: text, acts: [{ label, run }] });
      emptyBtn = e.btns[0];
      row.replaceChildren(e.el);
      if (zone !== 'ask' && zone !== 'tab') zone = 'empty';
    } else row.replaceChildren(emptyState({ title: t('store.loading'), wait: true }).el);
    paint();
    if (animate) enter(cards.map((c) => c.el), 0);
  }

  const TEXTS = { all: [0, 0, 1, 0.8, 160] };   // the texts stand all over the page; its scrim does the rest
  function backdrop(g) {
    const src = g ? heroSrc(g) || imgUrl(g.square || g.cover, devW()) : null;
    root.classList.toggle('plain', !src);
    if (src === bgSrc) return;
    bgSrc = src;
    const old = [...bg.children];
    if (src) {
      const img = h('img', { alt: '', draggable: 'false' });
      if (CORS) img.crossOrigin = 'anonymous';
      img.onload = () => {
        if (bgSrc !== src) { img.remove(); return; }
        const a = analyze(img, 'h:' + src), { all } = brightness(a && a.g, undefined, 1, TEXTS);
        root.classList.toggle('bright', all > 0);
        if (all) { const more = h('i', { class: 'wp-bright' }); more.style.setProperty('--all', all); bg.append(more); void more.offsetWidth; more.classList.add('in'); }   // comes and goes with its picture
        img.classList.add('in'); old.forEach((o) => o.classList.remove('in')); setTimeout(() => old.forEach((o) => o.remove()), 700);
      };
      img.onerror = () => img.remove();
      img.src = src;
      bg.append(img);
    } else { old.forEach((o) => o.remove()); root.classList.remove('bright'); }
  }

  function paint() {
    mark();
    if (tab === 'next') return;
    askEls.forEach((e, i) => e.classList.toggle('on', zone === 'ask' && i === k));
    const above = zone === 'ask' || zone === 'tab';
    if (!above) paint.cur = k;
    const last = !!cards.length && !spare();   // no other game: the button only puts this one off
    root.classList.toggle('last', last);
    cards.forEach((c) => { c.btns[1].textContent = t(last ? 'wp.putOff' : 'wp.another'); });
    const cur = Math.max(0, Math.min(cards.length - 1, above ? paint.cur || 0 : k));
    cards.forEach((c, i) => {
      c.el.classList.toggle('cur', i === cur);
      c.art.classList.toggle('focus', zone === 'card' && i === cur);
      c.btns.forEach((x, j) => x.classList.toggle('is-focus', zone === 'btn' && i === cur && j === b));
    });
    if (emptyBtn) emptyBtn.classList.toggle('is-focus', zone === 'empty');
    backdrop(cards[cur] && cards[cur].game);
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'whatplay';
      if (on === !root.hidden) return;
      root.hidden = !on;
      if (on && backFromMenu()) {   // the same games
        if (tab === 'next') next.render(); else { render(); if (!data) load(); }
        requestAnimationFrame(() => root.classList.add('shown'));
      } else if (on) {
        data = null; failed = false; shown = []; gone.clear(); zone = 'card'; k = 0; b = 0; paint.cur = 0;
        tab = two() ? 'next' : 'picks';
        next.reset();
        if (tab === 'next') next.render(); else { render(); load(); }
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { root.classList.remove('shown'); seq++; next.close(); }
    } else if ((keys.has('libVer') || keys.has('downloads')) && state.overlay === 'whatplay' && tab === 'next') {
      if (two()) next.render();
      else { zone = 'card'; openTab('picks'); }   // the last one was finished or removed
    } else if (keys.has('libVer') && state.overlay === 'whatplay' && data) {   // installed, hidden or marked done meanwhile
      const left = shown.filter(usable);
      left.forEach((p) => { p.installed = gameById(p.id).installed; });
      shown = left;
      if (zone !== 'ask' && zone !== 'tab') k = Math.max(0, Math.min(k, shown.length - 1));
      if (zone === 'tab' && !two()) { zone = 'card'; k = 0; }
      render();
    }
  });

  window.addEventListener('resize', () => {   // a window of another shape has room for another number
    if (state.overlay !== 'whatplay' || !data || tab !== 'picks') return;
    const n = shown.length;
    if (n > shownMax()) shown.length = shownMax();
    if (!fill() && shown.length === n) { row.classList.toggle('full', n >= shownMax()); return; }
    if (zone === 'card' || zone === 'btn') k = Math.min(k, shown.length - 1);
    render();
  });
  // the cards stay as they are; an empty screen looks again
  onNetworkBack(() => { if (state.overlay !== 'whatplay' || !data || !data.offline) return; if (!shown.length && !gone.size) load(); else { data.offline = null; if (tab === 'picks') render(); } });

  const go = (z, i) => { zone = z; k = i; paint(); return true; };
  return {
    here: () => !next.moving && {},
    command(cmd) {
      if (cmd === 'undo') { undoLast(); return true; }
      if (next.moving) return next.command(cmd);
      if (cmd === 'prevTab' || cmd === 'nextTab') { openTab(cmd === 'prevTab' ? 'next' : 'picks'); return true; }
      if (['back', 'filters'].includes(cmd)) { leave(); return true; }
      if (zone === 'tab') {
        if (cmd === 'left' || cmd === 'right') openTab(cmd === 'left' ? 'next' : 'picks');
        else if (cmd === 'down' || cmd === 'accept') { if (tab === 'next') { zone = 'card'; next.focus(true); mark(); } else go(cmd === 'down' && askEls.length ? 'ask' : cards.length ? 'card' : 'empty', 0); }
        return true;
      }
      if (tab === 'next') { if (!next.command(cmd)) { zone = 'tab'; next.focus(false); mark(); } return true; }
      const last = cards.length - 1;
      switch (cmd) {
        case 'left': if (zone === 'btn' && b > 0) { b = 0; paint(); } else if (zone === 'btn' && k > 0) { b = 1; go('btn', k - 1); } else if (zone !== 'btn' && k > 0) go(zone, k - 1); return true;
        case 'right': if (zone === 'btn' && b === 0) { b = 1; paint(); } else if (zone === 'btn' && k < last) { b = 0; go('btn', k + 1); } else if (zone !== 'btn' && k < (zone === 'ask' ? askEls.length - 1 : last)) go(zone, k + 1); return true;
        case 'up':
          if (zone === 'btn') return go('card', k);
          if (zone !== 'ask' && askEls.length) return go('ask', 0);
          if (two()) return go('tab', 1);
          return true;
        case 'down':
          if (zone === 'ask') return cards.length ? go('card', Math.min(last, paint.cur || 0)) : go('empty', 0);
          if (zone === 'card' && cards.length) { b = 0; return go('btn', k); }
          return true;
        case 'accept':
          if (zone === 'ask') askMenu(k, askEls[k]);
          else if (zone === 'empty') emptyBtn && emptyBtn.click();
          else if (shown[k]) { if (zone === 'btn' && b === 1) another(k); else start(shown[k]); }
          return true;
        case 'menu': if (zone === 'card' || zone === 'btn') another(k); return true;
        default: return true;
      }
    },
  };
}
