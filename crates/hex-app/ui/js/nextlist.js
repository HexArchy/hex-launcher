// What is in "Play next", in its order (changing it: playnext.js).
import { state } from './state.js';

export const isNext = (g) => !!g && g.playNext != null;
export const nextGames = (games = state.games) => games.filter((g) => isNext(g) && !g.hidden).sort((a, b) => a.playNext - b.playNext || (a.id < b.id ? -1 : 1));
