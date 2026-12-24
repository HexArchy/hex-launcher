// Everyday words of "pt-BR" for the search (js/searchfind.js). Empty means: only the names on the screen, Russian and English words find.
// What each part is for and how it is written: ru.js. What is still to be filled: node tools/search-words.mjs pt-BR
export default {
  /** Each line: words that mean the same, "_" joins an expression: 'delete remove get_rid'. */
  same: [],
  /** Words that say nothing about what is meant: how, where, my, please. */
  filler: '',
  /** Said in a sentence, hardly ever in the title of a game: I, my, how, why. */
  talk: '',
  /** The words for game, play, program: alone they lead nowhere. */
  weak: '',
  /** Endings to cut off, the longest first; nothing for a language without them. */
  endings: '',
  /** Name of a row (the keys of js/searchwords.js) -> what people call it. */
  places: {},
};
