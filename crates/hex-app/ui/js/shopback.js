// Bought or claimed on a store's site: when Hex is looked at again, that store's account is read once, without a word, and the game is there.
// A store is asked at most once in two minutes, only when it is signed in, and only after one of its pages was opened from Hex.
const GAP = 2 * 60000, KEEP = 30 * 60000;
const PAGES = [
  ['steam', /^https:\/\/store\.steampowered\.com\/(app|sub|bundle)\//i],
  ['epic', /^https:\/\/store\.epicgames\.com\/([\w-]+\/)?(p|product|bundles|free-games)(\/|$)/i],
  ['gog', /^https:\/\/www\.gog\.com\/([a-z]{2}\/)?game\//i],
];

/** The store whose page this is, `null` for news, sellers of keys and everything else. */
export const storeOfPage = (url) => (PAGES.find(([, re]) => re.test(url || '')) || [null])[0];

/** `ready(source)`: something when it is signed in and not in trouble. `sync(source, ready)`: answers true when the account has other games than before. `found(source)`: tell the screens. */
export function watchStores({ ready, sync, found, seen = () => true, now = Date.now, later = setTimeout }) {
  const open = new Map(), asked = new Map(), timers = new Set();
  const arm = (source, ms) => {
    if (timers.has(source)) return;
    timers.add(source);
    later(() => { timers.delete(source); if (seen()) look(source); }, ms);   // out of sight: the return asks
  };
  async function look(source) {
    const w = open.get(source);
    if (!w) return;
    if (now() - w.at > KEEP) { open.delete(source); return; }
    const left = asked.has(source) ? asked.get(source) + GAP - now() : 0;
    if (left > 0) { arm(source, left); return; }
    asked.set(source, now());
    const first = !w.tries++;
    let fresh = false;
    try {
      const is = await ready(source);
      if (!is) { open.delete(source); asked.delete(source); return; }
      fresh = await sync(source, is);
    } catch (e) { console.warn(e); }
    if (open.get(source) !== w) return;   // another page was opened meanwhile
    if (fresh) { open.delete(source); found(source); }
    else if (first) arm(source, GAP);   // a store may need a moment to write the purchase down
  }
  return {
    opened(url) { const s = storeOfPage(url); if (s) open.set(s, { at: now(), tries: 0 }); },
    back: () => Promise.all([...open.keys()].map(look)),
  };
}
