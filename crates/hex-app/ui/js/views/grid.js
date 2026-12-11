// Portrait (2:3, like store covers) tile grid shared by Library and Search: hovered / focused tile scales 1.08 with the white ring and shows its name.
import { h, ico } from '../dom.js';
import { fillFace } from '../parts/art.js';
import { t } from '../i18n.js';

export const COLS = 8;

export function cellFor(game) {
  const face = h('span', { class: 'lface' });
  fillFace(face, game);
  face.append(h('span', { class: 'lring' }));
  if (!game.installed) face.append(h('span', { class: 'dl', title: t('lib.notInstalled') }, ico('download')));
  return h('button', { class: 'lcell' + (game.installed ? '' : ' ni'), type: 'button', tabindex: '-1', dataset: { id: game.id }, 'aria-label': game.title },
    face, h('span', { class: 'lname' }, game.title));
}

/** Render `games` into `grid`, reusing nothing (lists are small enough; images are lazy). */
export function renderGrid(grid, games) {
  const frag = document.createDocumentFragment();
  for (const g of games) frag.append(cellFor(g));
  grid.replaceChildren(frag);
}

export function setFocusCell(grid, id, scroll) {
  let target = null;
  for (const c of grid.children) {
    const on = c.dataset.id === id;
    c.classList.toggle('focus', on);
    if (on) target = c;
  }
  if (target && scroll) target.scrollIntoView({ block: 'nearest' });
  return target;
}
