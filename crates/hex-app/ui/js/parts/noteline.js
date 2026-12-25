// The user's note on the game page: one quiet line under the facts, there only when a note was written. View / F2 on the page or "Manage game"
// writes the first one.
import { h } from '../dom.js';
import { api, onPhone } from '../ipc.js';
import { t } from '../i18n.js';
import { askNote } from '../usernote.js';

const AWAY_SECS = 21 * 86400;
export const isAway = (g, now = Date.now() / 1000) => !!g.lastPlayed && now - g.lastPlayed >= AWAY_SECS;

/** `show(line, on)`: the page shows or hides one of its lines. */
export function createNoteLine(show) {
  let game = null, text = null;   // text: null until it is known
  const line = h('button', { class: 'ptro pnl ringable', type: 'button', hidden: true, onclick: () => edit() });

  function paint() {
    const one = (text || '').replace(/\s+/g, ' ');
    show(line, !!game && !!one);
    line.replaceChildren(h('span', { class: 'pnl-k' }, t('my.note')), h('b', null, one));
  }

  async function edit() {
    const g = game;
    if (!g || text == null) return;
    const now = await askNote(g, text);
    if (now != null && game && game.id === g.id) { text = now; paint(); }
  }

  /** Reads the note again each time: another PC or the "Manage game" screen may have changed it. Answers when it is known. */
  function fill(g) {
    if (!game || game.id !== g.id) { text = null; show(line, false); }
    game = g;
    if (g.addon) { text = null; paint(); return undefined; }
    const mine = () => game && game.id === g.id;
    return api.gameNote(g.id).then((s) => { if (mine()) { text = s || ''; paint(); } }).catch((e) => console.error('note', e));
  }
  onPhone('note', (id) => { if (game && game.id === id) fill(game); });
  return { el: line, fill, edit };
}
