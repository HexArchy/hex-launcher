// "Похоже на то, во что вы играли": a catalogue query on the store genres of the most played games. No account, no key:
// the genres come from Steam appdetails that are already cached (libfilter.loadGenres), the games from the public catalogue query.
import { state, set } from './state.js';
import { openGrid, defaultQuery } from './catalog.js';
import { api } from './ipc.js';

/** Steam store genre id (appdetails) -> catalogue tag id (IStoreService/GetTagList). */
const GENRE_TAG = { 1: 19, 2: 9, 3: 122, 9: 699, 18: 701, 25: 21, 28: 599, 29: 128 };

/** Up to two tag ids, ranked by the playtime of the 15 most played games that have genre data. [] = nothing to go on yet. */
export function recommendedTags() {
  const score = new Map();
  const top = state.games.filter((g) => g.playtimeSecs > 0 && state.genres[g.id]).sort((a, b) => b.playtimeSecs - a.playtimeSecs).slice(0, 15);
  for (const g of top) {
    for (const x of state.genres[g.id]) {
      const tag = GENRE_TAG[x.id];
      if (tag) score.set(tag, (score.get(tag) || 0) + g.playtimeSecs);
    }
  }
  return [...score].sort((a, b) => b[1] - a[1]).slice(0, 2).map((x) => x[0]);
}

/** Open the store catalogue on those tags, without games the user already owns. */
export function openRecommendations() {
  const tags = recommendedTags();
  if (!tags.length) return;
  set({ storeTab: 'catalog', screen: 'store' });
  openGrid({ tags, hideOwned: true });
}

// ---- the Home row: a handful of catalogue games on those tags (asked once per tag set, only while the row is on)
let recsKey = '', recsList = [], recsFailAt = 0;
export const recsItems = () => recsList;

/** Ask the catalogue for the Home row (no key, no account). Quiet on failure: the row just does not appear. */
export async function loadRecs() {
  const tags = recommendedTags();
  const key = tags.join(',');
  if (!tags.length || key === recsKey || Date.now() - recsFailAt < 60000) return;   // after an empty / failed answer: a minute's pause, not a loop
  recsKey = key;
  try {
    const p = await api.shopCatalog({ ...defaultQuery(), tags, hideOwned: true, start: 0 });
    if (recsKey !== key) return;
    const had = recsList.length;
    recsList = p && !p.offline ? (p.items || []).slice(0, 16) : [];
    if (!recsList.length) { recsKey = ''; recsFailAt = Date.now(); if (!had) return; }   // try again later; nothing to repaint
  } catch (e) { console.error(e); recsKey = ''; recsFailAt = Date.now(); if (!recsList.length) return; recsList = []; }
  set({ recsVer: state.recsVer + 1 });
}
