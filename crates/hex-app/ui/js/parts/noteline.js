// The user's note on the game page: one quiet line under the facts, one press to write or change it. After a longer break it also says when
// and how long the last session was, so the line answers "where was I?". Nothing ever asks for a note by itself.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { askNote } from '../usernote.js';
import { fmtDur } from '../util.js';
import { dateText } from './priceline.js';

const AWAY_SECS = 21 * 86400;
export const isAway = (g, now = Date.now() / 1000) => !!g.lastPlayed && now - g.lastPlayed >= AWAY_SECS;

/** `show(line, on)`: the page shows or hides one of its lines. */
export function createNoteLine(show) {
  let game = null, text = null, last = null;   // text: null until it is known
  const line = h('button', { class: 'ptro pnl ringable', type: 'button', hidden: true, onclick: () => edit() });

  function paint() {
    if (!game || text == null) { show(line, false); return; }
    show(line, !!text || !!game.lastPlayed || game.playtimeSecs > 0);   // nothing to note about a game that was never started
    const one = text.replace(/\s+/g, ' ');
    line.replaceChildren(...(one ? [h('span', { class: 'pnl-k' }, t('my.note')), h('b', null, one)] : [h('b', { class: 'new' }, t('my.noteNew'))]),
      ...(last ? [h('span', { class: 'pnl-l' }, t('my.lastTime', { d: dateText(last.start), h: fmtDur(last.secs) }))] : []));
  }

  async function edit() {
    const g = game;
    if (!g || text == null) return;
    const now = await askNote(g, text);
    if (now != null && game && game.id === g.id) { text = now; paint(); }
  }

  /** Reads the note again each time: another PC or the "Manage game" screen may have changed it. */
  function fill(g) {
    if (!game || game.id !== g.id) { text = last = null; show(line, false); }
    game = g;
    if (g.addon) { text = null; return; }
    const mine = () => game && game.id === g.id;
    api.gameNote(g.id).then((s) => { if (mine()) { text = s || ''; paint(); } }).catch((e) => console.error('note', e));
    if (!isAway(g)) { last = null; return; }
    api.gameSessions(g.id).then((r) => { if (mine()) { last = (r && r.sessions || []).find((s) => s.secs >= 60) || null; paint(); } }).catch(() => {});
  }
  return { el: line, fill, edit };
}
