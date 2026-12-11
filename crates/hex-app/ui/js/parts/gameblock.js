// Logo (or big title), Play button and "..." button for one game. Used by Home and by the game page.
import { h, ico, reducedMotion } from '../dom.js';
import { imgUrl } from '../ipc.js';
import { state } from '../state.js';

export function playLabel(game) {
  const r = state.running[game.id];
  if (r === 'launching') return 'Запускаю...';
  if (r === 'running') return 'В игре';
  return game.installed ? 'Играть' : 'Установить';
}

export function createGameBlock({ onPlay, onMore }) {
  const art = h('div', { class: 'gart' });
  const play = h('button', { class: 'play ringable', type: 'button', onclick: () => cur && onPlay(cur.id) });
  const more = h('button', { class: 'more ringable', type: 'button', 'aria-label': 'Ещё', onclick: () => cur && onMore(cur, more) }, ico('dots'));
  const el = h('div', { class: 'gblock' }, art, h('div', { class: 'gactions' }, play, more));
  let cur = null;

  function title() { return h('div', { class: 'gtitle' }, cur.title); }

  function update(game) {
    const changed = !cur || !game || cur.id !== game.id;
    const logoChanged = !cur || !game || cur.logo !== game.logo;
    cur = game;
    if (!game) return;
    if (logoChanged || changed) {
      art.textContent = '';
      const src = imgUrl(game.logo);
      if (src) {
        const img = h('img', { alt: game.title, draggable: 'false', decoding: 'async' });
        img.addEventListener('error', () => { art.textContent = ''; art.append(title()); }, { once: true });
        img.src = src;
        art.append(img);
      } else art.append(title());
    }
    const label = playLabel(game);
    if (play.textContent !== label) play.textContent = label;
    play.setAttribute('aria-disabled', state.running[game.id] ? 'true' : 'false');
    if (changed && !reducedMotion()) art.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: 'ease-out' });
  }
  return { el, update, play, more, buttons: [play, more] };
}
