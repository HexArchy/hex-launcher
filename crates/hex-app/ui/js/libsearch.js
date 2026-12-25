// Search among the games of the library, for the screens that ask for it: the index comes with them, not with the start.
import { state, shown, cmpRecent } from './state.js';
import { searchTitles, warmTitles } from './searchindex.js';

export const warmSearch = () => warmTitles(state.games);
export const searchGames = (query, sureOnly) => searchTitles(query, state.games.filter(shown), cmpRecent, sureOnly);
