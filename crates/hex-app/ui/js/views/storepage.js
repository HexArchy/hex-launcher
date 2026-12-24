// Store game page. Left: art, title, wishlist button. Right: blocks of focusable rows (ownership, best price, Steam price,
// plati.ru and official offers, hardware check, other Steam regions). Nothing is bought here: an offer row opens the seller's page.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, leavePage, subscribe } from '../state.js';
import { t, plural, lang, locale } from '../i18n.js';
import { play } from '../actions.js';
import { fillStoreFace, ownedText } from '../parts/storecard.js';
import { priceHistory } from '../parts/pricehistory.js';
import { priceLine, plainPrice, moneyText, ageText, dateYearText, dateText, untilText } from '../parts/priceline.js';
import { releaseWords } from '../parts/release.js';
import { openExternal, toggleWish, setBackdrop, openStorePage, openTargetMenu, storeUrl, isSteamKey, onBought, loadStore } from '../shop.js';
import { giveawayOf } from '../storeoffers.js';
import { openMenu } from '../parts/menu.js';
import { emptyState } from '../parts/empty.js';
import { ignoreItem } from '../catalog.js';
import { onNetworkBack } from '../offline.js';
import { toast } from '../parts/toast.js';
import { fitText, fitDetails, fitTitle } from '../parts/willrun.js';
import { withCloud } from '../stream.js';
import { createDetails, storeLang } from './details.js';
import { reveal } from '../nav.js';
import { unitPx } from '../scale.js';

const TYPE_KEY = { key: 'store.typeKey', gift: 'store.typeGift', official: 'store.typeOfficial' };
const PROVIDER = { steam: 'Steam', gog: 'GOG', epic: 'Epic Games Store', plati: 'plati.ru' };

export function mountStorePage(root) {
  const art = h('span', { class: 'spart' });
  const title = h('h1', { class: 'sptitle' });
  const desc = h('p', { class: 'spdesc' });
  const note = h('p', { class: 'spnote', hidden: true });   // one line above the buttons: free until when
  const main = h('button', { class: 'spwish more ringable', type: 'button', onclick: () => runMain() });   // the one thing to do here
  const more = h('button', { class: 'spmore more ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => openPageMenu() }, ico('dots'));
  const btns = h('div', { class: 'spbtns' }, main, more);
  const facts = h('div', { class: 'spfacts' });
  const chips = h('div', { class: 'spchips' });
  const left = h('div', { class: 'spleft' }, art, title, facts, chips, desc, note, btns);
  const blocks = h('div', { class: 'spblocks' });
  const right = h('div', { class: 'spright' }, blocks);
  // the second screen keeps a small tile and the title on top, like the library page (.ptop)
  const headFace = h('span', { class: 'pface' });
  const headName = h('span', { class: 'ptitle' });
  const head = h('div', { class: 'sphead' }, h('span', { class: 'ptile' }, headFace), headName);
  const peek = h('button', { class: 'peek', type: 'button', 'aria-label': t('sp.hint'), onclick: () => openDetails() }, ico('chevron'));
  const det = createDetails({ onUp: () => closeDetails(), onOpenItem: (it) => { closeDetails(); openStorePage(it.key, it.title); } });
  const back = h('button', { class: 'st-back pback ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => self.command('back') }, ico('back'));
  root.append(left, right, peek, head, det.el, back);
  const app = document.getElementById('app');
  right.addEventListener('scroll', () => right.classList.toggle('scrolled', right.scrollTop > 2), { passive: true });
  let inDetails = false;

  let page = null, token = 0, regOpen = false, hw = null, hwOpen = false;
  let rows = [];             // focusable rows of the right column: { el, activate }
  let f = 0;                 // focused row; -1 = wishlist button, -2 = "..." button
  let lastRight = 0;

  const age = (price) => h('span', { class: 'sage' + (price && price.stale ? ' stale' : '') }, price ? ageText(price.fetchedAt) : '');

  // Block builders push their focusable rows into `rows` in reading order.
  function rowBtn(cls, children, activate) {
    const el = h('button', { class: 'srow ringable ' + cls, type: 'button', tabindex: '-1', onclick: () => { focusRow(rows.findIndex((r) => r.el === el), false); activate(); } }, children);
    el.addEventListener('pointerenter', () => focusRow(rows.findIndex((r) => r.el === el), false));
    rows.push({ el, activate });
    return el;
  }
  const notOut = () => !!(page && page.info && page.info.comingSoon);
  const info = (text, cls = '') => h('p', { class: 'sinfo ' + cls }, text);
  const section = (heading, ...kids) => h('section', { class: 'sblock' }, heading ? h('h2', null, heading) : null, ...kids);
  const chip = (text, cls = '') => h('i', { class: 'schip ' + cls }, text);

  function ownedBlock() {
    const own = page.ownership;
    const label = own.installed ? t('play.play') : t('play.install');
    return section(null, rowBtn('sown-row', [
      h('span', { class: 'srow-l' }, h('span', { class: 'sck' }, ico('check')), h('b', null, ownedText(page)), h('span', { class: 'sdim' }, t('store.ownedHint'))),
      h('span', { class: 'srow-r' }, h('b', { class: 'sbtn' }, label)),
    ], () => own.gameId && play(own.gameId)));
  }

  function offerRow(o, { plati = false } = {}) {
    const bits = [];
    if (o.seller) {
      bits.push(o.seller.name, t('store.sellerGood', { p: Math.round(o.seller.goodShare * 100) }), t('store.sold', { n: o.seller.sold }));
    }
    if (plati) {
      const rg = [...(o.regions || [])].sort((a, b) => (b === 'RU') - (a === 'RU'));
      bits.push(!rg.length ? t('store.regionUnknown') : rg.length <= 2 ? t('store.regionsOf', { r: rg.join(', ') })
        : t('store.regionsMore', { r: rg[0], n: rg.length - 1, w: plural('u.country', rg.length - 1) }));
    }
    return rowBtn('soffer' + (o.price.stale ? ' stale' : ''), [
      h('span', { class: 'srow-l' }, h('span', { class: 'sline1' }, chip(t(TYPE_KEY[o.type] || 'store.typeKey')), h('b', { class: 'sotitle' }, plati ? o.title : (PROVIDER[o.provider] || o.provider))),
        bits.length ? h('span', { class: 'sdim' }, bits.join('  ·  ')) : null),
      h('span', { class: 'srow-r' }, priceLine(o.price), h('span', { class: 'sdim' }, plati ? t('store.openPlati') : t('store.openStore')), age(o.price)),
    ], () => openExternal(o.url));
  }

  // Steam's own discount is not repeated when Hex knows it is not one
  const honest = (o) => (o && page.inflated && o.provider === 'steam' ? { ...o, price: plainPrice(o.price) } : o);
  function bestBlock() {
    const b = honest(page.best);
    const region = (page.settings && page.settings.region) || (state.shopSettings && state.shopSettings.region) || 'RU';
    if (!b) return section(t('store.best'), info(t('store.noBest', { region }), 'sdim'));
    return section(t('store.best'), offerRow(b, { plati: b.provider === 'plati' }));
  }

  function steamBlock() {
    const region = (page.settings && page.settings.region) || 'RU';
    const kids = [];
    if (page.steam) kids.push(offerRow(honest(page.steam)));
    else kids.push(info(t(notOut() ? 'store.notReleased' : 'store.priceLater'), 'sdim'));
    const line = [];
    const seen = (page.history || [])[0];
    if (page.low) line.push(h('span', null, lowText()));
    else if (seen) line.push(h('span', { class: 'sdim' }, t('store.histOne', { date: dateText(seen.at) })));
    if (page.inflated) line.push(chip(t('store.usualPrice')));
    else if (page.verdict === 'goodPrice' || page.verdict === 'atLow') line.push(chip(t(page.verdict === 'atLow' ? 'store.atLow' : 'store.goodPrice'), 'sgood'));
    if (line.length) kids.push(h('div', { class: 'sverdict' }, line));
    if (page.inWishlist && page.steam) kids.push(targetRow());
    return section(t('store.steamPrice', { region }), ...kids);
  }

  const lowText = () => t('store.seenLow', { price: moneyText(page.low), date: page.lowAt ? dateText(page.lowAt) : '' });

  // Opens the menu of ready-made target prices.
  function targetRow() {
    const t0 = page.target;
    const money = page.steam && page.steam.price.money;
    const hit = t0 && money && t0.currency === money.currency && money.minor <= t0.minor;
    return rowBtn('starget', [
      h('span', { class: 'srow-l' }, h('b', null, t0 ? t('store.targetNote', { price: moneyText(t0) }) : t('store.targetSet0')), h('span', { class: 'sdim' }, hit ? t('store.targetReached') : t('store.targetHint'))),
      h('span', { class: 'srow-r sdim' }, h('span', { class: 'schev' }, ico('chevron'))),
    ], () => openTargetMenu({ key: page.key, title: page.title, priceNow: page.steam.price, target: t0 }, rows.find((r) => r.el.classList.contains('starget')).el));
  }

  // Will it run here: one sentence, the published requirements behind it. Nothing when the game is installed or was played here.
  function hwBlock() {
    if (!hw) return null;
    const full = fitDetails(hw), text = h('b', null, withCloud(fitText(hw), hw));
    const row = full
      ? rowBtn('sreq', [h('span', { class: 'srow-l' }, text), h('span', { class: 'srow-r sdim' }, h('span', { class: 'schev' + (hwOpen ? ' open' : '') }, ico('chevron')))], () => { hwOpen = !hwOpen; build(f); if (hwOpen) showSection(); })
      : h('p', { class: 'sinfo' }, text);
    return section(fitTitle(), row, hwOpen ? full : null);
  }

  // the opened text is read without a step: its section goes to the top of the column
  function showSection() {
    const s = rows[f] && rows[f].el.closest('.sblock');
    if (s) right.scrollTo({ top: s.offsetTop - 40 * unitPx(), behavior: document.documentElement.classList.contains('reduce-motion') ? 'auto' : 'smooth' });
  }

  // Owned game: plain text only.
  function refBlock() {
    const kids = [];
    if (page.steam) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('b', null, t('store.steamPrice', { region: (page.settings && page.settings.region) || 'RU' }))), h('span', { class: 'srow-r' }, priceLine(honest(page.steam).price))));
    if (page.low) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('span', null, lowText()))));
    if (!kids.length) kids.push(info(t(notOut() ? 'store.notReleased' : 'store.priceLater'), 'sdim'));
    return section(t('store.sec.reference'), ...kids);
  }

  function platiBlock() {
    if (page.plati === null) return null;   // the source is off
    const pl = page.plati || { offers: [], hiddenCount: 0, note: 'noData' };
    if (pl.note === 'off') return null;
    const kids = [];
    // the best offer is shown above, not repeated here
    const best = page.best;
    const rest = pl.note === 'ok' ? pl.offers.filter((o) => !(best && best.provider === 'plati' && o.url === best.url)) : [];
    if (rest.length) rest.forEach((o) => kids.push(offerRow(o, { plati: true })));
    else if (pl.note === 'ok' && pl.offers.length) { /* only the best offer: nothing more to list */ }
    else kids.push(info(pl.note === 'ok' ? t('store.platiNone') : t('store.platiNoData'), 'sdim'));
    if (pl.hiddenCount > 0) kids.push(info(t('store.hiddenOffers', { n: pl.hiddenCount }), 'sdim small'));
    return kids.length ? section(t('store.platiTitle'), ...kids) : null;
  }

  // Official stores that have an offer; nothing when none does.
  function officialBlock() {
    const list = (page.official || []).filter((x) => x.offer);
    if (!list.length) return null;
    return section(t('store.official'), ...list.map((x) => offerRow(x.offer)));
  }

  function regionsBlock() {
    const regs = page.regions || [];
    if (!regs.length) return null;
    const region = (page.settings && page.settings.region) || 'RU';
    const kids = [rowBtn('sreg-toggle', [h('span', { class: 'srow-l' }, h('b', null, t('store.regions', { region }))),
      h('span', { class: 'srow-r sdim' }, h('span', { class: 'schev' + (regOpen ? ' open' : '') }, ico('chevron')))], () => { regOpen = !regOpen; build(f); })];
    if (regOpen) regs.forEach((r) => kids.push(h('div', { class: 'srow static sreg' + (r.price.stale ? ' stale' : '') },
      h('span', { class: 'srow-l' }, h('b', null, regionName(r.region))),
      h('span', { class: 'srow-r' }, h('span', null, moneyText(r.price.money)), r.price.rub != null && r.price.money.currency !== 'RUB' ? h('span', { class: 'sdim' }, '≈ ' + moneyText({ minor: r.price.rub, currency: 'RUB' })) : null))));
    return section(null, ...kids);
  }

  const regionName = (code) => { try { return new Intl.DisplayNames([lang()], { type: 'region' }).of(code) + ' (' + code + ')'; } catch { return code; } };

  const anyApprox = () => [page.best, page.steam, ...((page.plati && page.plati.offers) || []), ...(page.official || []).map((x) => x.offer)].some((o) => o && o.price && o.price.approx);

  function build(keepRow = 0) {
    rows = [];
    const kids = [];
    if (!page) {
      const e = emptyState(loadingFailed ? { title: t('store.pageFail'), hint: t('store.offlineHint'), acts: [{ label: t('cat.retry'), run: load }] } : { title: t('store.loading'), wait: true });
      for (const el of e.btns) { rows.push({ el, activate: load }); el.addEventListener('pointerenter', () => focusRow(0, false)); }
      blocks.replaceChildren(e.el);
      return;
    }
    const owned = page.ownership && page.ownership.owned;
    // Steam prices switched off in settings: no Steam block
    const steamOn = !(page.settings && page.settings.active && page.settings.active.steam === false);
    if (owned) {
      kids.push(ownedBlock());
      if (steamOn) kids.push(refBlock());
      const hwb = hwBlock();
      if (hwb) kids.push(hwb);
    }
    if (!owned && gift) {   // nothing to buy while it costs nothing
      const hwb = hwBlock();
      if (hwb) kids.push(hwb);
    } else if (!owned) {
      kids.push(bestBlock());
      if (steamOn) kids.push(steamBlock());
      const pb = platiBlock();
      if (pb) kids.push(pb);
      const off = officialBlock();
      if (off) kids.push(off);
      const hwb = hwBlock();
      if (hwb) kids.push(hwb);
      const reg = regionsBlock();
      if (reg) kids.push(reg);
      if (anyApprox()) kids.push(info(t('store.rates', { date: page.ratesDate || '' }), 'sdim small'));
    }
    blocks.replaceChildren(...kids);
    f = Math.max(-1, Math.min(rows.length - 1, keepRow));
    paintFocus(false);
  }

  // Facts from page.info: genres, score, date, languages, Deck, controller.
  const DECK_KEY = ['sp.deck.0', 'sp.deck.1', 'sp.deck.2', 'sp.deck.3'];
  function paintInfo() {
    const i = page && page.info;
    facts.replaceChildren(); chips.replaceChildren();
    facts.hidden = chips.hidden = !i;
    desc.classList.toggle('short', !!i);
    if (!i) return;
    const line = (...bits) => {
      return bits.filter(Boolean).map((x) => h('p', { class: 'spfact' }, String(x)));
    };
    // always show a release line: the date, the studio's own wording ("Q4 2026"), or "not announced"
    const words = releaseWords(i), future = !!words;
    const date = i.releaseAt && !i.comingSoon && !future ? t('sp.released', { date: dateYearText(i.releaseAt) })
      : i.releaseAt && !future ? (i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.soon'))
      : words ? t('sp.soonOn', { date: words })
      : i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.noDate');
    const nf = new Intl.NumberFormat(locale());
    const score = i.score != null ? t('sp.score', { label: i.scoreLabel || t('det.reviews'), p: i.score, n: nf.format(i.scoreCount) }) : i.comingSoon ? null : t('sp.noScore');
    const ru = i.ru.interface || i.ru.voice || i.ru.subtitles
      ? t('sp.ru') + ': ' + [i.ru.interface && t('sp.ruI'), i.ru.voice && t('sp.ruV'), i.ru.subtitles && t('sp.ruS')].filter(Boolean).join(', ') : t('sp.ruNone');
    const deck = i.deck ? t('sp.deck', { s: t(DECK_KEY[i.deck]) }) : null;
    const pad = i.controller ? t(i.controller === 'full' ? 'sp.pad.full' : 'sp.pad.partial') : null;
    facts.append(...line(date, score), ...line(ru, deck), ...line(pad, i.languageCount ? t('sp.langs', { n: i.languageCount }) : null));
    const names = [...i.genres, ...i.tags.filter((x) => !i.genres.includes(x))].slice(0, 6);
    chips.append(...names.map((n) => chip(n)));
  }

  // The second screen is the shared details view.
  let relToken = 0;
  async function openDetails() {
    if (inDetails || !page || state.screen !== 'storepage' || !String(page.key).startsWith('steam:')) return;
    inDetails = true;
    root.classList.add('det');
    app.dataset.details = '1';
    rows.forEach((r) => r.el.classList.remove('is-focus'));
    main.classList.remove('is-focus');
    more.classList.remove('is-focus');
    det.setExtras(null);
    det.setPrices(priceHistory(page));
    det.open({ id: page.key });
    const my = ++relToken, key = page.key;
    try { const rel = await api.shopRelated(key, lang()); if (my === relToken) det.setExtras(rel, false, page.title); }
    catch (e) { console.error(e); if (my === relToken) det.setExtras(null, true); }
  }
  function closeDetails() {
    if (!inDetails) return;
    inDetails = false;
    relToken++;
    root.classList.remove('det');
    delete app.dataset.details;
    det.reset();
    paintFocus(false);
  }

  function paintHeader() {
    const name = (page && page.title) || state.storePageTitle || '';
    title.textContent = name;
    headName.textContent = name;
    fillStoreFace(headFace, artOf(), name, { fit: false });
    desc.textContent = (page && page.description) || '';
    desc.hidden = !desc.textContent;
    fillStoreFace(art, artOf(), name, { fit: true });
    paintMain();
    more.hidden = !page || !pageMenuItems().length;
  }

  let gift = null;   // the game is given away right now: { url, endsAt, epic }
  const isOwned = () => !!(page && page.ownership && page.ownership.owned);
  const readGift = () => { gift = page && !isOwned() ? giveawayOf(state.store, page.key) : null; };

  /** The main button: claim what is free now, otherwise the wishlist (Steam games only: the backend keeps no others). */
  function paintMain() {
    main.hidden = !page || isOwned() || (!gift && !isSteamKey(page.key));
    main.classList.toggle('play', !!gift);
    main.classList.toggle('more', !gift);
    if (page) main.textContent = gift ? t(gift.epic ? 'store.claimEpic' : 'store.takeFree') : t(page.inWishlist ? 'store.removeWish' : 'store.addWish');
    note.hidden = !gift;
    if (gift) note.textContent = [t('store.free0'), gift.endsAt ? untilText(gift.endsAt) : null].filter(Boolean).join(', ');
  }
  const runMain = () => (gift ? openExternal(gift.url) : doWish());

  function focusRow(i, scrollIt = true) {
    if (i < -2 || i >= rows.length) return;
    fresh = false;
    f = i;
    if (i >= 0) lastRight = i;
    paintFocus(scrollIt);
  }
  function paintFocus(scrollIt) {
    rows.forEach((r, i) => r.el.classList.toggle('is-focus', i === f));
    main.classList.toggle('is-focus', f === -1 && !main.hidden);
    more.classList.toggle('is-focus', f === -2 && !more.hidden);
    if (scrollIt && f >= 0 && rows[f]) reveal(rows[f].el);
  }

  // The "..." menu: wishlist, ignore, the store site.
  function pageMenuItems() {
    if (!page) return [];
    const own = page.ownership && page.ownership.owned, steam = isSteamKey(page.key);
    const list = [];
    if (!own && steam) {
      list.push({ label: page.inWishlist ? t('store.removeWish') : t('store.addWish'), run: () => doWish() });
      list.push({ label: page.ignored ? t('store.menu.unignore') : t('store.menu.ignore'), run: () => toggleIgnored() });
    }
    const u = storeUrl(page.key);
    if (u) list.push({ label: t('store.menu.web'), run: () => openExternal(u) });
    return list;
  }
  function openPageMenu() {
    const items = pageMenuItems();
    if (items.length) openMenu(more, items);
  }
  async function toggleIgnored() {
    if (!page) return;
    const p = page, on = !p.ignored;
    if (await ignoreItem(p.key, on)) { p.ignored = on; toast(t(on ? 'store.ignored' : 'store.unignored')); }
  }

  async function doWish() {
    if (!page) return;
    const p = page;
    const show = () => { if (page === p) { paintHeader(); build(f); } };   // another page may be open meanwhile
    p.inWishlist = await toggleWish(p.key, p.title, p.inWishlist, { target: p.target, onback: (target) => { p.inWishlist = true; p.target = target; show(); } });
    if (!p.inWishlist) p.target = null;
    show();
  }

  // The first focus is the main button (claim, wishlist). A wished game starts on its first price: a second press may not take it off the list.
  // Re-checked when the hardware block lands, until the user moves.
  let fresh = false;
  function settleFirst() {
    if (!rows.length && main.hidden && more.hidden) return;
    const wished = !gift && page && page.inWishlist && rows.length;
    f = !main.hidden && !wished ? -1 : rows.length ? 0 : !more.hidden ? -2 : 0;
    paintFocus(false);
  }

  // Art of the tile the page was opened from: epic and gog pages have no art addresses of their own.
  let seed = null;
  const artOf = () => (page ? [page.image, page.hero] : []).concat(seed ? [seed.cover, seed.hero] : []);

  let loadingFailed = false;
  async function load() {
    const key = state.storePageKey;
    if (!key) return;
    // the tile's art, else the backdrop it set (epic / gog), else Steam's standard addresses, so the previous backdrop never shows
    const app = /^steam:(\d+)$/.exec(key);
    seed = (state.storePageArt && state.storePageArt.key === key ? state.storePageArt : null) || (/^(epic|gog):/.test(key) && state.backdrop ? state.backdrop : null)
      || (app ? { cover: `https://cdn.akamai.steamstatic.com/steam/apps/${app[1]}/header.jpg`, hero: `https://cdn.akamai.steamstatic.com/steam/apps/${app[1]}/library_hero.jpg` } : null);
    if (seed) setBackdrop({ key, hero: seed.hero || seed.cover, image: seed.cover || seed.hero });
    const my = ++token;
    page = null; gift = null; hw = null; hwOpen = false; loadingFailed = false; regOpen = false; lastRight = 0;
    peek.style.display = 'none';
    closeDetails();
    paintHeader(); paintInfo(); build(0);
    let p = null;
    try { p = await api.shopPage(key, state.storePageTitle, lang()); } catch (e) { console.error(e); }
    if (my !== token) return;
    page = p; loadingFailed = !p;
    readGift();
    if (p && !state.store) loadStore();   // opened from elsewhere: the giveaways are not known yet
    peek.style.display = p && String(p.key).startsWith('steam:') ? '' : 'none';   // the second screen is Steam-only
    paintHeader(); paintInfo();
    build(0);
    fresh = true; settleFirst();
    if (p) setBackdrop({ key: p.key, hero: p.hero || p.image || (seed && (seed.hero || seed.cover)), image: p.image || (seed && (seed.cover || seed.hero)) });
    if (p && String(p.key).startsWith('steam:')) {
      api.shopHardware(key, storeLang()).then((r) => { if (my === token && r) { hw = r; build(f); if (fresh) settleFirst(); } }).catch(() => {});
    }
    if (state.screen === 'storepage') enter([...blocks.children].slice(0, 6), 0);
  }

  subscribe((keys) => {
    if (keys.has('store') && page && state.screen === 'storepage') {
      const was = JSON.stringify(gift);
      readGift();
      if (JSON.stringify(gift) !== was) { paintHeader(); build(f); if (fresh) settleFirst(); }
    }
    if (keys.has('screen') && state.screen !== 'storepage') closeDetails();
    if (keys.has('storePageKey') || (keys.has('screen') && state.screen === 'storepage')) {
      if (state.screen === 'storepage' && (keys.has('storePageKey') || !page || page.key !== state.storePageKey)) load();
    }
  });

  onNetworkBack(() => { if (state.screen === 'storepage' && loadingFailed) load(); });
  // bought meanwhile: the page stays as it is, only its first row becomes Install
  onBought(async () => {
    const my = token, was = page;
    if (state.screen !== 'storepage' || !was || (was.ownership && was.ownership.owned)) return;
    let p = null;
    try { p = await api.shopPage(was.key, state.storePageTitle, lang()); } catch (e) { console.warn(e); }
    if (my !== token || page !== was || !p || !p.ownership || !p.ownership.owned) return;
    page = p; readGift();
    paintHeader(); build(0); settleFirst();
  });

  const self = {
    open: load,
    inDetails: () => inDetails,
    leaveInfo() { if (!inDetails) return false; closeDetails(); return true; },
    atBottom: () => right.scrollTop + right.clientHeight >= right.scrollHeight - 4,
    atTop: () => !inDetails && right.scrollTop <= 2,
    wheel(dir) { if (inDetails) return det.command(dir > 0 ? 'down' : 'up'); if (dir > 0 && right.scrollTop + right.clientHeight >= right.scrollHeight - 4) openDetails(); return true; },
    command(cmd) {
      fresh = false;
      if (inDetails) {
        if (cmd === 'back') { if (!det.command('back')) closeDetails(); return true; }
        return det.command(cmd) || true;
      }
      switch (cmd) {
        case 'up': if (f > 0) focusRow(f - 1); return true;
        case 'down':
          if (f < 0) { if (rows.length) focusRow(lastRight); else openDetails(); }
          else if (f >= rows.length - 1) openDetails();      // past the last row: the second screen
          else focusRow(f + 1);
          return true;
        case 'left':
          if (f === -2 && !main.hidden) focusRow(-1);
          else if (f >= 0) { const b = !main.hidden ? -1 : !more.hidden ? -2 : null; if (b != null) focusRow(b); }
          return true;
        case 'right':
          if (f === -1 && !more.hidden) focusRow(-2);
          else if (f < 0 && rows.length) focusRow(Math.min(lastRight, rows.length - 1));
          return true;
        case 'first': focusRow(rows.length ? 0 : -1); return true;
        case 'last': focusRow(rows.length - 1); return true;
        case 'accept': if (f === -1) runMain(); else if (f === -2) openPageMenu(); else rows[f] && rows[f].activate(); return true;
        case 'menu': openPageMenu(); return true;
        case 'back': leavePage(state.storeFrom || 'store'); return true;
        default: return false;
      }
    },
  };
  return self;
}
