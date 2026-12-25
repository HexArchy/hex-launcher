// Search among the games of the library, for the screens that ask for it: the index comes with them, not with the start.
import { state, shown, cmpRecent } from './state.js';
import { searchTitles, warmTitles } from './searchindex.js';

export const warmSearch = () => warmTitles(state.games);
let games = null, of = null, by = null;
/** The games that can be found; the same array for as long as neither the library nor the settings change. */
function findable() {
  if (of !== state.games || by !== state.settings) { of = state.games; by = state.settings; games = state.games.filter(shown); }
  return games;
}
export const searchGames = (query, sureOnly) => searchTitles(query, findable(), cmpRecent, sureOnly);
