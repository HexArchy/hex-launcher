// Store game page. Left: art, title, wishlist button. Right: five blocks as focusable rows, top to bottom:
// 1 ownership, 2 best price for the user's region, 3 Steam price + local yearly low, 4 plati.ru offers (+ official stores), 5 other Steam regions (reference).
// Nothing is bought here: every offer row opens the seller's page in the browser.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { t } from '../i18n.js';
import { play } from '../actions.js';
import { fillStoreFace } from '../parts/storecard.js';
import { priceLine, moneyText, ageText } from '../parts/priceline.js';
import { openExternal, toggleWish, setBackdrop } from '../shop.js';

const TYPE_KEY = { key: 'store.typeKey', gift: 'store.typeGift', official: 'store.typeOfficial' };
const STORE_NAME = { gog: 'GOG', epic: 'Epic Games Store', ea: 'EA', ubisoft: 'Ubisoft Store', xbox: 'Xbox' };
const PROVIDER = { steam: 'Steam', gog: 'GOG', plati: 'plati.ru' };

export function mountStorePage(root) {
  const art = h('span', { class: 'spart' });
  const title = h('h1', { class: 'sptitle' });
  const desc = h('p', { class: 'spdesc' });
  const wish = h('button', { class: 'spwish more ringable', type: 'button', onclick: () => doWish() });
  const left = h('div', { class: 'spleft' }, art, title, desc, wish);
  const blocks = h('div', { class: 'spblocks' });
  const right = h('div', { class: 'spright' }, blocks);
  root.append(left, right);

  let page = null, token = 0, regOpen = false;
  let rows = [];             // focusable rows of the right column: { el, activate }
  let f = 0;                 // focused row; -1 = the wishlist button
  let lastRight = 0;

  const age = (price) => h('span', { class: 'sage' + (price && price.stale ? ' stale' : '') }, price ? ageText(price.fetchedAt) : '');

  // ---- block builders (each pushes its focusable rows into `rows` in reading order)
  function rowBtn(cls, children, activate) {
    const el = h('button', { class: 'srow ringable ' + cls, type: 'button', tabindex: '-1', onclick: () => { focusRow(rows.findIndex((r) => r.el === el), false); activate(); } }, children);
    el.addEventListener('pointerenter', () => focusRow(rows.findIndex((r) => r.el === el), false));
    rows.push({ el, activate });
    return el;
  }
  const info = (text, cls = '') => h('p', { class: 'sinfo ' + cls }, text);
  const section = (heading, ...kids) => h('section', { class: 'sblock' }, heading ? h('h2', null, heading) : null, ...kids);
  const chip = (text, cls = '') => h('i', { class: 'schip ' + cls }, text);

  function ownedBlock() {
    const own = page.ownership;
    const label = own.installed ? t('play.play') : t('play.install');
    return section(null, rowBtn('sown-row', [
      h('span', { class: 'srow-l' }, h('span', { class: 'sck' }, ico('check')), h('b', null, t('store.owned')), h('span', { class: 'sdim' }, t('store.ownedHint'))),
      h('span', { class: 'srow-r' }, h('b', { class: 'sbtn' }, label)),
    ], () => own.gameId && play(own.gameId)));
  }

  function offerRow(o, { plati = false } = {}) {
    const bits = [];
    if (o.seller) {
      bits.push(o.seller.name, t('store.sellerGood', { p: Math.round(o.seller.goodShare * 100) }), t('store.sold', { n: o.seller.sold }));
    }
    if (plati) bits.push(o.regions && o.regions.length ? t('store.regionsOf', { r: o.regions.join(', ') }) : t('store.regionUnknown'));
    return rowBtn('soffer' + (o.price.stale ? ' stale' : ''), [
      h('span', { class: 'srow-l' }, h('span', { class: 'sline1' }, chip(t(TYPE_KEY[o.type] || 'store.typeKey')), h('b', { class: 'sotitle' }, plati ? o.title : (PROVIDER[o.provider] || o.provider))),
        bits.length ? h('span', { class: 'sdim' }, bits.join('  ·  ')) : null),
      h('span', { class: 'srow-r' }, priceLine(o.price), h('span', { class: 'sdim' }, plati ? t('store.openPlati') : t('store.openStore')), age(o.price)),
    ], () => openExternal(o.url));
  }

  function bestBlock() {
    const b = page.best;
    const region = (page.settings && page.settings.region) || (state.shopSettings && state.shopSettings.region) || 'RU';
    if (!b) return section(t('store.best'), info(t('store.noBest', { region }), 'sdim'));
    return section(t('store.best'), offerRow(b, { plati: b.provider === 'plati' }));
  }

  function steamBlock() {
    const region = (page.settings && page.settings.region) || 'RU';
    const kids = [];
    if (page.steam) kids.push(offerRow(page.steam));
    else kids.push(info(t('store.noData'), 'sdim'));
    const line = [];
    if (page.low) line.push(h('span', null, t('store.yearLow', { price: moneyText(page.low) })));
    else line.push(h('span', { class: 'sdim' }, t('store.noHistory')));
    if (page.verdict === 'goodPrice' || page.verdict === 'atLow') line.push(chip(t(page.verdict === 'atLow' ? 'store.atLow' : 'store.goodPrice'), 'sgood'));
    kids.push(h('div', { class: 'sverdict' }, line));
    return section(t('store.steamPrice', { region }), ...kids);
  }

  // owned game: plain text only, nothing to buy or open
  function refBlock() {
    const kids = [];
    if (page.steam) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('b', null, t('store.steamPrice', { region: (page.settings && page.settings.region) || 'RU' }))), h('span', { class: 'srow-r' }, priceLine(page.steam.price))));
    if (page.low) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('span', null, t('store.yearLow', { price: moneyText(page.low) })))));
    if (!kids.length) kids.push(info(t('store.noData'), 'sdim'));
    return section(t('store.sec.reference'), ...kids);
  }

  function platiBlock() {
    const pl = page.plati || { offers: [], hiddenCount: 0, note: 'noData' };
    const kids = [];
    if (pl.note === 'ok' && pl.offers.length) pl.offers.forEach((o) => kids.push(offerRow(o, { plati: true })));
    else kids.push(info(pl.note === 'ok' ? t('store.platiNone') : t('store.platiNoData'), 'sdim'));
    if (pl.hiddenCount > 0) kids.push(info(t('store.hiddenOffers', { n: pl.hiddenCount }), 'sdim small'));
    return section(t('store.platiTitle'), ...kids);
  }

  function officialBlock() {
    const list = (page.official || []).filter((x) => x.store !== 'epic' || x.offer || x.note);
    if (!list.length) return null;
    const kids = list.map((x) => (x.offer
      ? offerRow(x.offer)
      : h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('b', null, STORE_NAME[x.store] || x.store)), h('span', { class: 'srow-r sdim' }, t('store.noData')))));
    return section(t('store.official'), ...kids);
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

  const regionName = (code) => { try { return new Intl.DisplayNames([document.documentElement.lang || 'ru'], { type: 'region' }).of(code) + ' (' + code + ')'; } catch { return code; } };

  const anyApprox = () => [page.best, page.steam, ...((page.plati && page.plati.offers) || [])].some((o) => o && o.price && o.price.approx);

  function build(keepRow = 0) {
    rows = [];
    const kids = [];
    if (!page) {
      kids.push(info(loadingFailed ? t('store.pageFail') : t('store.loading'), 'sdim'));
      blocks.replaceChildren(...kids);
      return;
    }
    const owned = page.ownership && page.ownership.owned;
    if (owned) {
      kids.push(ownedBlock());
      kids.push(refBlock());
    }
    if (!owned) {
      kids.push(bestBlock(), steamBlock(), platiBlock());
      const off = officialBlock();
      if (off) kids.push(off);
      const reg = regionsBlock();
      if (reg) kids.push(reg);
      if (anyApprox()) kids.push(info(t('store.rates', { date: page.ratesDate || '' }), 'sdim small'));
    }
    blocks.replaceChildren(...kids);
    f = Math.max(-1, Math.min(rows.length - 1, keepRow));
    paintFocus(false);
  }

  function paintHeader() {
    const name = (page && page.title) || state.storePageTitle || '';
    title.textContent = name;
    desc.textContent = (page && page.description) || '';
    desc.hidden = !desc.textContent;
    fillStoreFace(art, page ? page.image || page.hero : null, name);
    const own = page && page.ownership && page.ownership.owned;
    wish.hidden = !page || !!own;
    wish.textContent = page && page.inWishlist ? t('store.removeWish') : t('store.addWish');
  }

  function focusRow(i, scrollIt = true) {
    if (i < -1 || i >= rows.length) return;
    f = i;
    if (i >= 0) lastRight = i;
    paintFocus(scrollIt);
  }
  function paintFocus(scrollIt) {
    rows.forEach((r, i) => r.el.classList.toggle('is-focus', i === f));
    wish.classList.toggle('is-focus', f === -1 && !wish.hidden);
    if (scrollIt && f >= 0 && rows[f]) rows[f].el.scrollIntoView({ block: 'nearest' });
  }

  async function doWish() {
    if (!page) return;
    const on = await toggleWish(page.key, page.title, page.inWishlist);
    page.inWishlist = on;
    paintHeader();
  }

  let loadingFailed = false;
  async function load() {
    const key = state.storePageKey;
    if (!key) return;
    const my = ++token;
    page = null; loadingFailed = false; regOpen = false; lastRight = 0;
    paintHeader(); build(0);
    let p = null;
    try { p = await api.shopPage(key, state.storePageTitle); } catch (e) { console.error(e); }
    if (my !== token) return;
    page = p; loadingFailed = !p;
    paintHeader();
    build(0);
    if (p) setBackdrop({ key: p.key, hero: p.hero || p.image, image: p.image });
    if (state.screen === 'storepage') enter([...blocks.children].slice(0, 6), 0);
  }

  subscribe((keys) => {
    if (keys.has('storePageKey') || (keys.has('screen') && state.screen === 'storepage')) {
      if (state.screen === 'storepage' && (keys.has('storePageKey') || !page || page.key !== state.storePageKey)) load();
    }
  });

  return {
    open: load,
    atTop: () => right.scrollTop <= 2,
    command(cmd) {
      switch (cmd) {
        case 'up': if (f > 0) focusRow(f - 1); return true;
        case 'down': if (f === -1) focusRow(lastRight); else focusRow(f + 1); return true;
        case 'left': if (!wish.hidden) focusRow(-1); return true;
        case 'right': if (f === -1 && rows.length) focusRow(Math.min(lastRight, rows.length - 1)); return true;
        case 'first': focusRow(rows.length ? 0 : -1); return true;
        case 'last': focusRow(rows.length - 1); return true;
        case 'accept': if (f === -1) doWish(); else rows[f] && rows[f].activate(); return true;
        case 'menu': return true;
        case 'back': set({ screen: state.storeFrom || 'store' }); return true;
        default: return false;
      }
    },
  };
}
