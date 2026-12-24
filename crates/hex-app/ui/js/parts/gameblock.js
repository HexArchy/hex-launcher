// Logo (or big title), Play button and "..." button for one game. Used by Home and by the game page.
import { h, ico, enter } from '../dom.js';
import { unitPx } from '../scale.js';
import { state, isAway } from '../state.js';
import { t } from '../i18n.js';
import { logoInfo } from './art.js';
import { launchPhase, isQuitting } from '../actions.js';
import { downloadOf, downloadLabel, launcherOf, updateNow, updateLabel } from '../downloads.js';
import { sourceShort } from '../util.js';
import { promptOfGame } from '../prompts.js';
import { canReturn } from '../gamereturn.js';

export function playLabel(game) {
  if (promptOfGame(game.id)) return t('pr.play');
  const r = state.running[game.id];
  if (r === 'launching') {
    const ph = launchPhase(game.id);
    if (ph === 'stuck') return t('play.stuck');
    if (ph === 'wait' && !['custom', 'thirdparty', 'hydra', 'emulators'].includes(game.source)) return t('play.waitFor', { app: sourceShort(game.source) });
    return t('play.launching');
  }
  if (r && isQuitting(game.id)) return t('play.quitting');
  if (r === 'running') return t(canReturn(game.id) ? 'play.back' : 'play.running');
  if (isAway(game)) return t('emu.away');
  const setup = launcherOf(game);
  if (setup) return setup.label;
  const upd = updateNow(game);
  if (upd) return updateLabel(upd);
  if (game.installed) return t('play.play');
  const d = downloadOf(game);
  return d ? downloadLabel(d) : t('play.install');
}

const LOGO_MAX_W = 480, LOGO_MAX_H = 220;   // design px at 2560x1440

export function createGameBlock({ onPlay, onMore }) {
  const art = h('div', { class: 'gart' });
  const play = h('button', { class: 'play ringable', type: 'button', onclick: () => cur && onPlay(cur.id) });
  const more = h('button', { class: 'more ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => cur && onMore(cur, more) }, ico('dots'));
  const actions = h('div', { class: 'gactions' }, play, more);
  const el = h('div', { class: 'gblock' }, art, actions);
  let cur = null, token = 0, shownKey = '';

  const titleEl = (g) => h('div', { class: 'gtitle' }, g.title);

  /** Logo at most 480x220 design px, never above its native pixels, cropped to its visible bounds; a missing or tiny one becomes a typographic title. */
  async function paintArt(game) {
    const key = `${game.id}|${game.title}|${game.logo}|${innerWidth}x${innerHeight}`;
    if (key === shownKey) return;
    shownKey = key;
    const my = ++token;
    if (!game.logo) { art.replaceChildren(titleEl(game)); return; }
    const info = await logoInfo(game.logo);
    if (my !== token) return;
    if (!info) { art.replaceChildren(titleEl(game)); return; }
    const u = unitPx(), dpr = window.devicePixelRatio || 1;
    const maxW = LOGO_MAX_W * u, maxH = LOGO_MAX_H * u;
    const b = info.box;
    const bw = b.w / dpr, bh = b.h / dpr;
    const scale = Math.min(1, maxW / bw, maxH / bh);
    const dw = bw * scale, dh = bh * scale;
    const tooSmall = scale >= 1 && dw < maxW * 0.42 && dh < maxH * 0.55;
    if (tooSmall || b.w < 80 || b.h < 30) { art.replaceChildren(titleEl(game)); return; }
    const img = h('img', { alt: game.title, draggable: 'false', src: info.src });
    const s = scale / dpr;
    Object.assign(img.style, { width: `${info.nw * s}px`, height: `${info.nh * s}px`, marginLeft: `${-b.x * s}px`, marginTop: `${-b.y * s}px` });
    const box = h('div', { class: 'logo' }, img);
    Object.assign(box.style, { width: `${dw}px`, height: `${dh}px` });
    art.replaceChildren(box);
  }

  function update(game, { animate = false } = {}) {
    if (!game) { cur = null; return; }
    const changed = !cur || cur.id !== game.id;
    cur = game;
    if (changed) { shownKey = ''; art.replaceChildren(); }
    paintArt(game);
    const label = playLabel(game);
    const ph = launchPhase(game.id);
    const asks = !!promptOfGame(game.id);
    const quits = !!state.running[game.id] && isQuitting(game.id);
    const busy = !asks && (quits || state.running[game.id] === 'launching' && ph !== 'stuck');
    if (play.textContent !== label || play.classList.contains('busy') !== busy) {
      play.replaceChildren(...(busy ? [h('i', { class: 'pspin', 'aria-hidden': 'true' })] : []), h('span', { class: 'plbl' }, label));
    }
    play.classList.toggle('busy', busy);
    play.classList.toggle('stuck', ph === 'stuck');
    // the stuck state stays pressable: it opens the help menu
    play.setAttribute('aria-disabled', !asks && state.running[game.id] && state.running[game.id] !== 'closing' && ph !== 'stuck' && (quits || !canReturn(game.id)) ? 'true' : 'false');
    if (changed && animate) enter([art, actions], 0);
  }
  window.addEventListener('resize', () => { shownKey = ''; cur && paintArt(cur); });
  return { el, update, play, more, buttons: [play, more], actions, art };
}
