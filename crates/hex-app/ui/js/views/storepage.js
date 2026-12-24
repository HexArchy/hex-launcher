// Store game page. Left: art, title, three facts, the main button (play or install, claim, wishlist). Right: rows of prices and "will it run".
// Nothing is bought here: an offer row opens the seller's page.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, leavePage, subscribe, isChild } from '../state.js';
import { t, lang } from '../i18n.js';
import { play } from '../actions.js';
import { fillStoreFace, ownedText } from '../parts/storecard.js';
import { priceHistory } from '../parts/pricehistory.js';
import { priceLine, plainPrice, moneyText, ageText, dateYearText, dateText, untilText } from '../parts/priceline.js';
import { releaseWords } from '../parts/release.js';
import { openExternal, toggleWish, setBackdrop, openStorePage, openTargetMenu, storeUrl, isSteamKey, onBought, loadStore } from '../shop.js';
import { giveawayOf, offersOf } from '../storeoffers.js';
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
  const note = h('p', { class: 'spnote', hidden: true });   // one line above the buttons: free until when, or that it is yours
  const main = h('button', { class: 'spwish more ringable', type: 'button', onclick: () => runMain() });   // the one thing to do here
  const more = h('button', { class: 'spmore more ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => openPageMenu() }, ico('dots'));
  const btns = h('div', { class: 'spbtns' }, main, more);
  const facts = h('div', { class: 'spfacts' });
  const left = h('div', { class: 'spleft' }, art, title, facts, desc, note, btns);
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

  let page = null, token = 0, moreOpen = false, hw = null, hwOpen = false;
  let rows = [];             // focusable rows of the right column: { el, activate }
  let f = 0;                 // focused row; -1 = the main button, -2 = "..." button
  let lastRight = 0;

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
  /** Arrow down: a menu, or more of this page folds open below. */
  const chev = (on) => h('span', { class: 'schev' + (on ? ' open' : '') }, ico('chevron'));
  /** One offer: who sells it, one quiet line for a seller of keys, the price. */
  function offerRow(o) {
    const bits = [], region = accountRegion();
    if (o.provider === 'plati') bits.push(PROVIDER.plati, t(TYPE_KEY[o.type] || 'store.typeKey'));
    if (o.seller) bits.push(t('store.sellerGood', { p: Math.round(o.seller.goodShare * 100) }));
    // the region matters only when it is not known to fit
    if (o.provider === 'plati' && !(o.regions || []).includes(region)) bits.push((o.regions || []).length ? t('store.regionsOf', { r: o.regions.slice(0, 3).join(', ') }) : t('store.regionUnknown'));
    if (o.price.stale) bits.push(ageText(o.price.fetchedAt));
    const name = (o.seller && o.seller.name) || PROVIDER[o.provider] || o.provider;
    return rowBtn('soffer', [
      h('span', { class: 'srow-l' }, h('b', { class: 'sotitle' }, name), bits.length ? h('span', { class: 'sdim' }, bits.join(' · ')) : null),
      h('span', { class: 'srow-r sval' }, priceLine(honest(o).price), h('span', { class: 'schev', 'aria-hidden': 'true' }, '↗')),
    ], () => openExternal(o.url));
  }

  const accountRegion = () => (page.settings && page.settings.region) || (state.shopSettings && state.shopSettings.region) || 'RU';
  // Steam's own discount is not repeated when Hex knows it is not one
  const honest = (o) => (page.inflated && o.provider === 'steam' ? { ...o, price: plainPrice(o.price) } : o);

  /** What the price has been, in one line. */
  function pastText() {
    const seen = (page.history || [])[0];
    if (!page.steam) return '';
    const verdict = page.inflated ? 'store.usualPrice' : page.verdict === 'atLow' ? 'store.atLow' : page.verdict === 'goodPrice' ? 'store.goodPrice' : null;
    const past = page.low ? t('store.seenLow', { price: moneyText(page.low), date: page.lowAt ? dateText(page.lowAt) : '' }) : seen ? t('store.histOne', { date: dateText(seen.at) }) : null;
    return [verdict && t(verdict), past].filter(Boolean).join('. ');
  }

  /** All prices in one list: the best one, Steam, the other stores; more sellers of keys fold open below one row. */
  function pricesBlock() {
    const { first, more } = offersOf(page);
    const kids = first.map(offerRow);
    if (!first.length) kids.push(info(t(notOut() ? 'store.notReleased' : 'store.priceLater'), 'sdim'));
    if (more.length === 1) kids.push(offerRow(more[0]));
    else if (more.length) {
      kids.push(rowBtn('sfold', [h('span', { class: 'srow-l' }, h('b', null, t('store.moreOffers', { n: more.length }))), h('span', { class: 'srow-r' }, chev(moreOpen))], () => { moreOpen = !moreOpen; build(f); }));
      if (moreOpen) {
        kids.push(...more.map(offerRow));
        if (page.plati.hiddenCount > 0) kids.push(info(t('store.hiddenOffers', { n: page.plati.hiddenCount }), 'sdim'));
      }
    }
    if (page.inWishlist && page.steam) kids.push(targetRow());
    const past = pastText();
    if (past) kids.push(info(past, 'sdim'));
    if (first.concat(moreOpen ? more : []).some((o) => o.price.approx)) kids.push(info(t('store.rates', { date: page.ratesDate || '' }), 'sdim'));
    return section(t('store.prices'), ...kids);
  }

  // Opens the menu of ready-made target prices.
  function targetRow() {
    const t0 = page.target;
    return rowBtn('starget', [
      h('span', { class: 'srow-l' }, h('b', null, t('store.targetTitle')), t0 ? null : h('span', { class: 'sdim' }, t('store.targetHint'))),
      h('span', { class: 'srow-r sval' }, h('span', null, t0 ? moneyText(t0) : t('store.targetNone')), chev(false)),
    ], () => {
      const p = page;
      openTargetMenu({ key: p.key, title: p.title, priceNow: p.steam.price, target: t0 }, rows.find((r) => r.el.classList.contains('starget')).el, (target) => { p.target = target; if (page === p) build(f); });
    });
  }

  // Will it run here: one sentence, the published requirements behind it. Nothing when the game is installed or was played here.
  function hwBlock() {
    if (!hw) return null;
    const full = fitDetails(hw), text = h('b', null, withCloud(fitText(hw), hw));
    const row = full
      ? rowBtn('sreq', [h('span', { class: 'srow-l' }, text), h('span', { class: 'srow-r' }, chev(hwOpen))], () => { hwOpen = !hwOpen; build(f); if (hwOpen) showSection(); })
      : h('p', { class: 'sinfo' }, text);
    return section(fitTitle(), row, hwOpen ? full : null);
  }

  // the opened text is read without a step: its section goes to the top of the column
  function showSection() {
    const s = rows[f] && rows[f].el.closest('.sblock');
    if (s) right.scrollTo({ top: s.offsetTop - 40 * unitPx(), behavior: document.documentElement.classList.contains('reduce-motion') ? 'auto' : 'smooth' });
  }

  function build(keepRow = 0) {
    rows = [];
    const kids = [];
    if (!page) {
      const e = emptyState(loadingFailed ? { title: t('store.pageFail'), hint: t('store.offlineHint'), acts: [{ label: t('cat.retry'), run: load }] } : { title: t('store.loading'), wait: true });
      for (const el of e.btns) { rows.push({ el, activate: load }); el.addEventListener('pointerenter', () => focusRow(0, false)); }
      blocks.replaceChildren(e.el);
      return;
    }
    if (!isOwned() && !gift) kids.push(pricesBlock());   // nothing to buy when it is yours or costs nothing
    const hwb = hwBlock();
    if (hwb) kids.push(hwb);
    blocks.replaceChildren(...kids);
    f = Math.max(-1, Math.min(rows.length - 1, keepRow));
    paintFocus(false);
  }

  // Three lines from page.info: when it came out, how it is liked, Russian. The rest is on the second screen.
  function paintInfo() {
    const i = page && page.info;
    facts.replaceChildren();
    facts.hidden = !i;
    if (!i) return;
    // always show a release line: the date, the studio's own wording ("Q4 2026"), or "not announced"
    const words = releaseWords(i), future = !!words;
    const date = i.releaseAt && !i.comingSoon && !future ? t('sp.released', { date: dateYearText(i.releaseAt) })
      : i.releaseAt && !future ? (i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.soon'))
      : words ? t('sp.soonOn', { date: words })
      : i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.noDate');
    const score = i.score != null ? t('sp.liked', { label: i.scoreLabel || t('det.reviews'), p: i.score }) : i.comingSoon ? null : t('sp.noScore');
    const ru = i.ru.interface || i.ru.voice || i.ru.subtitles
      ? t('sp.ru') + ': ' + [i.ru.interface && t('sp.ruI'), i.ru.voice && t('sp.ruV'), i.ru.subtitles && t('sp.ruS')].filter(Boolean).join(', ') : t('sp.ruNone');
    facts.append(...[date, score, ru].filter(Boolean).map((x) => h('p', { class: 'spfact' }, x)));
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
    desc.textContent = (page && !isSteamKey(page.key) && page.description) || '';   // a Steam game tells it on its second screen
    desc.hidden = !desc.textContent;
    fillStoreFace(art, artOf(), name, { fit: true });
    paintMain();
    more.hidden = !page || !pageMenuItems().length;
  }

  let gift = null;   // the game is given away right now: { url, endsAt, epic }
  const isOwned = () => !!(page && page.ownership && page.ownership.owned);
  const readGift = () => { gift = page && !isOwned() ? giveawayOf(state.store, page.key) : null; };

  /** The main button: play or install what is yours, claim what is free now, otherwise the wishlist (Steam games only: the backend keeps no others). */
  function paintMain() {
    const own = isOwned(), white = own || !!gift;
    main.hidden = !page || (!white && !isSteamKey(page.key));
    main.classList.toggle('play', white);
    main.classList.toggle('more', !white);
    if (page) main.textContent = own ? t(page.ownership.installed ? 'play.play' : 'play.install') : gift ? t(gift.epic ? 'store.claimEpic' : 'store.takeFree') : t(page.inWishlist ? 'store.removeWish' : 'store.addWish');
    note.hidden = !white;
    note.classList.toggle('quiet', own);
    if (own) note.textContent = ownedText(page);
    else if (gift) note.textContent = [t('store.free0'), gift.endsAt ? untilText(gift.endsAt) : null].filter(Boolean).join(', ');
  }
  const runMain = () => (isOwned() ? play(page.ownership.gameId) : gift ? openExternal(gift.url) : doWish());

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

  // The "..." menu: wishlist, ignore, the store site, a key bought elsewhere.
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
    if (!own && !isChild()) list.push({ label: t('rk.place'), run: () => set({ overlay: 'search', overlayAt: { paste: true } }) });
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

  // The first focus is the main button. A wished game starts on its first price: a second press may not take it off the list.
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
    page = null; gift = null; hw = null; hwOpen = false; loadingFailed = false; moreOpen = false; lastRight = 0;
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
  // bought meanwhile: the page stays, its main button becomes Install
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
