// A panel in "Manage game" with the series and the engine of the game, from Wikidata.
// Why a panel and not `metadata`: an answer of `metadata.get` has fixed fields, and series and engine are not among them.

const API = 'https://www.wikidata.org/w/api.php?format=json&';
const SERIES = 'P179';
const ENGINE = 'P408';

const DAY = 24 * 60 * 60 * 1000;
const KEEP_FOUND = 30 * DAY;
const KEEP_MISSING = 3 * DAY;
const MAX_CACHED = 80; // all games lie in one storage value, which may have 32 KB
const PATIENCE = 4000; // Hex waits 5 s for an answer, a request alone may take 12 s

/** One request. Anything but a complete, good answer is an error, so that it is never cached as "not found". */
async function ask(params) {
  const answer = await hex.net.fetch(API + new URLSearchParams(params));
  if (!answer.ok || answer.truncated) throw new Error('Wikidata: status ' + answer.status + (answer.truncated ? ', cut' : ''));
  const data = answer.json();
  if (data.error) throw new Error('Wikidata: ' + data.error.code);
  return data;
}

const plain = (text) => text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** The Wikidata entries that may be this game, best first. */
async function search(game) {
  const [store, appId] = game.id.split(':');
  // A Steam number names exactly one game. Everything else is looked up by its title, among video games (Q7889).
  const query = store === 'steam' && /^\d+$/.test(appId)
    ? 'haswbstatement:P1733=' + appId
    : plain(game.title) + ' haswbstatement:P31=Q7889';
  const data = await ask({ action: 'query', list: 'search', srlimit: '3', srsearch: query });
  return { exact: query.startsWith('haswbstatement'), ids: (data.query?.search ?? []).map((hit) => hit.title) };
}

async function sameName(ids, title) {
  const { entities = {} } = await ask({ action: 'wbgetentities', ids: ids.join('|'), props: 'labels', languages: 'en' });
  return ids.find((id) => plain(entities[id]?.labels?.en?.value ?? '') === plain(title));
}

/** `{ series, engine }`, each a text or null. At most four requests: Hex allows 5 in a row, then one per 2 s. */
async function lookUp(game, lang) {
  const nothing = { series: null, engine: null };
  const { exact, ids } = await search(game);
  if (!ids.length) return nothing;

  // A search by title also finds similar games: take only one with the same name.
  const id = exact ? ids[0] : await sameName(ids, game.title);
  if (!id) return nothing;

  // One entry at a time: all that is known about a famous game has 300 KB, and Hex cuts an answer at 512 KB.
  const { entities = {} } = await ask({ action: 'wbgetentities', ids: id, props: 'claims' });
  const first = (property) => entities[id]?.claims?.[property]?.[0]?.mainsnak?.datavalue?.value?.id;
  const series = first(SERIES);
  const engine = first(ENGINE);
  const named = [series, engine].filter(Boolean);
  if (!named.length) return nothing;

  const languages = lang.toLowerCase();
  const names = await ask({ action: 'wbgetentities', ids: named.join('|'), props: 'labels', languages, languagefallback: '1' });
  const label = (id) => names.entities?.[id]?.labels?.[languages]?.value ?? null;
  return { series: label(series), engine: label(engine) };
}

/** Lookups on their way, so that pressing "Try again" does not start a second one. */
const running = new Map();

async function facts(game, lang) {
  const key = lang + ' ' + game.id;
  const cached = (await hex.storage.get('facts', {}))[key];
  if (cached && Date.now() - cached.at < (cached.series || cached.engine ? KEEP_FOUND : KEEP_MISSING)) return cached;

  if (!running.has(key)) {
    const work = lookUp(game, lang).then((found) => remember(key, found)).finally(() => running.delete(key));
    running.set(key, work);
  }
  return running.get(key);
}

async function remember(key, found) {
  const all = await hex.storage.get('facts', {});
  all[key] = { ...found, at: Date.now() };
  const newest = Object.entries(all).sort((a, b) => b[1].at - a[1].at).slice(0, MAX_CACHED);
  await hex.storage.set('facts', Object.fromEntries(newest));
  return found;
}

/** Fails after PATIENCE. The lookup itself goes on, and its result is in the cache for the next time. */
function inTime(promise) {
  const late = new Promise((_, reject) => setTimeout(() => reject(new Error('too slow')), PATIENCE));
  return Promise.race([promise, late]);
}

const t = hex.i18n.t;

hex.on('game.panel', async ({ game, lang }) => {
  try {
    const { series, engine } = await inTime(facts(game, lang));
    if (!series && !engine) return null; // nothing to say about this game: no block
    /** @type {HexNode[]} */
    const children = [];
    if (series) children.push({ type: 'row', label: await t('series'), value: series });
    if (engine) children.push({ type: 'row', label: await t('engine'), value: engine });
    children.push({ type: 'text', text: await t('source') });
    return { ui: { type: 'stack', children } };
  } catch (error) {
    // No network, too many requests, too slow: say so quietly. The button asks this handler again.
    hex.log.warn(error.code ?? 'error', error.message);
    return { ui: { type: 'stack', children: [
      { type: 'text', text: await t('noAnswer') },
      { type: 'button', id: 'retry', label: await t('retry') },
    ] } };
  }
});
