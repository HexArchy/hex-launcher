// Logo (or big title), Play button and "..." button for one game. Used by Home and by the game page.
import { h, ico, enter } from '../dom.js';
import { unitPx } from '../scale.js';
import { state, isAway } from '../state.js';
import { t } from '../i18n.js';
import { logoInfo, CORS } from './art.js';
import { launchPhase, waitText, isQuitting, pressOf } from '../actions.js';
import { downloadOf, downloadLabel, launcherOf, updateNow, updateLabel } from '../downloads.js';
import { promptOfGame } from '../prompts.js';
import { canReturn } from '../gamereturn.js';

export function playLabel(game) {
  if (promptOfGame(game.id)) return t('pr.play');
  const r = state.running[game.id];
  if (isQuitting(game.id)) return t('play.closing');
  if (r === 'launching') {
    return launchPhase(game.id) === 'stuck' ? t('play.stuck') : waitText(game);
  }
  if (r === 'running') return t(canReturn(game.id) ? 'play.back' : 'play.running');
  if (pressOf(game.id) === 'word') return t('play.launching');
  if (isAway(game)) return t('emu.away');
  const setup = launcherOf(game);
  if (setup) return setup.label;
  const upd = updateNow(game);
  if (upd) return updateLabel(upd);
  if (game.installed) return t('play.play');
  const d = downloadOf(game);
  return d ? downloadLabel(d) : t('play.install');
}

/** The main button does nothing right now: the press is being looked at, the game closes, or it runs where Hex cannot lead back to it. */
export function isDeaf(game) {
  if (promptOfGame(game.id)) return false;
  const r = state.running[game.id];
  if (!r || r === 'closing') return !!pressOf(game.id);
  // a start that takes long stays pressable: the button opens the help menu
  return isQuitting(game.id) || (!['wait', 'stuck'].includes(launchPhase(game.id)) && !canReturn(game.id));
}

/** What "yes" does with a game, for the hint bar: a word of its own, never the live text of the button. Null when it does nothing. */
export function startHint(game) {
  if (isDeaf(game)) return null;
  const r = state.running[game.id];
  if (r === 'running' && !promptOfGame(game.id)) return 'play.back';
  if (promptOfGame(game.id) || r === 'launching' || isAway(game) || launcherOf(game) || updateNow(game)) return 'hint.select';   // a question, a menu or the way to its download
  return game.installed ? 'play.play' : downloadOf(game) ? 'hint.select' : 'play.install';
}

const LOGO_MAX_W = 480, LOGO_MAX_H = 220;   // design px at 2560x1440

/** `onTitle(yes)`: whether the name stands here as text, told once it is known (a logo is looked at first). */
export function createGameBlock({ onPlay, onMore, onTitle = () => {} }) {
  const art = h('div', { class: 'gart' });
  const play = h('button', { class: 'play ringable', type: 'button', onclick: () => cur && onPlay(cur.id) });
  const more = h('button', { class: 'more ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => cur && onMore(cur, more) }, ico('dots'));
  const actions = h('div', { class: 'gactions' }, play, more);
  const el = h('div', { class: 'gblock' }, art, actions);
  let cur = null, token = 0, shownKey = '';

  const showTitle = (g) => { art.replaceChildren(h('div', { class: 'gtitle' }, g.title)); onTitle(true); };

  /** Logo at most 480x220 design px, never above its native pixels, cropped to its visible bounds; a missing or tiny one becomes a typographic title. */
  async function paintArt(game) {
    const key = `${game.id}|${game.title}|${game.logo}|${innerWidth}x${innerHeight}`;
    if (key === shownKey) return;
    shownKey = key;
    const my = ++token;
    if (!game.logo) { showTitle(game); return; }
    const info = await logoInfo(game.logo);
    if (my !== token) return;
    if (!info) { showTitle(game); return; }
    const u = unitPx(), dpr = window.devicePixelRatio || 1;
    const maxW = LOGO_MAX_W * u, maxH = LOGO_MAX_H * u;
    const b = info.box;
    const bw = b.w / dpr, bh = b.h / dpr;
    const scale = Math.min(1, maxW / bw, maxH / bh);
    const dw = bw * scale, dh = bh * scale;
    const tooSmall = scale >= 1 && dw < maxW * 0.42 && dh < maxH * 0.55;
    if (tooSmall || b.w < 80 || b.h < 30) { showTitle(game); return; }
    const img = h('img', { alt: game.title, draggable: 'false', crossorigin: CORS ? 'anonymous' : null, src: info.src });   // as logoInfo asked for it: one picture, not two
    const s = scale / dpr;
    Object.assign(img.style, { width: `${info.nw * s}px`, height: `${info.nh * s}px`, marginLeft: `${-b.x * s}px`, marginTop: `${-b.y * s}px` });
    if (b.dark) img.style.filter = 'invert(1) hue-rotate(180deg)';   // black turns white, a red sign stays red
    const box = h('div', { class: 'logo' }, img);
    Object.assign(box.style, { width: `${dw}px`, height: `${dh}px` });
    art.replaceChildren(box);
    onTitle(false);
  }

  function update(game, { animate = false } = {}) {
    if (!game) { cur = null; return; }
    const changed = !cur || cur.id !== game.id;
    cur = game;
    play.dataset.id = game.id;
    if (changed) { shownKey = ''; art.replaceChildren(); onTitle(false); }
    paintArt(game);
    const label = playLabel(game);
    const ph = launchPhase(game.id);
    const asks = !!promptOfGame(game.id);
    const quits = isQuitting(game.id);
    const r = state.running[game.id], pressed = !asks && (!r || r === 'closing') ? pressOf(game.id) : '';
    const busy = !asks && (quits || pressed === 'word' || (state.running[game.id] === 'launching' && ph !== 'stuck'));
    if (play.textContent !== label || play.classList.contains('busy') !== busy) {
      play.replaceChildren(...(busy ? [h('i', { class: 'pspin', 'aria-hidden': 'true' })] : []), h('span', { class: 'plbl' }, label));
    }
    play.classList.toggle('busy', busy);
    play.classList.toggle('lit', pressed === 'lit');
    play.classList.toggle('stuck', ph === 'stuck' && !quits);
    play.setAttribute('aria-disabled', String(isDeaf(game)));
    if (changed && animate) enter([art, actions], 0);
  }
  window.addEventListener('resize', () => { shownKey = ''; cur && paintArt(cur); });
  return { el, update, play, more, buttons: [play, more], actions, art };
}
