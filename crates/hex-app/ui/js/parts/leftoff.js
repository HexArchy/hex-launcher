// "Where you left off": what the player left behind in a game not played for three weeks. The first section of the game's second screen
// (views/details.js), made only of what is on this computer. With fewer than two of the four things there is no section.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { fmtDur } from '../util.js';
import { dayOf } from '../trophies.js';

const SHOTS = 3;
const TROPHIES = 2;

/** What there is to show, or null. `own` = answers of game_sessions, game_note, media_game and get_trophies; a missing one counts as nothing. Clips stay in "My screenshots". */
export function leftParts(own, isClip = () => false) {
  const session = ((own.sess && own.sess.sessions) || []).find((s) => s.secs >= 60) || null;
  const note = (own.note || '').trim();
  const shots = ((own.shots && own.shots.items) || []).filter((x) => !isClip(x.path)).slice(0, SHOTS);
  const trophies = ((own.tro && own.tro.items) || []).filter((x) => x.unlocked && x.at).sort((a, b) => b.at - a.at).slice(0, TROPHIES);
  return [session, note, shots.length, trophies.length].filter(Boolean).length < 2 ? null : { session, note, shots, trophies };
}

export const sessionLine = (s) => h('p', { class: 'lo-last' }, t('left.last', { date: dayOf(s.start, 'short'), d: fmtDur(s.secs) }));
/** The note as a card; `card` builds the page's own kind of card. */
export const noteCard = (note, card) => card('pfact lo-note', h('span', { class: 'pfl' }, t('my.note')), h('b', { class: 'pfv' }, note));

/** How many posts are newer than the last start, and which one the player had last: `here` is null when it is older than all of them or nothing is new. */
export function sinceLast(posts, lastPlayed) {
  const n = lastPlayed ? posts.filter((p) => p.at > lastPlayed).length : 0;
  return { n, here: n && n < posts.length ? n : null };
}
