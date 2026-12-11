// Mock of the shop_* commands (same names / shapes as docs/store-spec.md sections 2 and 3). Used by mock.js in the plain browser.
// Design-time flags in the URL hash: #shopempty (empty wishlist), #offline, #plati-none, #nosteam, #badge, #shopstale.
// Money is integer minor units; `rub` is minor units of RUB too.

const H = location.hash;
const flag = (f) => H.includes(f);
const MIN = 60, DAY = 86400;

// [appid, title, price RUB, price before the sale RUB | null]
const POOL = [
  [1245620, 'ELDEN RING', 3599, 3999], [1091500, 'Cyberpunk 2077', 2399, 2999], [1086940, "Baldur's Gate 3", 3199, null],
  [1145360, 'Hades', 799, 1199], [1145350, 'Hades II', 1299, 1599], [367520, 'Hollow Knight', 345, 689],
  [1593500, 'God of War', 2399, 3999], [2050650, 'Resident Evil 4', 2999, null], [1817070, "Marvel's Spider-Man Remastered", 3499, null],
  [2358720, 'Black Myth: Wukong', 3399, null], [934700, 'Dead Island 2', 1599, 3199], [1868140, 'Dave the Diver', 799, 1099],
  [1623730, 'Palworld', 1299, null], [1332010, 'Stray', 1299, 1599], [949230, 'Cities: Skylines II', 1999, 3499],
  [1030300, 'Hollow Knight: Silksong', 999, null], [1174180, 'Red Dead Redemption 2', 1799, 3599], [271590, 'Grand Theft Auto V', 999, 1999],
  [1938090, 'Call of Duty', 3999, null], [892970, 'Valheim', 599, null],
].map(([appid, title, now, was], i) => ({ appid, key: 'steam:' + appid, title, now, was, i }));
const byKey = (key) => POOL.find((p) => p.key === key);

const norm = (s) => (s || '').toLowerCase().replace(/[^a-z0-9а-я]+/g, ' ').trim();

export function makeShopCommands({ games, art, emit, NOW }) {
  const settings = { region: 'RU', hideRiskySellers: true, notifyToast: false };
  const steamIn = !flag('nosteam');
  let badge = flag('badge');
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

  function ownership(key, title) {
    const g = games.find((x) => x.id === key) || games.find((x) => norm(x.title) === norm(title));
    return g ? { owned: true, gameId: g.id, installed: !!g.installed } : { owned: false, gameId: null, installed: false };
  }

  function storeItem(p) {
    return { key: p.key, title: p.title, image: art(920, 430, p.i + 2, p.title), hero: art(1920, 1080, p.i + 2, p.title), steamAppId: p.appid,
      price: price(p.now, p.was), free: false, ownership: ownership(p.key, p.title), inWishlist: wish.has(p.key) };
  }
  function wishItem(p) {
    const w = wish.get(p.key);
    const it = storeItem(p);
    return { ...it, addedAt: w.addedAt, priceNow: it.price, low: w.verdict === 'normal' || w.verdict === 'unknown' ? null : rubM(p.now), verdict: w.verdict,
      dropped: w.dropped, droppedFrom: w.dropped ? rubM(p.was || p.now) : null };
  }

  // Epic free games: two now (ending in 7 days), one mystery upcoming
  const free = () => [
    { key: 'epic:cloud-gardens', title: 'Cloud Gardens', image: art(920, 430, 3, 'Cloud Gardens'), endsAt: NOW + 7 * DAY, startsAt: NOW - DAY, state: 'now', url: 'https://store.epicgames.com/ru/p/cloud-gardens', store: 'epic', ownership: ownership('epic:cloud-gardens', 'Cloud Gardens') },
    { key: 'epic:dysmantle', title: 'Dysmantle', image: art(920, 430, 6, 'Dysmantle'), endsAt: NOW + 7 * DAY, startsAt: NOW - DAY, state: 'now', url: 'https://store.epicgames.com/ru/p/dysmantle', store: 'epic', ownership: ownership('epic:dysmantle', 'Dysmantle') },
    { key: 'epic:mystery', title: 'Mystery Game', image: null, endsAt: NOW + 14 * DAY, startsAt: NOW + 7 * DAY, state: 'upcoming', url: '', store: 'epic', mystery: true, ownership: { owned: false, gameId: null, installed: false } },
  ];

  function deals() {
    const steam = [[934700, 3], [1868140, 5], [1332010, 2], [949230, 4], [1623730, 6]].slice(0, 3).map(([id, d]) => {
      const p = byKey('steam:' + id);
      return { item: storeItem(p), discountPercent: p.was ? Math.round((1 - p.now / p.was) * 100) : 0, endsAt: NOW + d * DAY, source: 'steamSpecial' };
    });
    const extra = [byKey('steam:949230'), byKey('steam:1593500')].filter((p) => !wish.has(p.key)).map((p) => ({ item: storeItem(p), discountPercent: Math.round((1 - p.now / p.was) * 100), endsAt: NOW + 4 * DAY, source: 'steamSpecial' }));
    const wl = ['steam:1145350', 'steam:367520', 'steam:1593500'].filter((k) => wish.has(k)).map((k) => {
      const p = byKey(k);
      return { item: storeItem(p), discountPercent: p.was ? Math.round((1 - p.now / p.was) * 100) : 10, endsAt: null, source: 'wishlist' };
    });
    return flag('offline') ? [] : [...steam, ...extra, ...wl].filter((d) => d.discountPercent > 0 && !d.item.ownership.owned);
  }

  function home() {
    const off = flag('offline');
    const wl = off ? [] : [...wish.keys()].map(byKey).filter(Boolean).map(wishItem);
    const fr = off ? [] : free();
    let hero = null;
    const drop = wl.find((w) => w.dropped && !w.ownership.owned);
    const low = wl.find((w) => w.verdict === 'atLow' && !w.ownership.owned);
    const now = fr.find((g) => g.state === 'now');
    if (drop) hero = { kind: 'wishlistDrop', item: drop, free: null, text: 'store.heroDrop' };
    else if (low) hero = { kind: 'yearLow', item: low, free: null, text: 'store.heroLow' };
    else if (now) hero = { kind: 'freeGame', item: null, free: now, text: 'store.heroFree' };
    return { region: settings.region, ratesDate: '12.12.2026', hero, badge, wishlist: wl, free: fr, deals: deals(), steamSignedIn: steamIn, updatedAt: NOW - age, offline: off };
  }

  // ---- store page
  const REG = [['TR', 'TRY', 0.52, 'TR'], ['AR', 'ARS', 38, 'AR'], ['US', 'USD', 0.0155, 'US'], ['KZ', 'KZT', 8.1, 'KZ']];
  function page(key, titleHint) {
    const p = byKey(key) || { key, title: titleHint || key, appid: null, now: 2999, was: null, i: 9, generic: true };
    const own = ownership(key, p.title);
    const stale = flag('shopstale');
    const mk = (r, extra = {}) => ({ ...price(r, null), ...extra });
    const steam = p.generic ? null : { provider: 'steam', type: 'official', title: p.title, url: `https://store.steampowered.com/app/${p.appid}`, price: price(p.now, p.was), buyable: true, regions: [] };
    const base = p.now;
    const seller = (name, share, sold) => ({ name, goodShare: share, sold });
    const offers = flag('plati-none') ? [] : [
      { provider: 'plati', type: 'key', title: `${p.title} (Steam) РФ+СНГ`, url: 'https://plati.market/itm/1000001', price: mk(Math.round(base * 0.88 / 10) * 10), buyable: true, regions: ['RU', 'CIS'], seller: seller('GameKeys24', 0.99, 5210) },
      { provider: 'plati', type: 'key', title: `${p.title} Steam Key (Россия)`, url: 'https://plati.market/itm/1000002', price: mk(Math.round(base * 0.91 / 10) * 10), buyable: true, regions: ['RU'], seller: seller('Digital Store', 0.97, 1830) },
      { provider: 'plati', type: 'gift', title: `${p.title} - Steam Gift (RU)`, url: 'https://plati.market/itm/1000003', price: mk(Math.round(base * 0.95 / 10) * 10), buyable: true, regions: ['RU', 'BY', 'KZ'], seller: seller('SteamGifts', 0.95, 612) },
      { provider: 'plati', type: 'key', title: `${p.title} / Steam / регион не указан`, url: 'https://plati.market/itm/1000004', price: mk(Math.round(base * 0.8 / 10) * 10), buyable: false, regions: [], seller: seller('Oleg_shop', 0.91, 94) },
    ];
    const cheapest = offers.filter((o) => o.buyable).sort((a, b) => a.price.rub - b.price.rub)[0];
    let best = null;
    if (steam && (!cheapest || steam.price.rub <= cheapest.price.rub)) best = steam;
    else best = cheapest || steam;
    const w = wish.get(key);
    const lowR = steam ? Math.round(p.now * 0.88) : null;
    const verdict = w ? w.verdict : 'unknown';
    const hasGog = p.appid != null && p.appid % 2 === 0;
    const official = [
      { store: 'gog', offer: hasGog ? { provider: 'gog', type: 'official', title: p.title, url: 'https://www.gog.com/game/' + norm(p.title).replace(/ /g, '_'), price: price(Math.round(p.now * 1.05), null), buyable: true, regions: [] } : null, note: hasGog ? null : 'noData' },
      { store: 'ea', offer: null, note: 'noData' }, { store: 'ubisoft', offer: null, note: 'noData' }, { store: 'xbox', offer: null, note: 'noData' },
    ];
    const regions = steam ? REG.map(([region, cur, k]) => ({ region, price: { money: { minor: Math.round(p.now * k * 100 * (cur === 'USD' ? 1 : 1)), currency: cur }, rub: Math.round(p.now * 0.74 * 100), approx: true, fetchedAt: NOW - age, stale, initial: null, discountPercent: 0 } })) : [];
    return {
      key, title: p.title, image: art(920, 430, p.i + 2, p.title), hero: art(1920, 1080, p.i + 2, p.title),
      description: 'Описание игры из магазина: краткий текст в две-три строки, чтобы проверить перенос и обрезку на странице игры в магазине.',
      ownership: own, inWishlist: wish.has(key),
      best: own.owned ? null : best, steam, low: lowR && w && verdict !== 'unknown' ? rubM(lowR) : null, verdict,
      plati: { offers: offers.filter((o) => o.buyable || !settings.hideRiskySellers), hiddenCount: 3, note: flag('plati-none') ? 'noData' : 'ok' },
      official, regions, ratesDate: '12.12.2026', settings: { ...settings },
    };
  }

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const changed = (what) => emit('shop-changed', { what });

  return {
    shop_home: async () => home(),
    shop_free: async () => (flag('offline') ? [] : free()),
    shop_deals: async () => deals(),
    shop_search: async ({ term }) => {
      await sleep(250);
      const q = norm(term);
      if (q.length < 2) return [];
      return POOL.filter((p) => norm(p.title).includes(q)).slice(0, 12).map(storeItem);
    },
    shop_page: async ({ key, title }) => { await sleep(350); return page(key, title); },
    shop_wishlist: async () => [...wish.keys()].map(byKey).filter(Boolean).map(wishItem),
    shop_wishlist_add: async ({ key, title }) => {
      const p = byKey(key) || { key, title, appid: +(key.split(':')[1]) || null, now: 2999, was: null, i: 9 };
      if (!byKey(key)) POOL.push(p);
      wish.set(key, { addedAt: Math.floor(Date.now() / 1000), verdict: 'unknown', dropped: false });
      changed('wishlist');
      return wishItem(p);
    },
    shop_wishlist_remove: async ({ key }) => { wish.delete(key); changed('wishlist'); },
    shop_wishlist_import_steam: async () => {
      await sleep(900);
      if (!steamIn) return { added: 0, total: 0, status: 'notSignedIn' };
      if (flag('nosteam') || flag('privateprofile')) return { added: 0, total: 0, status: 'privateOrEmpty' };
      ['steam:1623730', 'steam:1868140', 'steam:892970'].forEach((k) => { if (!wish.has(k)) wish.set(k, { addedAt: Math.floor(Date.now() / 1000), verdict: 'unknown', dropped: false }); });
      changed('wishlist');
      return { added: 3, total: wish.size, status: 'ok' };
    },
    shop_get_settings: async () => ({ ...settings }),
    shop_set_settings: async ({ settings: s }) => { Object.assign(settings, { ...s, region: String(s.region || 'RU').slice(0, 2).toUpperCase() }); changed('home'); return { ...settings }; },
    shop_open_external: async ({ url }) => { console.info('[mock] open external', url); },
    shop_badge: async () => badge,
    shop_mark_seen: async () => { badge = false; },
  };
}
