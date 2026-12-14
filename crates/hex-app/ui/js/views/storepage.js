// Store game page. Left: art, title, wishlist button. Right: five blocks as focusable rows, top to bottom:
// 1 ownership, 2 best price for the user's region, 3 Steam price + local yearly low, 4 plati.ru offers (+ official stores), 5 other Steam regions (reference).
// Nothing is bought here: every offer row opens the seller's page in the browser.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe } from '../state.js';
import { t, plural } from '../i18n.js';
import { play } from '../actions.js';
import { fillStoreFace } from '../parts/storecard.js';
import { priceLine, moneyText, ageText, dateYearText } from '../parts/priceline.js';
import { openExternal, toggleWish, setBackdrop, openStorePage, openTargetMenu, storeUrl, isSteamKey } from '../shop.js';
import { openMenu } from '../parts/menu.js';
import { ignoreItem } from '../catalog.js';
import { toast } from '../parts/toast.js';
import { createDetails } from './details.js';
import { lang } from '../i18n.js';
import { dateText } from '../parts/priceline.js';
import { reveal } from '../nav.js';

const TYPE_KEY = { key: 'store.typeKey', gift: 'store.typeGift', official: 'store.typeOfficial' };
const PROVIDER = { steam: 'Steam', gog: 'GOG', epic: 'Epic Games Store', plati: 'plati.ru' };

export function mountStorePage(root) {
  const art = h('span', { class: 'spart' });
  const title = h('h1', { class: 'sptitle' });
  const desc = h('p', { class: 'spdesc' });
  const wish = h('button', { class: 'spwish more ringable', type: 'button', onclick: () => doWish() });
  const more = h('button', { class: 'spmore more ringable', type: 'button', 'aria-label': t('play.more'), onclick: () => openPageMenu() }, ico('dots'));
  const btns = h('div', { class: 'spbtns' }, wish, more);
  const facts = h('div', { class: 'spfacts' });
  const chips = h('div', { class: 'spchips' });
  const left = h('div', { class: 'spleft' }, art, title, facts, chips, desc, btns);
  const blocks = h('div', { class: 'spblocks' });
  const right = h('div', { class: 'spright' }, blocks);
  // the second screen keeps a small tile and the game title on top, exactly like the library page does (.ptop)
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

  let page = null, token = 0, regOpen = false, hw = null;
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
  const notOut = () => !!(page && page.info && page.info.comingSoon);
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
    else kids.push(info(t(notOut() ? 'store.notReleased' : 'store.priceLater'), 'sdim'));
    const line = [];
    if (page.low) line.push(h('span', null, t('store.yearLow', { price: moneyText(page.low) })));
    else line.push(h('span', { class: 'sdim' }, t('store.noHistory')));
    if (page.verdict === 'goodPrice' || page.verdict === 'atLow') line.push(chip(t(page.verdict === 'atLow' ? 'store.atLow' : 'store.goodPrice'), 'sgood'));
    kids.push(h('div', { class: 'sverdict' }, line));
    if (page.inWishlist && page.steam) kids.push(targetRow());
    const chart = historyChart();
    if (chart) kids.push(chart);
    return section(t('store.steamPrice', { region }), ...kids);
  }

  // "Ждать ≤ N": opens the menu of ready-made targets (no typing)
  function targetRow() {
    const t0 = page.target;
    const money = page.steam && page.steam.price.money;
    const hit = t0 && money && t0.currency === money.currency && money.minor <= t0.minor;
    return rowBtn('starget', [
      h('span', { class: 'srow-l' }, h('b', null, t0 ? t('store.targetNote', { price: moneyText(t0) }) : t('store.targetSet0')), h('span', { class: 'sdim' }, hit ? t('store.targetReached') : t('store.targetHint'))),
      h('span', { class: 'srow-r sdim' }, h('span', { class: 'schev' }, ico('chevron'))),
    ], () => openTargetMenu({ key: page.key, title: page.title, priceNow: page.steam.price, target: t0 }, rows.find((r) => r.el.classList.contains('starget')).el));
  }

  // price history (only wishlist games collect it): a plain line chart, white on grey
  function historyChart() {
    const pts = page.history || [];
    const cur = page.historyCurrency;
    if (!page.inWishlist || pts.length < 2 || !cur) return null;
    const W = 900, H = 260, P = 18;
    const lo = Math.min(...pts.map((p) => p.minor), page.target ? page.target.minor : Infinity), hi = Math.max(...pts.map((p) => p.minor));
    const t0 = pts[0].at, t1 = pts[pts.length - 1].at, now = Math.max(t1, Date.now() / 1000);
    const span = Math.max(1, now - t0), range = Math.max(1, hi - lo);
    const X = (at) => P + ((at - t0) / span) * (W - 2 * P), Y = (m) => H - P - ((m - lo) / range) * (H - 2 * P);
    // a price holds until the next change: step line, extended to "now"
    let d = `M${X(pts[0].at).toFixed(1)} ${Y(pts[0].minor).toFixed(1)}`;
    for (let i = 1; i < pts.length; i++) d += ` H${X(pts[i].at).toFixed(1)} V${Y(pts[i].minor).toFixed(1)}`;
    d += ` H${X(now).toFixed(1)}`;
    const NS = 'http://www.w3.org/2000/svg';
    const el = (n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return e; };
    const svg = el('svg', { viewBox: `0 0 ${W} ${H}`, class: 'schart', role: 'img', 'aria-label': t('store.history') });
    if (page.target) svg.append(el('line', { x1: P, x2: W - P, y1: Y(page.target.minor), y2: Y(page.target.minor), class: 'tg' }));
    svg.append(el('path', { d, class: 'ln' }));
    const last = pts[pts.length - 1];
    svg.append(el('circle', { cx: X(now), cy: Y(last.minor), r: 7, class: 'dot' }));
    const m = (n) => moneyText({ minor: n, currency: cur });
    return section(t('store.history'), h('div', { class: 'schart-box' }, svg,
      h('div', { class: 'schart-l' }, h('span', null, t('store.histLow', { price: m(Math.min(...pts.map((p) => p.minor))) })), h('span', null, t('store.histHigh', { price: m(hi) })),
        h('span', null, t('store.histSince', { date: dateText(t0) })))));
  }

  // this PC next to the requirements: memory is compared, CPU / GPU are shown side by side
  function hwBlock() {
    if (!hw) return null;
    const { pc, min, rec, verdict } = hw;
    const need = min.ramGb || rec.ramGb;
    // optional: a line whose own value is unknown is left out of the row instead of saying "unknown"
    const line = (label, mine, theirs, hideUnknown) => (mine || theirs) ? h('div', { class: 'shw' }, h('b', null, label), h('span', null, mine ? t('store.hwYou', { v: mine }) : hideUnknown ? '' : t('store.hwUnknown')), h('span', { class: 'sdim' }, theirs ? t('store.hwNeed', { v: theirs }) : '')) : null;
    const diskNeed = min.storageGb || rec.storageGb;
    const status = verdict === 'ok' ? t('store.hwOk') : verdict === 'lowRam' ? t('store.hwLow') : verdict === 'lowGpu' ? t('store.hwLowGpu') : verdict === 'lowDisk' ? t('store.hwLowDisk', { n: diskNeed }) : t('store.hwNoVerdict');
    const gb = (n) => (n ? t('store.hwGb', { n }) : null);
    return section(t('store.hwTitle'), h('p', { class: 'sinfo shw-v ' + verdict }, status),
      line(t('store.hwRam'), gb(pc.ramGb), gb(need)),
      line(t('store.hwCpu'), pc.cpu, niceReq(min.cpu || rec.cpu, lang() === 'ru')),
      line(t('store.hwGpu'), pc.gpu ? pc.gpu + (pc.vramGb ? ' · ' + gb(pc.vramGb) : '') : null, niceReq(min.gpu || rec.gpu, lang() === 'ru')),
      diskNeed ? line(t('store.hwDisk'), gb(pc.freeGb), gb(diskNeed), true) : null);
  }

  // owned game: plain text only, nothing to buy or open
  function refBlock() {
    const kids = [];
    if (page.steam) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('b', null, t('store.steamPrice', { region: (page.settings && page.settings.region) || 'RU' }))), h('span', { class: 'srow-r' }, priceLine(page.steam.price))));
    if (page.low) kids.push(h('div', { class: 'srow static' }, h('span', { class: 'srow-l' }, h('span', null, t('store.yearLow', { price: moneyText(page.low) })))));
    if (!kids.length) kids.push(info(t(notOut() ? 'store.notReleased' : 'store.priceLater'), 'sdim'));
    return section(t('store.sec.reference'), ...kids);
  }

  function platiBlock() {
    // no plati.ru block at all when the source is off (the backend sends null); the desktop backend always sends one today
    if (page.plati === null) return null;
    const pl = page.plati || { offers: [], hiddenCount: 0, note: 'noData' };
    // plati.ru switched off (outside the CIS by default): no block, no placeholder
    if (pl.note === 'off') return null;
    const kids = [];
    // the best offer is already shown above: it is not repeated here
    const best = page.best;
    const rest = pl.note === 'ok' ? pl.offers.filter((o) => !(best && best.provider === 'plati' && o.url === best.url)) : [];
    if (rest.length) rest.forEach((o) => kids.push(offerRow(o, { plati: true })));
    else if (pl.note === 'ok' && pl.offers.length) { /* only the best offer: nothing more to list */ }
    else kids.push(info(pl.note === 'ok' ? t('store.platiNone') : t('store.platiNoData'), 'sdim'));
    if (pl.hiddenCount > 0) kids.push(info(t('store.hiddenOffers', { n: pl.hiddenCount }), 'sdim small'));
    return kids.length ? section(t('store.platiTitle'), ...kids) : null;
  }

  // official stores: only the ones that have an offer; nothing at all when none does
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

  const regionName = (code) => { try { return new Intl.DisplayNames([document.documentElement.lang || 'ru'], { type: 'region' }).of(code) + ' (' + code + ')'; } catch { return code; } };

  const anyApprox = () => [page.best, page.steam, ...((page.plati && page.plati.offers) || []), ...(page.official || []).map((x) => x.offer)].some((o) => o && o.price && o.price.approx);

  function build(keepRow = 0) {
    rows = [];
    const kids = [];
    if (!page) {
      kids.push(info(loadingFailed ? t('store.pageFail') : t('store.loading'), 'sdim'));
      blocks.replaceChildren(...kids);
      return;
    }
    const owned = page.ownership && page.ownership.owned;
    // Steam prices switched off in the settings: no Steam block (nor its "no price" line)
    const steamOn = !(page.settings && page.settings.active && page.settings.active.steam === false);
    if (owned) {
      kids.push(ownedBlock());
      if (steamOn) kids.push(refBlock());
    }
    if (!owned) {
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

  // ---- facts (from page.info: genres, score, date, languages, Deck, controller)
  const DECK_KEY = ['sp.deck.0', 'sp.deck.1', 'sp.deck.2', 'sp.deck.3'];
  function paintInfo() {
    const i = page && page.info;
    facts.replaceChildren(); chips.replaceChildren();
    facts.hidden = chips.hidden = !i;
    desc.classList.toggle('short', !!i);
    if (!i) return;
    // each fact stays whole (non-breaking spaces); a line only wraps between facts
    const nb = (x) => String(x).replace(/(?<!,) /g, "\u00a0");
    const line = (...bits) => {
      return bits.filter(Boolean).map((x) => h('p', { class: 'spfact' }, h('span', { class: 'nb' }, nb(x))));
    };
    // a release line is always there: the date, the studio's own wording ("Q4 2026"), or "date not announced"
    const future = i.releaseAt && i.releaseAt * 1000 > Date.now();
    const date = i.releaseAt && !i.comingSoon && !future ? t('sp.released', { date: dateYearText(i.releaseAt) })
      : i.releaseAt && !future ? (i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.soon'))
      : i.releaseAt ? t('sp.soonOn', { date: dateYearText(i.releaseAt) })
      : i.releaseText ? t('sp.soonOn', { date: i.releaseText }) : t('sp.noDate');
    const nf = new Intl.NumberFormat(lang() === 'ru' ? 'ru-RU' : 'en-US');
    const score = i.score != null ? t('sp.score', { label: i.scoreLabel || t('det.reviews'), p: i.score, n: nf.format(i.scoreCount) }) : i.comingSoon ? null : t('sp.noScore');
    const ru = i.ru.interface || i.ru.voice || i.ru.subtitles
      ? t('sp.ru') + ': ' + [i.ru.interface && t('sp.ruI'), i.ru.voice && t('sp.ruV'), i.ru.subtitles && t('sp.ruS')].filter(Boolean).join(', ') : t('sp.ruNone');
    const deck = i.deck ? t('sp.deck', { s: t(DECK_KEY[i.deck]) }) : null;
    const pad = i.controller ? t(i.controller === 'full' ? 'sp.pad.full' : 'sp.pad.partial') : null;
    facts.append(...line(date, score), ...line(ru, deck), ...line(pad, i.languageCount ? t('sp.langs', { n: i.languageCount }) : null));
    const names = [...i.genres, ...i.tags.filter((x) => !i.genres.includes(x))].slice(0, 6);
    chips.append(...names.map((n) => chip(n)));
  }

  // ---- second screen (the shared details view: about, trailers, screenshots, reviews + add-ons, demo, similar games)
  let relToken = 0;
  async function openDetails() {
    if (inDetails || !page || state.screen !== 'storepage' || !String(page.key).startsWith('steam:')) return;
    inDetails = true;
    root.classList.add('det');
    app.dataset.details = '1';
    rows.forEach((r) => r.el.classList.remove('is-focus'));
    wish.classList.remove('is-focus');
    more.classList.remove('is-focus');
    det.setExtras(null);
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
    const own = page && page.ownership && page.ownership.owned;
    wish.hidden = !page || !!own;
    more.hidden = !page || !pageMenuItems().length;
    wish.textContent = page && page.inWishlist ? t('store.removeWish') : t('store.addWish');
  }

  function focusRow(i, scrollIt = true) {
    if (i < -2 || i >= rows.length) return;
    fresh = false;
    f = i;
    if (i >= 0) lastRight = i;
    paintFocus(scrollIt);
  }
  function paintFocus(scrollIt) {
    rows.forEach((r, i) => r.el.classList.toggle('is-focus', i === f));
    wish.classList.toggle('is-focus', f === -1 && !wish.hidden);
    more.classList.toggle('is-focus', f === -2 && !more.hidden);
    if (scrollIt && f >= 0 && rows[f]) reveal(rows[f].el);
  }

  // the "..." menu of the page: wishlist, "не интересует", the store site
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
    const on = await toggleWish(p.key, p.title, p.inWishlist);
    p.inWishlist = on;
    if (!on) { p.target = null; p.history = []; }
    if (page !== p) return;   // another page opened meanwhile: the answer belongs to the old one
    paintHeader();
    build(f);
  }

  // the first focus is the page's primary button (wishlist; for an owned game the Play / Install row), never an offer row
  // (re-checked when the hardware block lands, until the user moves)
  let fresh = false;
  function settleFirst() {
    if (!rows.length && wish.hidden && more.hidden) return;
    f = !wish.hidden ? -1 : rows.length ? 0 : !more.hidden ? -2 : 0;
    paintFocus(false);
  }

  // art of the tile the page was opened from: epic / gog pages have no art addresses of their own, the tile (Free, Wishlist, ...) has
  let seed = null;
  const artOf = () => (page ? [page.image, page.hero] : []).concat(seed ? [seed.cover, seed.hero] : []);

  let loadingFailed = false;
  async function load() {
    const key = state.storePageKey;
    if (!key) return;
    // the tile's own art, else (epic / gog) the backdrop it set, else Steam's standard addresses: the page never shows the previous backdrop
    const app = /^steam:(\d+)$/.exec(key);
    seed = (state.storePageArt && state.storePageArt.key === key ? state.storePageArt : null) || (/^(epic|gog):/.test(key) && state.backdrop ? state.backdrop : null)
      || (app ? { cover: `https://cdn.akamai.steamstatic.com/steam/apps/${app[1]}/header.jpg`, hero: `https://cdn.akamai.steamstatic.com/steam/apps/${app[1]}/library_hero.jpg` } : null);
    if (seed) setBackdrop({ key, hero: seed.hero || seed.cover, image: seed.cover || seed.hero });
    const my = ++token;
    page = null; hw = null; loadingFailed = false; regOpen = false; lastRight = 0;
    peek.style.display = 'none';
    closeDetails();
    paintHeader(); paintInfo(); build(0);
    let p = null;
    try { p = await api.shopPage(key, state.storePageTitle, lang()); } catch (e) { console.error(e); }
    if (my !== token) return;
    page = p; loadingFailed = !p;
    peek.style.display = p && String(p.key).startsWith('steam:') ? '' : 'none';   // the second screen is Steam-only
    paintHeader(); paintInfo();
    build(0);
    fresh = true; settleFirst();
    if (p) setBackdrop({ key: p.key, hero: p.hero || p.image || (seed && (seed.hero || seed.cover)), image: p.image || (seed && (seed.cover || seed.hero)) });
    if (p && String(p.key).startsWith('steam:') && !(p.ownership && p.ownership.owned)) {
      api.shopHardware(key).then((r) => { if (my === token && r) { hw = r; build(f); if (fresh) settleFirst(); } }).catch(() => {});
    }
    if (state.screen === 'storepage') enter([...blocks.children].slice(0, 6), 0);
  }

  subscribe((keys) => {
    if (keys.has('screen') && state.screen !== 'storepage') closeDetails();
    if (keys.has('storePageKey') || (keys.has('screen') && state.screen === 'storepage')) {
      if (state.screen === 'storepage' && (keys.has('storePageKey') || !page || page.key !== state.storePageKey)) load();
    }
  });

  const self = {
    open: load,
    inDetails: () => inDetails,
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
          if (f === -2 && !wish.hidden) focusRow(-1);
          else if (f >= 0) { const b = !wish.hidden ? -1 : !more.hidden ? -2 : null; if (b != null) focusRow(b); }
          return true;
        case 'right':
          if (f === -1 && !more.hidden) focusRow(-2);
          else if (f < 0 && rows.length) focusRow(Math.min(lastRight, rows.length - 1));
          return true;
        case 'first': focusRow(rows.length ? 0 : -1); return true;
        case 'last': focusRow(rows.length - 1); return true;
        case 'accept': if (f === -1) doWish(); else if (f === -2) openPageMenu(); else rows[f] && rows[f].activate(); return true;
        case 'menu': openPageMenu(); return true;
        case 'back': set({ screen: state.storeFrom || 'store' }); return true;
        default: return false;
      }
    },
  };
  return self;
}
// Steam publishes some requirement lines in capitals ("INTEL CORE I5-8400 or AMD RYZEN 3 3300X"): tidy the case, and say "или" in Russian
const REQ_UPPER = new Set(['AMD', 'NVIDIA', 'GPU', 'CPU', 'GTX', 'RTX', 'GT', 'RX', 'HD', 'UHD', 'APU', 'FX', 'XT', 'TI', 'SLI', 'DDR', 'DX', 'GB', 'MB', 'SSE', 'AVX', 'II', 'III', 'IV', 'VR', 'LE', 'SE', 'OR', 'AND']);
const REQ_NAMES = { GEFORCE: 'GeForce', RADEON: 'Radeon', RYZEN: 'Ryzen', THREADRIPPER: 'Threadripper', BIT: 'bit', WINDOWS: 'Windows', CORE: 'Core', INTEL: 'Intel' };
export function niceReq(text, ru) {
  if (!text) return text;
  let s = String(text).trim();
  const letters = s.replace(/[^A-Za-z]/g, '');
  if (letters.length > 5 && s.replace(/[^A-Z]/g, '').length / letters.length > 0.6) {
    s = s.replace(/[A-Za-z][A-Za-z0-9]*/g, (w) => {
      if (/\d/.test(w)) return /^I[3579]$/.test(w) ? w.toLowerCase() : w;
      const u = w.toUpperCase();
      if (REQ_NAMES[u]) return REQ_NAMES[u];
      if (REQ_UPPER.has(u)) return u === 'OR' || u === 'AND' ? u.toLowerCase() : u;
      return u[0] + u.slice(1).toLowerCase();
    });
  }
  return ru ? s.replace(/(\s)or(\s)/gi, '$1или$2').replace(/(\s)and(\s)/gi, '$1и$2') : s;
}

