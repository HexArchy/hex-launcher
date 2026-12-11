// Cover faces: the game's cover, or a calm dark tile with the title when it is missing / fails to load.
import { h } from '../dom.js';
import { imgUrl } from '../ipc.js';

const placeholder = (title) => h('span', { class: 'ph' }, h('span', null, title));

/** Fill `face` with the cover of `game` (or the placeholder). */
export function fillFace(face, game, { lazy = true } = {}) {
  face.textContent = '';
  const src = game ? imgUrl(game.cover) : null;
  if (!src) { face.append(placeholder(game ? game.title : '')); return face; }
  const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: lazy ? 'lazy' : 'eager' });
  img.addEventListener('error', () => { face.textContent = ''; face.append(placeholder(game.title)); }, { once: true });
  img.addEventListener('load', () => img.classList.add('fade-in'), { once: true });
  img.src = src;
  face.append(img);
  return face;
}

export const faceEl = (game, cls = 'face') => fillFace(h('span', { class: cls }), game);
