// The title as the order by name takes it: a leading English article does not count, so "The Witcher 3" stands under W. No DOM here.
// Only for sorting and the letter jump: what is shown and what the search finds is the title as it is.
const ARTICLE = /^(?:the|an|a)\s+(?=[\p{L}\p{N}])/iu;
const MOST = 20000;
const keys = new Map();

export function sortTitle(title) {
  let k = keys.get(title);
  if (k === undefined) {
    if (keys.size >= MOST) keys.clear();
    keys.set(title, k = String(title).replace(ARTICLE, ''));
  }
  return k;
}
