// Mock of the shop_* commands, with the shapes of docs/store-spec.md sections 2 and 3. Used by mock.js in a plain browser.
// Design-time flags in the URL hash: #wishfree (a wishlist game is free on Epic), #steamfail (Steam did not answer), #nonet (offline with saved data), #onepoint (one price seen), #usual (a discount that is the usual price), #endsoon; #shopempty (empty wishlist), #offline, #plati-none, #nosteam, #badge, #shopstale.
// Money is integer minor units; `rub` is minor units of RUB too.

import { TAGS, GENRES, EXTRA, ATTR, COMING, tagName, hasFlag } from './mockcatalog.js';

const flag = (f) => location.hash.includes(f);   // read each time: &netback takes &offline away
const MIN = 60, DAY = 86400;

// [appid, title, price RUB, price before the sale RUB | null]
const POOL = [
  [1245620, 'ELDEN RING', 3599, 3999], [1091500, 'Cyberpunk 2077', 2399, 2999], [1086940, "Baldur's Gate 3", 3199, null],
  [1145360, 'Hades', 799, 1199], [1145350, 'Hades II', 1299, 1599], [367520, 'Hollow Knight', 345, 689],
  [1593500, 'God of War', 2399, 3999], [2050650, 'Resident Evil 4', 2999, null], [1817070, "Marvel's Spider-Man Remastered", 3499, null],
  [2358720, 'Black Myth: Wukong', 3399, null], [934700, 'Dead Island 2', 1599, 3199], [1868140, 'Dave the Diver', 799, 1099],
  [1623730, 'Palworld', 1299, null], [1332010, 'Stray', 1299, 1599], [949230, 'Cities: Skylines II', 1999, 3499],
  [1030300, 'Hollow Knight: Silksong', 999, null], [1174180, 'Red Dead Redemption 2', 1799, 3599], [271590, 'Grand Theft Auto V', 999, 1999],
  [1938090, 'Call of Duty', 3999, null], [892970, 'Valheim', 599, null], [5660540, 'Ведьмак 4', null, null], [1282100, 'REMNANT II®', 2999, 3599], [1888160, 'ARMORED CORE™ VI FIRES OF RUBICON™', 2799, 3999],
].concat(EXTRA).map(([appid, title, now, was], i) => ({ appid, key: 'steam:' + appid, title, now, was, i }));
const byKey = (key) => POOL.find((p) => p.key === key);

const norm = (s) => (s || '').toLowerCase().replace(/[^a-z0-9а-я]+/g, ' ').trim();

export function makeShopCommands({ games, art, emit, NOW }) {
  const settings = { region: 'RU', hideRiskySellers: true, notifyToast: false, gogCatalog: true, epicCatalog: flag('epiccat'), currency: '', sources: { steam: null, gog: null, epic: null, plati: null } };
  // a hand choice per price source, else the region's default (plati.ru only in the CIS, Epic not in RU / BY)
  const CIS = ['RU', 'KZ', 'BY', 'AM', 'AZ', 'KG', 'MD', 'TJ', 'TM', 'UZ'];
  const active = () => {
    const r = settings.region, hand = settings.sources || {}, pick = (k, d) => (typeof hand[k] === 'boolean' ? hand[k] : d);
    return { steam: pick('steam', true), gog: pick('gog', true), epic: pick('epic', r !== 'RU' && r !== 'BY'), plati: pick('plati', CIS.includes(r)) };
  };
  const shown = () => ({ ...settings, active: active() });
  const targets = new Map([['steam:1145350', 129900]]);   // key -> minor
  const recent = ['steam:1086940', 'steam:892970', 'steam:1332010'];
  const steamIn = !flag('nosteam');
  let badge = flag('badge'), opened = null;
  // wishlist: key -> { addedAt, verdict, dropped }
  const wish = new Map();
  if (!flag('shopempty') && !location.search.includes('empty')) {
    [['steam:1145350', 'normal', true], ['steam:367520', 'atLow', false], ['steam:1593500', 'goodPrice', false],
      ['steam:2050650', 'normal', false], ['steam:1817070', 'unknown', false], ['steam:2358720', 'normal', false]]
      .forEach(([k, verdict, dropped], n) => wish.set(k, { addedAt: NOW - (20 - n) * DAY, verdict, dropped }));
  }

  const age = flag('shopstale') ? 30 * 3600 : 12 * MIN;
  const rubM = (r) => ({ minor: Math.round(r * 100), currency: 'RUB' });
  const price = (now, was) => ({ money: rubM(now), rub: Math.round(now * 100), approx: false, fetchedAt: NOW - age, stale: flag('shopstale'),
    initial: was ? rubM(was) : null, discountPercent: was ? Math.round((1 - now / was) * 100) : 0 });
  const sale = (now, was) => ({ ...price(now, was), ...(was ? { endsAt: NOW + (flag('endsoon') ? 0.8 : 5) * DAY } : {}) });   // only Steam says when it ends

  function ownership(key, title) {
    const g = games.find((x) => x.id === key) || (title && games.find((x) => norm(x.title) === norm(title)));
    return g ? { owned: true, gameId: g.id, installed: !!g.installed } : { owned: false, gameId: null, installed: false };
  }

  function storeItem(p) {
    const soon = p.now == null;   // unreleased: no price, a release date instead
    return { key: p.key, title: p.title, image: art(920, 430, p.i + 2, p.title), hero: soon ? 'https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5660540/c57cdc54a94c4239aea62eff2f288e95ccb2adcd/capsule_231x87_alt_assets_0_russian.jpg' : art(1920, 1080, p.i + 2, p.title), steamAppId: p.appid,
      price: soon ? null : sale(p.now, p.was), free: false, ownership: ownership(p.key, p.title), inWishlist: wish.has(p.key),
      comingSoon: soon, releaseAt: soon ? NOW + 400 * DAY : null };
  }
  function wishItem(p) {
    const w = wish.get(p.key);
    const it = storeItem(p);
    return { ...it, addedAt: w.addedAt, priceNow: it.price, low: w.verdict === 'normal' || w.verdict === 'unknown' ? null : rubM(p.now), verdict: w.verdict,
      dropped: w.dropped, droppedFrom: w.dropped ? rubM(p.was || p.now) : null,
      freeNow: flag('wishfree') && p.appid === 2050650 ? { key: 'epic:resident-evil-4', url: 'https://store.epicgames.com/ru/p/resident-evil-4', endsAt: NOW + 7 * DAY } : null, inflated: flag('usual') && p.appid === 1593500,
      target: targets.has(p.key) ? { minor: targets.get(p.key), currency: 'RUB' } : null, targetHit: targets.has(p.key) && p.now * 100 <= targets.get(p.key) };
  }

  // Epic free games: two now (ending in 7 days), one mystery upcoming
  const free = () => [
    { key: 'epic:cloud-gardens', title: 'Cloud Gardens', image: art(920, 430, 3, 'Cloud Gardens'), endsAt: NOW + (flag('endsoon') ? 0.8 : 7) * DAY, startsAt: NOW - DAY, state: 'now', inWishlist: false, url: 'https://store.epicgames.com/ru/p/cloud-gardens', store: 'epic', ownership: ownership('epic:cloud-gardens', 'Cloud Gardens') },
    { key: 'epic:dysmantle', title: 'Dysmantle', image: art(920, 430, 6, 'Dysmantle'), endsAt: NOW + 7 * DAY, startsAt: NOW - DAY, state: 'now', url: 'https://store.epicgames.com/ru/p/dysmantle', store: 'epic', ownership: ownership('epic:dysmantle', 'Dysmantle') },
    { key: 'epic:mystery', title: 'Mystery Game', image: null, endsAt: NOW + 14 * DAY, startsAt: NOW + 7 * DAY, state: 'upcoming', url: '', store: 'epic', mystery: true, ownership: { owned: false, gameId: null, installed: false } },
  ].map((f) => ({ inWishlist: false, mystery: false, ...f }));

  function deals() {
    const steam = [[934700, 3], [1888160, 5], [1282100, 2], [949230, 4], [1623730, 6]].slice(0, 3).map(([id, d]) => {
      const p = byKey('steam:' + id);
      return { item: storeItem(p), discountPercent: p.was ? Math.round((1 - p.now / p.was) * 100) : 0, endsAt: NOW + d * DAY, source: 'steamSpecial' };
    });
    const extra = [byKey('steam:949230'), byKey('steam:1593500')].filter((p) => !wish.has(p.key)).map((p) => ({ item: storeItem(p), discountPercent: Math.round((1 - p.now / p.was) * 100), endsAt: NOW + 4 * DAY, source: 'steamSpecial' }));
    const wl = ['steam:1145350', 'steam:367520', 'steam:1593500'].filter((k) => wish.has(k)).map((k) => {
      const p = byKey(k);
      return { item: storeItem(p), discountPercent: p.was ? Math.round((1 - p.now / p.was) * 100) : 10, endsAt: null, source: 'wishlist' };
    });
    const WHY = { 367520: 'low', 1888160: 'taste', 1282100: 'rating' };
    const rank = (d) => (d.source === 'wishlist' ? 0 : d.reason ? 1 : 2);
    return flag('offline') && !flag('nonet') ? [] : [...steam, ...extra, ...wl].filter((d) => d.discountPercent > 0 && !d.item.ownership.owned)
      .map((d) => ({ ...d, realDiscount: d.discountPercent, score: scoreOf(d.item.steamAppId) || 88, reason: d.source === 'wishlist' ? (targets.has(d.item.key) ? 'target' : 'wishlist') : WHY[d.item.steamAppId] || null }))
      .sort((a, b) => rank(a) - rank(b));
  }

  function comingWishes() {
    const at = (y, m, d) => Date.UTC(y, m, d, 8) / 1000, y = new Date().getFullYear();
    return [[at(y + 1, 11, 31), 'year'], [NOW + 12 * DAY, 'day'], [null, null], [at(y + 1, 5, 30), 'quarter'], [NOW + 1 * DAY, 'day'], [at(y + 1, 4, 31), 'month']].map(([releaseAt, releaseBy], n) => (
      { ...plain(comingItem(COMING[n], n)), releaseAt, releaseBy, inflated: false, inWishlist: true, addedAt: NOW - n * DAY, priceNow: null, low: null, verdict: 'unknown', dropped: false, droppedFrom: null, target: null, targetHit: false }));
  }
  /** The entry without what only the wishlist knows, as the hero has it. */
  const plain = ({ key, title, image, hero, steamAppId, price, free, ownership, inWishlist, comingSoon, releaseAt }) => ({ key, title, image, hero, steamAppId, price, free, ownership, inWishlist, comingSoon, releaseAt });
  function home() {
    const off = flag('offline') && !flag('nonet');
    const wl = off ? [] : [...wish.keys()].map(byKey).filter(Boolean).map(wishItem);
    if (flag('wishsoon')) wl.push(...comingWishes());   // #store/wishlist&wishsoon: wished games that are still to come, with every kind of date
    const fr = off ? [] : free();
    let hero = null;
    const drop = wl.find((w) => w.dropped && !w.ownership.owned);
    const low = wl.find((w) => w.verdict === 'atLow' && !w.ownership.owned);
    const now = fr.find((g) => g.state === 'now');
    const gift = wl.find((w) => w.freeNow), hit = wl.find((w) => w.targetHit && !w.ownership.owned);
    if (gift) hero = { kind: 'wishFree', item: plain(gift), free: null, text: 'store.heroFree' };
    else if (hit) hero = { kind: 'targetHit', item: plain(hit), free: null, text: 'store.heroTarget' };
    else if (drop) hero = { kind: 'wishlistDrop', item: plain(drop), free: null, text: 'store.heroDrop' };
    else if (low) hero = { kind: 'yearLow', item: plain(low), free: null, text: 'store.heroLow' };
    else if (now) hero = { kind: 'freeGame', item: null, free: now, text: 'store.heroFree' };
    return { region: settings.region, ratesDate: '12.12.2026', hero, badge, wishlist: wl, free: fr, deals: deals(), steamSignedIn: steamIn, updatedAt: NOW - age, offline: off || flag('nonet'), failed: off || flag('nonet') ? ['steam', 'epic'] : flag('steamfail') ? ['steam'] : [] };
  }

  // a price history that went 100% -> 80% -> 100% -> now (minor units), over ~5 months
  function history(p) {
    const hi = (p.was || p.now) * 100, lo = Math.round(p.now * 0.88) * 100, now = p.now * 100;
    return [[150, hi], [110, Math.round(hi * 0.8)], [92, hi], [60, lo], [41, hi], [12, now]].map(([d, minor]) => ({ at: NOW - d * DAY, minor }));
  }

  // ---- store page
  const REG = [['TR', 'TRY', 0.52, 'TR'], ['AR', 'ARS', 38, 'AR'], ['US', 'USD', 0.0155, 'US'], ['KZ', 'KZT', 8.1, 'KZ']];
  function page(key, titleHint, lang = 'ru') {
    if (byKey(key)) { const i = recent.indexOf(key); if (i >= 0) recent.splice(i, 1); recent.unshift(key); recent.length = Math.min(recent.length, 12); }
    const soon = COMING.find((c) => 'steam:' + c[0] === key);
    const p = byKey(key) || (soon ? { key, title: soon[1], appid: soon[0], now: 2999, was: null, i: 5, generic: true } : { key, title: titleHint || key, appid: null, now: 2999, was: null, i: 9, generic: true });
    const own = ownership(key, p.title);
    const on = active();
    const stale = flag('shopstale');
    const mk = (r, extra = {}) => ({ ...price(r, null), ...extra });
    const steam = p.generic || !on.steam ? null : { provider: 'steam', type: 'official', title: p.title, url: `https://store.steampowered.com/app/${p.appid}`, price: sale(p.now, p.was), buyable: true, regions: [] };
    const base = p.now;
    const seller = (name, share, sold) => ({ name, goodShare: share, sold });
    const offers = flag('plati-none') || !on.plati ? [] : [
      { provider: 'plati', type: 'key', title: `${p.title} (Steam) РФ+СНГ`, url: 'https://plati.market/itm/1000001', price: mk(Math.round(base * 0.88 / 10) * 10), buyable: true, regions: ['RU', 'BY', 'KZ', 'UA', 'AM', 'AZ', 'GE', 'KG', 'MD', 'UZ'], seller: seller('GameKeys24', 0.99, 5210) },
      { provider: 'plati', type: 'key', title: `${p.title} Steam Key (Россия)`, url: 'https://plati.market/itm/1000002', price: mk(Math.round(base * 0.91 / 10) * 10), buyable: true, regions: ['RU'], seller: seller('Digital Store', 0.97, 1830) },
      { provider: 'plati', type: 'gift', title: `${p.title} - Steam Gift (RU)`, url: 'https://plati.market/itm/1000003', price: mk(Math.round(base * 0.95 / 10) * 10), buyable: true, regions: ['RU', 'BY', 'KZ'], seller: seller('SteamGifts', 0.95, 612) },
      { provider: 'plati', type: 'key', title: `${p.title} / Steam / регион не указан`, url: 'https://plati.market/itm/1000004', price: mk(Math.round(base * 0.8 / 10) * 10), buyable: false, regions: [], seller: seller('Oleg_shop', 0.91, 94) },
    ];
    const cheapest = offers.filter((o) => o.buyable).sort((a, b) => a.price.rub - b.price.rub)[0];
    let best;
    if (steam && (!cheapest || steam.price.rub <= cheapest.price.rub)) best = steam;
    else best = cheapest || steam;
    const w = wish.get(key);
    const lowR = steam ? Math.round(p.now * 0.88) : null;
    const verdict = w ? w.verdict : 'unknown';
    const hasGog = p.appid != null && p.appid % 2 === 0;
    const epic = on.epic && p.appid != null && p.appid % 3 === 0 ? { provider: 'epic', type: 'official', title: p.title, url: 'https://store.epicgames.com/en/p/' + norm(p.title).replace(/ /g, '-'), price: price(Math.round(p.now * 0.9), p.now), buyable: true, regions: [] } : null;
    if (epic && !own.owned && (!best || epic.price.rub < best.price.rub)) best = epic;
    const official = [
      ...(on.epic ? [{ store: 'epic', offer: epic, note: epic ? null : 'noData' }] : []),
      { store: 'gog', offer: hasGog ? { provider: 'gog', type: 'official', title: p.title, url: 'https://www.gog.com/game/' + norm(p.title).replace(/ /g, '_'), price: price(Math.round(p.now * 1.05), null), buyable: true, regions: [] } : null, note: hasGog ? null : 'noData' },
    ].filter((x) => x.store !== 'gog' || on.gog).concat([{ store: 'ea', offer: null, note: 'noData' }, { store: 'ubisoft', offer: null, note: 'noData' }, { store: 'xbox', offer: null, note: 'noData' }]);
    const regions = steam ? REG.map(([region, cur, k]) => ({ region, price: { money: { minor: Math.round(p.now * k * 100 * (cur === 'USD' ? 1 : 1)), currency: cur }, rub: Math.round(p.now * 0.74 * 100), approx: true, fetchedAt: NOW - age, stale, initial: null, discountPercent: 0 } })) : [];
    return {
      key, title: p.title, image: art(920, 430, p.i + 2, p.title), hero: art(1920, 1080, p.i + 2, p.title),
      description: 'Описание игры из магазина: краткий текст в две-три строки, чтобы проверить перенос и обрезку на странице игры в магазине.',
      ownership: own, inWishlist: wish.has(key), ignored: ignored.has(key),
      best: own.owned ? null : best || null, steam, low: lowR && !flag('onepoint') ? rubM(lowR) : null, lowAt: NOW - 60 * DAY, inflated: flag('usual'), verdict,
      plati: { offers: offers.filter((o) => o.buyable || !settings.hideRiskySellers), hiddenCount: on.plati ? 3 : 0, note: !on.plati ? 'off' : flag('plati-none') ? 'noData' : 'ok' },
      official, regions, ratesDate: '12.12.2026', settings: shown(), info: flag('noinfo') ? null : info(p, lang),
      history: steam ? (flag('onepoint') ? history(p).slice(-1) : history(p)) : [], historyCurrency: steam ? 'RUB' : null, historySeenAt: NOW - age, target: targets.has(key) ? { minor: targets.get(key), currency: 'RUB' } : null,
    };
  }

  // ---- catalogue
  const ignored = new Set();
  const pageSize = 24;
  const DAYS = (id) => { const a = ATTR[id]; return a ? a[4] : 400; };
  const scoreOf = (id) => (ATTR[id] ? ATTR[id][0] : null);
  const reviewCount = (p) => (ATTR[p.appid] ? 2000 + ((p.appid * 7919) % 900000) : 0);
  const releaseAt = (p) => NOW - DAYS(p.appid) * DAY;
  const isFree = (p) => p.now === 0;
  const label = (s, lang) => {
    const L = lang === 'en'
      ? ['Overwhelmingly Positive', 'Very Positive', 'Mostly Positive', 'Mixed', 'Mostly Negative']
      : ['Крайне положительные', 'Очень положительные', 'В основном положительные', 'Смешанные', 'В основном отрицательные'];
    return s >= 95 ? L[0] : s >= 80 ? L[1] : s >= 70 ? L[2] : s >= 40 ? L[3] : L[4];
  };
  function catItem(p) {
    const it = storeItem(p);
    if (isFree(p)) { it.price = null; it.free = true; }
    return { ...it, score: scoreOf(p.appid), releaseAt: releaseAt(p), comingSoon: false, ignored: ignored.has(p.key) };
  }
  function comingItem([appid, title, days], n) {
    const key = 'steam:' + appid;
    return { key, title, image: art(920, 430, n + 4, title), hero: art(1920, 1080, n + 4, title), steamAppId: appid, price: null, free: false,
      ownership: { owned: false, gameId: null, installed: false }, inWishlist: wish.has(key), score: null, releaseAt: NOW + days * DAY, comingSoon: true, ignored: ignored.has(key) };
  }
  const popular = () => [...POOL].sort((a, b) => (isFree(b) - isFree(a) * 0.5) - 0 || reviewCount(b) - reviewCount(a));
  const discountOf = (p) => (p.was && p.was > p.now ? Math.round((1 - p.now / p.was) * 100) : 0);
  function catalog(q) {
    let list = POOL.filter((p) => ATTR[p.appid]);
    const a = (p) => ATTR[p.appid];
    list = list.filter((p) => {
      if (q.tags.some((t) => !a(p)[1].includes(t))) return false;
      if (q.freeToPlay && !isFree(p)) return false;
      if (q.maxPrice != null && !isFree(p) && p.now * 100 > q.maxPrice) return false;
      if (discountOf(p) < q.minDiscount || (q.sort === 'discount' && !discountOf(p))) return false;
      if (q.minRating && !(a(p)[0] >= q.minRating)) return false;
      if (q.ru === 'interface' && !hasFlag(a(p), 'i')) return false;
      if (q.ru === 'voice' && !hasFlag(a(p), 'v')) return false;
      if (q.ru === 'subtitles' && !hasFlag(a(p), 's')) return false;
      if (q.deck === 'verified' && a(p)[3] < 3) return false;
      if (q.deck === 'playable' && a(p)[3] < 2) return false;
      if (q.controller && !hasFlag(a(p), 'g')) return false;
      if (q.hideOwned && ownership(p.key, p.title).owned) return false;
      if (q.hideIgnored && ignored.has(p.key)) return false;
      return true;
    });
    const by = { popular: (x, y) => reviewCount(y) - reviewCount(x), new: (x, y) => releaseAt(y) - releaseAt(x), discount: (x, y) => discountOf(y) - discountOf(x) || reviewCount(y) - reviewCount(x),
      rating: (x, y) => a(y)[0] - a(x)[0] || reviewCount(y) - reviewCount(x), price: (x, y) => reviewCount(y) - reviewCount(x) };
    list.sort(by[q.sort] || by.popular);
    let coming = [];
    if (q.comingSoon) coming = COMING.map(comingItem).filter((c) => q.tags.length === 0 || false);
    const start = Math.max(0, q.start | 0);
    const slice = q.comingSoon ? coming : list.slice(start, start + pageSize).map(catItem);
    if (q.sort === 'price' && !q.comingSoon) slice.sort((x, y) => (x.free ? 0 : x.price.rub) - (y.free ? 0 : y.price.rub));
    const total = q.comingSoon ? coming.length : list.length;
    return { items: flag('catempty') ? [] : slice, nextStart: start + pageSize, hasMore: !flag('catempty') && !q.comingSoon && start + pageSize < total, total: flag('catempty') ? 0 : total, offline: false, stale: flag('shopstale') };
  }
  function info(p, lang) {
    const a = ATTR[p.appid];
    const coming = COMING.find((c) => c[0] === p.appid);
    const tags = a ? a[1] : [19, 21];
    return {
      genres: tags.filter((t) => GENRES.includes(t)).slice(0, 4).map((t) => tagName(t, lang)),
      tags: tags.filter((t) => !GENRES.includes(t)).slice(0, 6).map((t) => tagName(t, lang)),
      score: a ? a[0] : null, scoreLabel: a ? label(a[0], lang) : null, scoreCount: a ? reviewCount(p) : 0,
      releaseAt: flag('nodate') ? null : coming ? NOW + coming[2] * DAY : releaseAt(p), releaseText: null, comingSoon: !!coming || flag('nodate'),
      ru: { interface: !a || hasFlag(a, 'i'), voice: hasFlag(a, 'v'), subtitles: !a || hasFlag(a, 's') },
      languages: lang === 'en' ? ['Russian', 'English', 'German', 'French', 'Spanish', 'Japanese', 'Korean', 'Polish'] : ['Русский', 'Английский', 'Немецкий', 'Французский', 'Испанский', 'Японский', 'Корейский', 'Польский'],
      languageCount: 14, deck: a ? a[3] : 0, controller: hasFlag(a, 'g') ? 'full' : a ? 'partial' : null,
      developers: ['Mock Studio'], publishers: ['Mock Publishing'],
    };
  }
  function related(key) {
    const p = byKey(key);
    const a = p && ATTR[p.appid];
    const mk = (suffix, title, now, was, n) => storeItem({ appid: p.appid * 100 + suffix, key: 'steam:' + (p.appid * 100 + suffix), title, now, was, i: p.i + n });
    const dlc = p ? [mk(1, p.title + ': Расширение', 1299, 1599, 1), mk(2, p.title + ': Саундтрек', 399, null, 2), mk(3, p.title + ': Набор карт', 599, null, 3)] : [];
    const demo = p && p.appid % 2 === 1 ? { ...mk(9, p.title + ' Demo', 0, null, 4), price: null, free: true } : null;
    const tag = a ? a[1][0] : 19;
    const similar = POOL.filter((x) => x.key !== key && ATTR[x.appid] && ATTR[x.appid][1].includes(tag)).sort((x, y) => reviewCount(y) - reviewCount(x)).slice(0, 10).map(catItem);
    // "more from the developer": a few other pool games, none of the similar ones
    const seen = new Set(similar.map((x) => x.key));
    const byDeveloper = p ? POOL.filter((x) => x.key !== key && !seen.has(x.key) && x.appid % 3 === p.appid % 3).slice(0, 6).map(catItem) : [];
    return { dlc, demo, similar, byDeveloper, developer: byDeveloper.length ? 'Hex Studio' : null, offline: flag('catoffline') };
  }
  const cLang = (l) => (l === 'en' ? 'en' : 'ru');

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const onDisk = new Set();
  const changed = (what) => emit('shop-changed', { what });

  return {
    shop_home: async () => home(),
    shop_title_art: async () => null,
    shop_art_search: async () => [],
    shop_search: async ({ term }) => {
      await sleep(250);
      const q = norm(term);
      if (q.length < 2) return [];
      const hits = POOL.filter((p) => norm(p.title).includes(q)).slice(0, 12).map(storeItem);
      return hits.length || q !== 'resdent' ? hits : [{ ...storeItem(POOL.find((p) => /^Resident/.test(p.title))), guess: true }];   // #search/resdent: a slip of the finger
    },
    // the first time a page is opened nothing of it is on disk; &slowshops: plati.ru answers after the page
    shop_page: async ({ key, title, lang, cached }) => {
      const on = Object.entries(active()).filter(([, v]) => v).map(([k]) => k);
      await sleep(cached ? 15 : 350);
      const p = page(key, title, cLang(lang)), slow = flag('slowshops') && on.includes('plati') && !onDisk.has(key + '+');
      if (cached && !onDisk.has(key)) return { ...p, title: title || p.title, steam: null, best: null, info: null, low: null, history: [], official: [], plati: { offers: [], hiddenCount: 0, note: 'noData' }, regions: [], pending: on };
      if (!cached) onDisk.add(key);
      if (!slow) return { ...p, regions: cached == null ? p.regions : [], pending: [] };
      if (!cached) setTimeout(() => { onDisk.add(key + '+'); emit('shop-changed', { what: 'page', key }); }, 1500);
      return { ...p, best: p.steam, plati: { offers: [], hiddenCount: 0, note: 'noData' }, regions: [], pending: ['plati'] };
    },
    shop_page_regions: async ({ key }) => { await sleep(350); return page(key, undefined, cLang()).regions; },
    shop_catalog: async ({ query }) => {
      await sleep(flag('catslow') ? 1800 : 300);
      if (flag('catoffline')) return { items: [], nextStart: 0, hasMore: false, total: 0, offline: true, stale: false };
      return catalog(query);
    },
    shop_catalog_meta: async ({ lang }) => {
      await sleep(120);
      const l = cLang(lang);
      const tag = (t) => ({ id: t[0], name: l === 'en' ? t[2] : t[1] });
      return { genres: GENRES.map((id) => tag(TAGS.find((t) => t[0] === id))), tags: TAGS.map(tag).sort((a, b) => a.name.localeCompare(b.name, l)), currency: 'RUB', priceSteps: [300, 500, 1000, 2000, 3500], offline: flag('catoffline') };
    },
    shop_front: async ({ lang }) => {
      await sleep(250);
      const l = cLang(lang);
      const tag = (t) => ({ id: t[0], name: l === 'en' ? t[2] : t[1] });
      if (flag('catoffline')) return { topSellers: [], newReleases: [], comingSoon: [], genres: [], updatedAt: 0, offline: true };
      return { topSellers: popular().filter((p) => ATTR[p.appid]).slice(0, 10).map(catItem), newReleases: [...POOL].filter((p) => ATTR[p.appid]).sort((x, y) => releaseAt(y) - releaseAt(x)).slice(0, 10).map(catItem),
        comingSoon: COMING.map(comingItem), genres: GENRES.slice(0, 12).map((id) => tag(TAGS.find((t) => t[0] === id))), updatedAt: NOW - age, offline: false };
    },
    shop_related: async ({ key }) => { await sleep(400); return related(key); },
    shop_rates: async () => (flag('offline') ? null : { date: '12.12.2026', fetchedAt: 0, perRub: { USD: 78.2, EUR: 91.4, KZT: 0.152, UZS: 0.0061, TRY: 2.21, UAH: 1.88, BYN: 26.1, CNY: 10.8, GBP: 104.3, JPY: 0.52, PLN: 21.4, AMD: 0.2, GEL: 28.9 } }),
    shop_ignore: async ({ key, on }) => { if (on) ignored.add(key); else ignored.delete(key); },
    shop_wishlist_add: async ({ key, title }) => {
      const p = byKey(key) || { key, title, appid: +(key.split(':')[1]) || null, now: 2999, was: null, i: 9 };
      if (!byKey(key)) POOL.push(p);
      wish.set(key, { addedAt: Math.floor(Date.now() / 1000), verdict: 'unknown', dropped: false });
      changed('wishlist');
      return wishItem(p);
    },
    shop_wishlist_remove: async ({ key }) => { wish.delete(key); targets.delete(key); changed('wishlist'); },
    shop_wishlist_import_steam: async () => {
      await sleep(900);
      if (!steamIn) return { added: 0, total: 0, status: 'notSignedIn' };
      if (flag('nosteam') || flag('privateprofile')) return { added: 0, total: 0, status: 'privateOrEmpty' };
      ['steam:1623730', 'steam:1868140', 'steam:892970'].forEach((k) => { if (!wish.has(k)) wish.set(k, { addedAt: Math.floor(Date.now() / 1000), verdict: 'unknown', dropped: false }); });
      changed('wishlist');
      return { added: 3, total: wish.size, status: 'ok' };
    },
    shop_wishlist_target: async ({ key, minor }) => {
      if (!wish.has(key)) throw 'the game is not on the wishlist';
      if (minor == null) targets.delete(key); else targets.set(key, minor);
      changed('wishlist');
      return minor == null ? null : { minor, currency: 'RUB' };
    },
    shop_recent: async () => recent.map(byKey).filter(Boolean).map(storeItem),
    shop_wishlist_import_profile: async ({ input }) => {
      await sleep(700);
      const s = String(input || '').trim();
      if (!/steamcommunity\.com\/(id|profiles)\/[\w-]+/i.test(s) && !/^\w{2,32}$/.test(s)) return { added: 0, total: 0, status: 'badLink' };
      if (flag('privateprofile')) return { added: 0, total: 0, status: 'privateOrEmpty' };
      ['steam:1623730', 'steam:1868140', 'steam:892970', 'steam:271590'].forEach((k) => { if (!wish.has(k)) wish.set(k, { addedAt: Math.floor(Date.now() / 1000), verdict: 'unknown', dropped: false }); });
      changed('wishlist');
      return { added: 4, total: wish.size, status: 'ok' };
    },
    shop_catalog_extra: async ({ source }) => {
      await sleep(300);
      if (flag('offline') || (source === 'gog' && !settings.gogCatalog) || (source === 'epic' && !settings.epicCatalog) || (settings.sources || {})[source] === false) return [];
      const mk = (slug, title, now, was, n) => ({ key: source + ':' + slug, title, image: art(920, 430, n + 6, title), hero: art(1920, 1080, n + 6, title), steamAppId: null, free: false,
        price: price(now, was), ownership: { owned: false, gameId: null, installed: false }, inWishlist: false, score: null, releaseAt: null, comingSoon: false, ignored: false });
      return source === 'gog'
        ? [mk('the_witcher_3_wild_hunt_game_of_the_year_edition', 'The Witcher 3: Wild Hunt GOTY', 599, 1999, 1), mk('cyberpunk_2077', 'Cyberpunk 2077', 1799, 2999, 2), mk('disco_elysium_the_final_cut', 'Disco Elysium', 899, 1799, 3), mk('baldurs_gate_3', "Baldur's Gate 3", 3199, null, 4), mk('stardew_valley', 'Stardew Valley', 349, 499, 5)]
        : [mk('alan-wake-2', 'Alan Wake 2', 2499, 3999, 1), mk('control', 'Control', 399, 1999, 2), mk('lies-of-p', 'Lies of P', 1799, 2999, 3)];
    },
    shop_sales: async () => [
      { id: 'steamWinter', store: 'steam', startsAt: NOW - 2 * DAY, endsAt: NOW + 17 * DAY, approx: true, active: true },
      { id: 'epicHoliday', store: 'epic', startsAt: NOW + 1 * DAY, endsAt: NOW + 24 * DAY, approx: true, active: false },
      { id: 'steamNextFest', store: 'steam', startsAt: NOW + 72 * DAY, endsAt: NOW + 79 * DAY, approx: true, active: false },
    ],
    shop_refresh: async () => { changed('home'); },
    shop_wont_run: async () => { await sleep(80); return flag('wont') ? ['steam:2050650'].filter((k) => wish.has(k)) : []; },   // &wont
    shop_hardware: async ({ key }) => {
      await sleep(500);
      const on = ['deck', 'machine', 'steamos'].find((k) => flag(k === 'machine' ? 'steammachine' : k)), best = on === 'steamos' ? 2 : 3;
      const valveRating = () => ({ rated: on || null, valve: on ? (flag('anticheat') ? 1 : best) : null, firmware: flag('nosecureboot') ? 'secureBoot' : flag('notpm') ? 'tpm' : null });
      if (flag('nohw') || ownership(key).installed) return null;
      const v = (level, parts = [], need = null, have = null) => ({ level, parts, fine: [], need, have });
      const verdict = flag('lowram') ? v('no', ['memory'], 12, 8) : flag('lowdisk') ? v('no', ['disk'], 60, 13) : flag('lowgpu') ? v('below', ['graphics'])
        : flag('oddgpu') ? v('partly', ['graphics']) : flag('crossover') || flag('proton') || flag('deck') || flag('steammachine') || flag('steamos') ? null : v('well');
      const min = ['OS: Windows 10', 'Processor: INTEL CORE I5-8400 or AMD RYZEN 3 3300X', 'Memory: 12 GB RAM', 'Graphics: NVIDIA GEFORCE GTX 1060 3 GB or AMD RADEON RX 580 4 GB', 'DirectX: Version 12', 'Storage: 60 GB available space'];
      const rec = ['OS: Windows 10/11', 'Processor: INTEL CORE I7-8700K or AMD RYZEN 5 3600X', 'Memory: 16 GB RAM', 'Graphics: NVIDIA GEFORCE GTX 1070 8 GB or AMD RADEON RX VEGA 56 8 GB', 'DirectX: Version 12', 'Storage: 60 GB available space'];
      const via = flag('crossover') ? 'crossover' : flag('proton') ? 'proton' : null;
      return { verdict, strange: flag('oddgpu') ? ['graphics'] : [], newer: flag('newgpu') ? ['graphics'] : [], via, tier: via ? 'gold' : null, ...valveRating(), antiCheat: flag('anticheatall') ? 'all' : flag('anticheat') ? 'online' : null, antiCheatAt: flag('anticheat') ? '2026-12-03' : null, wont: flag('lowram') || flag('anticheatall'), text: { min, rec } };
    },
    shop_get_settings: async () => shown(),
    shop_set_settings: async ({ settings: s }) => { Object.assign(settings, { ...s, region: String(s.region || 'RU').slice(0, 2).toUpperCase(), currency: String(s.currency || '').toUpperCase(), sources: { ...(s.sources || settings.sources) } }); delete settings.active; changed('home'); return shown(); },
    shop_open_external: async ({ url }) => { console.info('[mock] open external', url); opened = url; },
    // design-time &claim: a page of Epic's store was opened and the game taken there, the next reading of the account finds it
    claimed: (source) => { const p = source === 'epic' && flag('claim') && free().find((f) => f.url && f.url === opened); if (!p || p.ownership.owned) return false; games.push({ ...games.find((g) => g.source === 'epic'), id: p.key, title: p.title, installed: false, installDir: null, lastPlayed: null, playtimeSecs: 0, favorite: false }); return true; },
    redeem_open: async ({ source }) => { console.info('[mock] a place for keys', source); },
    shop_mark_seen: async () => { badge = false; },
  };
}

/** Title of a store game for the details screen mock (any steam:<appid>). */
export function mockStoreTitle(key) {
  const p = POOL.find((x) => x.key === key);
  const c = COMING.find((x) => 'steam:' + x[0] === key);
  return p ? p.title : c ? c[1] : 'Игра Steam';
}
