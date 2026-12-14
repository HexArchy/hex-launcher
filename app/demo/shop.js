// The store tab of the demo: the launcher's own design-time store data (mockshop.js, staged next to the app) with the demo's
// library, real Steam pictures, and prices for where the visitor is. Visitors from Russia and the CIS see the store as the
// launcher shows it there (rubles, plati.ru offers next to Steam and GOG); everyone else sees Steam, GOG and the Epic Games
// Store in their own currency and no plati.ru. Prices are examples: the page says so.
import { makeShopCommands } from '../mockshop.js';
import { shownCurrency } from '../js/regions.js';

const CIS = ['RU', 'BY', 'KZ', 'UZ', 'KG', 'TJ', 'AM', 'AZ', 'MD', 'GE', 'TM'];
// a Russian browser (the demo's launcher and the page are Russian exactly then) or a region of the CIS gets the store as it is
// there; anything else the international one
const CIS_LANG = ['ru'];
const EURO = ['AT', 'BE', 'CY', 'DE', 'EE', 'ES', 'FI', 'FR', 'GR', 'HR', 'IE', 'IT', 'LT', 'LU', 'LV', 'MT', 'NL', 'PT', 'SI', 'SK', 'BG'];

function visitor() {
  const tags = (navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || 'en']).map((s) => String(s));
  const first = tags[0].split('-');
  const lang = first[0].toLowerCase();
  const region = (first.slice(1).find((t) => /^[A-Za-z]{2}$/.test(t)) || '').toUpperCase();   // the first language decides (zh-Hans-CN: the region after the script)
  const cis = CIS_LANG.includes(lang) || CIS.includes(region);
  if (cis) return { cis, region: CIS.includes(region) ? region : 'RU', currency: '', picked: '' };
  // a language with no region: the euro for the euro area's own languages, else the dollar
  const guess = ['de', 'fr', 'es', 'it', 'nl', 'pt', 'fi', 'el', 'sk', 'sl', 'et', 'lv', 'lt', 'ga', 'mt', 'hr', 'bg'].includes(lang) ? 'DE' : 'US';
  return { cis, region: region || guess, currency: currencyOf(region || guess), picked: '' };
}
const currencyOf = (region) => (region === 'GB' ? 'GBP' : EURO.includes(region) ? 'EUR' : 'USD');

const CDN = 'https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/';
// the pool's real Steam games (the made-up ones keep the drawn placeholder)
const REAL = new Set([1245620, 1091500, 1086940, 1145360, 1145350, 367520, 1593500, 2050650, 1817070, 2358720, 934700, 1868140, 1623730, 1332010,
  949230, 1030300, 1174180, 271590, 1938090, 892970, 1282100, 1888160, 632470, 504230, 1794680, 105600, 413150, 814380, 782330, 620, 546560,
  1659420, 268910, 264710, 526870, 427520, 646570, 753640, 870780, 1190460, 1172470, 730, 570, 230410, 227300, 1551360, 1237970, 1971870,
  1778820, 1364780, 1426210, 739630, 1966720, 2881650, 553850, 1326470, 252490, 108600, 550, 289070, 1142710]);
// games of the pool that are sold on the Epic Games Store too (an Epic offer is shown only for these)
const ON_EPIC = new Set([1091500, 1145360, 1593500, 1817070, 934700, 1174180, 271590, 1282100, 632470, 870780, 1190460, 264710, 526870, 753640, 1659420, 1426210]);
const EN_TITLE = [['Ведьмак 4', 'The Witcher IV']];   // the pool's one Russian title, in every title made from it

const PALETTES = [['#5b7c99', '#16202b'], ['#8a6f4d', '#251a10'], ['#4f7a6a', '#12251f'], ['#7d7f86', '#1b1d22'], ['#9a5b4b', '#2a1511'], ['#5d6f8f', '#141a26']];
function drawn(w, h, i, title) {
  const [a, b] = PALETTES[i % PALETTES.length];
  const esc = String(title).replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#g)"/>` +
    `<text x="${w * 0.08}" y="${h * 0.88}" font-family="Segoe UI, sans-serif" font-weight="700" font-size="${Math.round(h / 11)}" fill="#fff" opacity=".85">${esc}</text></svg>`;
  return 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
}

// rubles per unit: the dollar, euro and pound at the level of their own store prices, the rest at mockshop's rates (the same 0.77)
const PER = { USD: 60, EUR: 60, GBP: 75 };
const RATES = { KZT: 0.152, UZS: 0.0061, TRY: 2.21, UAH: 1.88, BYN: 26.1, CNY: 10.8, JPY: 0.52, PLN: 21.4, AMD: 0.2, GEL: 28.9 };
const perOf = (cur) => PER[cur] || (RATES[cur] ? RATES[cur] * 0.77 : null);
const sig2 = (x) => { const step = 10 ** Math.max(0, Math.floor(Math.log10(x)) - 1); return Math.round(x / step) * step; };   // two significant digits
// a price as a store would set it: whole units minus a cent, or minus one unit from 100 up
function nice(minor) {
  const major = minor / 100;
  if (major < 100) return Math.max(1, Math.round(major)) * 100 - 1;
  return (sig2(major) - 1) * 100;
}
function convert(minor, cur) {
  if (minor <= 0) return 0;
  return nice(minor / (perOf(cur) || 60));
}

const search = (title) => encodeURIComponent(title);
const LINK = {
  gog: (o) => `https://www.gog.com/en/games?query=${search(o.title)}`,
  plati: (o) => `https://plati.market/search/${search(o.title)}`,
};

export function makeDemoShop({ games, emit, NOW }) {
  const who = visitor();
  // price targets as the visitor typed them (kept in rubles underneath, they would come back rounded)
  const typed = new Map();
  const withTyped = (v) => {
    if (Array.isArray(v)) return v.map(withTyped);
    if (!v || typeof v !== 'object') return v;
    for (const [k, x] of Object.entries(v)) if (x && typeof x === 'object' && k !== 'target') v[k] = withTyped(x);
    if (v.key && v.target && typed.has(v.key)) v.target = { minor: typed.get(v.key), currency: who.currency };
    return v;
  };
  const base = makeShopCommands({ games, art: drawn, emit, NOW });
  const idOf = (key) => { const m = /^steam:(\d+)$/.exec(String(key || '')); return m ? Number(m[1]) : null; };

  // walks a result: real pictures, the visitor's currency, working links, English titles outside the CIS
  function fix(v, lang) {
    if (Array.isArray(v)) return v.map((x) => fix(x, lang));
    if (!v || typeof v !== 'object') return v;
    const o = {};
    for (const [k, x] of Object.entries(v)) o[k] = fix(x, lang);
    if (!who.cis && o.currency === 'RUB' && typeof o.minor === 'number') return { minor: convert(o.minor, who.currency), currency: who.currency };
    if (!who.cis && o.money && 'approx' in o) {
      o.approx = false;
      // rounded on their own, a cheap sale price can meet its old price: the discount follows the numbers shown
      if (o.initial && o.initial.minor > o.money.minor) o.discountPercent = Math.round((1 - o.money.minor / o.initial.minor) * 100);
      else if (o.initial) { o.initial = null; o.discountPercent = 0; }
    }
    if (!who.cis && o.store === 'epic' && typeof o.url === 'string') o.url = o.url.replace('store.epicgames.com/ru/', 'store.epicgames.com/en-US/');
    if (lang !== 'ru' && typeof o.title === 'string') for (const [a, b] of EN_TITLE) o.title = o.title.replace(a, b);
    const id = o.steamAppId ?? idOf(o.key);
    if (id && typeof o.title === 'string') {
      if (REAL.has(id)) {
        if ('image' in o) o.image = CDN + id + '/header.jpg';
        if ('hero' in o) o.hero = CDN + id + '/library_hero.jpg';
      }
    }
    if (typeof o.url === 'string' && o.provider && LINK[o.provider]) o.url = LINK[o.provider](o);
    return o;
  }

  function page(p, lang) {
    const en = lang !== 'ru';
    p.description = en
      ? 'A store page of the Hex Launcher demo. The prices and offers here are examples; in the launcher they come from the stores themselves.'
      : 'Страница магазина в демо Hex Launcher. Цены и предложения здесь для примера; в лаунчере они приходят из самих магазинов.';
    if (p.info) { p.info.developers = []; p.info.publishers = []; }
    // the pool's unreleased game (no price yet): no Steam price of 0, no release date in the past
    if (idOf(p.key) === 5660540) {
      p.steam = null; p.best = null; p.history = []; p.regions = []; p.official = [];
      if (p.plati) p.plati = { offers: [], hiddenCount: 0, note: 'ok' };
      if (p.info) { p.info.comingSoon = true; p.info.releaseAt = null; }
    }
    if (who.cis) return p;
    // outside the CIS: Steam, GOG and the Epic Games Store; no plati.ru, no prices of other Steam regions
    p.plati = null;
    p.regions = [];
    const id = idOf(p.key);
    // an unreleased game has no price anywhere yet
    const official = (p.official || []).filter((x) => x.offer && x.offer.price && x.offer.price.money.minor > 0);
    if (p.steam && ON_EPIC.has(id) && p.steam.price.money.minor > 0) {
      const sm = p.steam.price.money.minor;   // the same as on Steam, or about a tenth less
      const minor = id % 2 ? sm : nice(sm * 0.9);
      official.push({ store: 'epic', note: null, offer: { provider: 'Epic Games Store', type: 'official', title: p.title, url: `https://store.epicgames.com/browse?q=${search(p.title)}`,
        price: { ...p.steam.price, money: { minor, currency: who.currency }, initial: null, discountPercent: 0 }, buyable: true, regions: [] } });
    }
    p.official = official;
    // the price history in the same currency as the prices around it
    if (Array.isArray(p.history)) p.history = p.history.map((x) => ({ ...x, minor: convert(x.minor, who.currency) }));
    if (p.historyCurrency) p.historyCurrency = who.currency;
    if (!p.ownership || !p.ownership.owned) {
      // a free game is its own best price (on Steam); other stores' zero prices are not offers
      const all = [p.steam, ...official.map((x) => x.offer)].filter((o) => o && o.buyable && (o.price.money.minor > 0 || o === p.steam));
      p.best = all.sort((a, b) => a.price.money.minor - b.price.money.minor)[0] || null;
    }
    return p;
  }

  function related(r, lang) {
    if (lang !== 'ru') {
      const EN = { 'Расширение': 'Expansion', 'Саундтрек': 'Soundtrack', 'Набор карт': 'Map Pack' };
      for (const d of r.dlc || []) d.title = d.title.replace(/: (Расширение|Саундтрек|Набор карт)$/, (_, w) => ': ' + EN[w]);
    }
    r.byDeveloper = []; r.developer = null;
    return r;
  }

  const cmds = {};
  for (const [name, fn] of Object.entries(base)) {
    if (!name.startsWith('shop_')) continue;
    cmds[name] = async (args = {}) => {
      const lang = args.lang === 'ru' || (args.lang == null && who.cis) ? 'ru' : 'en';
      // prices are in the visitor's currency first: the page's own offers are made from them
      let out = fix(await fn(args), lang);
      if (name === 'shop_page' && out) out = page(out, lang);
      if (name === 'shop_related' && out) out = related(out, lang);
      return out;
    };
  }
  // the region and currency picked in the launcher's Settings: a region in the CIS gives the store as it is there (rubles,
  // plati.ru), any other one Steam, GOG and Epic in the picked currency (one mockshop has a rate for; another keeps the last one)
  const fixed = (s) => {
    if (s.region) { who.region = String(s.region).slice(0, 2).toUpperCase(); who.cis = CIS.includes(who.region); }
    if ('currency' in s) { const cur = String(s.currency || '').toUpperCase(); who.picked = perOf(cur) || cur === 'RUB' ? cur : ''; }   // '' = Auto
    const before = who.currency;
    // Auto: the region's own currency when the demo has prices in it, else the dollar, euro or pound (then said explicitly, so
    // the interface does not fall back to rubles)
    const own = shownCurrency({ region: who.region });
    const auto = perOf(own) ? own : currencyOf(who.region);
    // in the CIS the prices stay in rubles and a picked currency is shown converted by the interface, as in the launcher
    who.currency = who.cis ? '' : (who.picked !== 'RUB' && who.picked) || auto;
    if (before !== who.currency) typed.clear();   // a typed target was in the old currency
    return { ...s, region: who.region, currency: who.cis ? who.picked : (who.picked !== 'RUB' && who.picked) || (auto === own ? '' : auto) };
  };
  // a region or currency picked in Settings survives a reload (the language switch reloads the page)
  const SKEY = 'hexdemo.shop.v1';
  let saved = {};
  try { const v = JSON.parse(localStorage.getItem(SKEY) || '{}'); if (v && typeof v === 'object') saved = { ...(typeof v.region === 'string' ? { region: v.region } : {}), ...(typeof v.currency === 'string' ? { currency: v.currency } : {}) }; } catch { /* none */ }
  const keep = (s) => { if (!('region' in s) && !('currency' in s)) return; try { localStorage.setItem(SKEY, JSON.stringify({ ...saved, ...('region' in s ? { region: who.region } : {}), ...('currency' in s ? { currency: who.picked } : {}) })); saved = JSON.parse(localStorage.getItem(SKEY)); } catch { /* private mode */ } };
  base.shop_set_settings({ settings: fixed({ hideRiskySellers: true, notifyToast: false, gogCatalog: true, epicCatalog: false, ...saved }) });
  const set = cmds.shop_set_settings;
  cmds.shop_set_settings = (a = {}) => { const s = a.settings || {}; const r = set({ ...a, settings: fixed(s) }); keep(s); return r; };
  // outside the CIS the catalogue's price filter and a typed price target are in the visitor's currency (rubles underneath)
  const per = () => perOf(who.currency) || 60;
  const meta = cmds.shop_catalog_meta;
  cmds.shop_catalog_meta = async (a) => (who.cis ? meta(a) : { ...(await meta(a)), currency: who.currency, priceSteps: [5, 10, 20, 40, 60].map((n) => sig2(n * 60 / per())) });
  const catalog = cmds.shop_catalog;
  cmds.shop_catalog = (a = {}) => catalog(who.cis || !a.query || a.query.maxPrice == null ? a : { ...a, query: { ...a.query, maxPrice: a.query.maxPrice * per() } });
  const target = cmds.shop_wishlist_target;
  cmds.shop_wishlist_target = async (a = {}) => {
    if (who.cis) { typed.delete(a.key); return target(a); }
    if (a.minor == null) typed.delete(a.key); else typed.set(a.key, a.minor);
    return withTyped(await target({ ...a, minor: a.minor == null ? a.minor : Math.round(a.minor * per()) }));
  };
  for (const name of ['shop_home', 'shop_wishlist', 'shop_page']) { const fn = cmds[name]; cmds[name] = async (a) => (who.cis ? fn(a) : withTyped(await fn(a))); }
  // outside the CIS the plati.ru setting (doubtful sellers) has nothing to act on: the settings say plati.ru is off
  const getSettings = cmds.shop_get_settings;
  cmds.shop_get_settings = async (a) => ({ ...(await getSettings(a)), platiEnabled: who.cis });
  const setSettings = cmds.shop_set_settings;
  cmds.shop_set_settings = async (a) => ({ ...(await setSettings(a)), platiEnabled: who.cis });
  // a browser cannot see the visitor's PC: no "meets the requirements" line
  cmds.shop_hardware = async () => null;
  // a store link opens in a new tab
  cmds.shop_open_external = async ({ url }) => { if (/^https:\/\//.test(String(url))) window.open(url, '_blank', 'noopener'); };
  return cmds;
}
