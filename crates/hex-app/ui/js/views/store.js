// Store tab: sub-tabs (wishlist, free, deals, catalogue) and tiles.
// Focus moves between top bar and sub-tabs (zones, driven by input.js) and the content cells (driven here).
import { h, ico, enter } from '../dom.js';
import { unitPx } from '../scale.js';
import { state, set, settingsFrom, isChild, subscribe, backToOverlay } from '../state.js';
import { t, steamLang } from '../i18n.js';
import { createStoreCard, storeArt, keepFaces, ownedText, spokenPrice } from '../parts/storecard.js';
import { priceLine, plainPrice, untilText, dateText, ageText, moneyText } from '../parts/priceline.js';
import { soonText, releaseRank } from '../parts/release.js';
import { openMenu } from '../parts/menu.js';
import { emptyState } from '../parts/empty.js';
import { toast } from '../parts/toast.js';
import { GENRE_COLS, STORE_COLS } from './grid.js';
import { cat, loadFront, openGrid, backToFront, loadMore, setSort, resetFilters, applyQuery, filtersCount, summary, ignoreItem, loadMeta, defaultQuery, SORTS, refillCatalog } from '../catalog.js';
import { onNetworkBack } from '../offline.js';
import { openFilters, updateFiltersMeta } from '../parts/filtersheet.js';
import { loadStore, openStorePage, openExternal, toggleWish, importSteamWishlist, importProfileLink, openTargetMenu, setBackdrop, storeUrl, isSteamKey, markSeen } from '../shop.js';
import { api } from '../ipc.js';
import { reveal } from '../nav.js';
import { beside } from '../sections.js';
import { dragScroll } from '../parts/dragscroll.js';

const SUBS = [['wishlist', 'store.wishlist'], ['free', 'store.free'], ['deals', 'store.deals'], ['catalog', 'store.catalog']];
const VERDICT_RANK = { atLow: 0, goodPrice: 1, normal: 2, unknown: 3 };

const chunk = (list, n) => { const out = []; for (let i = 0; i < list.length; i += n) out.push(list.slice(i, i + n)); return out; };
/** Drop repeats of the same game (Steam sometimes repeats an item across rows), keeping the first. */
const uniq = (l) => { const s = new Set(); return (l || []).filter((i) => i && (i.key == null || (!s.has(i.key) && s.add(i.key)))); };
/** Wishlist order: free now, target reached, price drops, then yearly lows and good prices, then by title. */
const isOwned = (it) => !!(it.ownership && it.ownership.owned);
const sortWish = (l) => [...l].sort((a, b) => (isOwned(a) - isOwned(b)) || (!!b.freeNow - !!a.freeNow) || (b.targetHit - a.targetHit) || (b.dropped - a.dropped) || ((VERDICT_RANK[a.verdict] ?? 3) - (VERDICT_RANK[b.verdict] ?? 3)) || a.title.localeCompare(b.title, 'ru', { sensitivity: 'base' }));
// The nearest release first; games that are out keep the usual order below.
const byRelease = (l) => sortWish(l).sort((a, b) => { const x = releaseRank(a), y = releaseRank(b); return (isOwned(a) - isOwned(b)) || (x === y ? 0 : x - y); });
let wishOrder = 'best';   // for this session, like the order of the deals
const freeTitle = (g) => (g.mystery ? t('store.mystery') : g.title);

// Deals view state, sale calendar and extra rows; the tab redraws from them.
const DEAL_SORTS = ['best', 'discount', 'price', 'ending'];
const DEAL_MINS = [0, 30, 50, 75];
const dealsView = { sort: 'best', min: 0 };
const realCut = (d) => d.realDiscount ?? d.discountPercent;
let sales = null, wont = new Set(), recent = [], extras = { gog: [], epic: [] }, forever = null;
const priceRub = (it) => { const p = it.price; return p ? (p.rub != null ? p.rub : p.money.minor) : Infinity; };
const sortDeals = (list) => [...list].filter((d) => realCut(d) >= dealsView.min).sort((a, b) =>
  dealsView.sort === 'best' ? 0   // the backend's order
    : dealsView.sort === 'price' ? priceRub(a.item) - priceRub(b.item)
    : dealsView.sort === 'ending' ? (a.endsAt || Infinity) - (b.endsAt || Infinity) || realCut(b) - realCut(a)
      : realCut(b) - realCut(a) || priceRub(a.item) - priceRub(b.item));

/** The end of a discount for a wished game: the whole date when nothing else stands there, beside a verdict only the hours of the last two days. */
export function saleEnd(price, verdict, now = Date.now() / 1000) {
  const at = price && price.discountPercent > 0 && price.endsAt;
  if (!at || at <= now) return verdict;
  if (!verdict) return untilText(at, { now });
  return at - now <= 48 * 3600 ? verdict + ' · ' + untilText(at, { short: true, now }) : verdict;
}

export function mountStore(root) {
  const subBtns = SUBS.map(([k, key]) => h('button', { class: 'stab', type: 'button', dataset: { k }, onclick: () => selectSub(k) }, t(key)));
  const stabLine = h('i', { class: 'stab-line', 'aria-hidden': 'true' });
  const tabs = h('nav', { class: 'stabs', id: 'store-tabs', 'aria-label': t('tab.store') }, subBtns, stabLine);
  // The underline glides to the active sub-tab; a hidden screen has no layout yet, so it waits for the first real measure.
  function moveStabLine() {
    if (state.screen !== 'store') return;   // drawn on the way in; measuring a screen nobody sees laid the whole page out at start
    const a = subBtns.find((b) => b.classList.contains('active'));
    if (!a || !tabs.offsetWidth) { stabLine.style.opacity = 0; return; }
    const w = 56 * unitPx();
    const first = stabLine.style.opacity !== '1';
    if (first) stabLine.style.transition = 'none';   // appear in place, do not glide from x=0
    stabLine.style.transform = `translate3d(${a.offsetLeft + a.offsetWidth / 2 - w / 2}px, 0, 0)`;
    if (first) { void stabLine.offsetWidth; stabLine.style.transition = ''; }
    stabLine.style.opacity = 1;
  }
  const note = h('div', { class: 'snote', hidden: true }, t('store.offline'));
  const head = h('div', { class: 'shead' }, tabs, note);
  const list = h('div', { class: 'sbody' });
  const scroll = h('div', { class: 'sscroll' }, list);
  root.append(h('h1', { class: 'sr-only' }, t('tab.store')), head, scroll);

  let grid = null;           // the catalogue list as it stands: { head, flat, more }
  let cells = [];            // rows of { el, item?, activate, menu? }
  let fr = 0, fc = 0, focusKey = null, shownSig = '';
  let moved = false;         // until someone moves, a view that fills up row by row keeps its focus at the very start
  let left = null;           // the place on the front while a list is open over it: { id, fr, fc, top }
  let landing = null;        // that place again, until its row is there

  const cur = () => (cells[fr] && cells[fr][fc]) || null;
  const idOf = (c) => (c && (c.id || (c.item && c.item.key))) || null;

  /** A list opened from the front; Back returns to the same tile. */
  function openList(query) {
    left = { id: idOf(cur()), fr, fc, top: scroll.scrollTop };
    focusKey = null;
    openGrid(query);
  }
  function closeList() {
    const from = left && left.tab;   // opened from another section: Back goes there
    landing = from ? null : left; left = null; focusKey = null;
    backToFront();
    if (from) selectSub(from);
  }

  /** The last line of "Actions": where the prices come from. */
  const withRegion = (list) => (isChild() ? list : [...list, { label: t('set.cat.region'), sep: list.length > 0, run: () => settingsFrom('region', 'region') }]);
  function itemMenu(item, ignorable = false, onWishlist = false) {
    const rows = onWishlist ? [] : [{ label: t('store.menu.open'), run: () => openStorePage(item.key, item.title, item) }];
    const owned = item.ownership && item.ownership.owned;
    const steam = isSteamKey(item.key);
    if (item.freeNow && !owned) rows.push({ label: t('store.takeFree'), run: () => openExternal(item.freeNow.url) });
    if (steam && (!owned || onWishlist)) rows.push({ label: item.inWishlist ? t('store.removeWish') : t('store.addWish'), run: async () => { item.inWishlist = await toggleWish(item.key, item.title, item.inWishlist, { onback: () => { item.inWishlist = true; } }); } });
    if (onWishlist && !owned) {
      rows.push({ label: item.target ? t('store.targetNote', { price: moneyText(item.target) }) : t('store.targetSet0'), run: () => openTargetMenu(item, cur() && cur().el) });
    }
    const u = storeUrl(item.key);
    if (u) rows.push({ label: t('store.menu.web'), run: () => openExternal(u) });
    if (ignorable && steam && !owned) rows.push({ label: item.ignored ? t('store.menu.unignore') : t('store.menu.ignore'), run: async () => { const on = !item.ignored; if (await ignoreItem(item.key, on)) { item.ignored = on; toast(t(on ? 'store.ignored' : 'store.unignored')); } } });
    return rows;
  }
  /** The ways to fill the wishlist, the shortest first. */
  const addWays = () => [
    ...(state.store && state.store.steamSignedIn ? [{ label: t('store.importSteam'), run: () => importSteamWishlist() }] : []),
    { label: t('store.importLink'), run: importProfileLink },
    { label: t('store.addSearch'), run: () => set({ overlay: 'search' }) },
  ];
  function itemCell(item, opts) {
    return { el: createStoreCard(item, opts), item, activate: () => openStorePage(item.key, item.title, item), menu: () => itemMenu(item, true) };
  }
  function wishCell(w) {
    const verdictBadge = w.inflated ? t('store.usualPrice') : w.verdict === 'atLow' ? t('store.lowNote') : w.verdict === 'goodPrice' ? t('store.goodPrice') : null;
    const badge = isOwned(w) ? null : w.freeNow ? (w.freeNow.endsAt ? untilText(w.freeNow.endsAt) : null) : w.targetHit ? t('store.targetReached') : wont.has(w.key) ? t('fit.wish') : w.target ? t('store.targetNote', { price: moneyText(w.target) }) : w.inflated ? verdictBadge : saleEnd(w.priceNow || w.price, verdictBadge);
    const cell = itemCell(w.freeNow ? { ...w, free: true, price: null } : w, { price: w.freeNow ? null : w.inflated ? plainPrice(w.priceNow || w.price) : w.priceNow || w.price, badge });
    cell.menu = () => itemMenu(w, false, true);
    return cell;
  }
  function dealCell(d) {
    const why = d.reason === 'rating' ? t('det.positive', { p: d.score }) : d.reason ? t('store.why.' + d.reason) : null;
    const badge = [why, d.endsAt ? untilText(d.endsAt, { short: !!why }) : null].filter(Boolean).join(' · ') || null;
    return itemCell(d.item, { price: d.item.price, badge });
  }
  // An Epic freebie is a normal tile; the claim link is in its "..." menu.
  function freeCell(g) {
    const owned = g.ownership && g.ownership.owned;
    const now = g.state === 'now';
    const title = freeTitle(g);
    const meta = h('span', { class: 'smeta' }, owned ? h('span', { class: 'sowned' }, ownedText(g))
      : now ? priceLine(null, { free: true }) : h('span', { class: 'sowned' }, g.startsAt ? t('store.freeFrom', { date: dateText(g.startsAt) }) : t('sp.soon')));
    const bits = [g.inWishlist && !owned ? t('store.why.wishlist') : null, now && g.endsAt ? untilText(g.endsAt) : null].filter(Boolean);
    const badge = bits.length ? h('span', { class: 'sbadge' }, bits.join(' · ')) : null;
    const card = h('button', { class: 'scard' + (owned ? ' owned' : ''), type: 'button', tabindex: '-1', 'aria-label': title, 'aria-description': spokenPrice(meta, badge), dataset: { key: g.key } },
      storeArt(g.image, title, { owned, lookup: !g.mystery }), h('span', { class: 'sname' }, title), meta, badge);
    // a mystery game is only a promo picture, never the page background
    const item = { key: g.key, title, image: g.mystery ? null : g.image, hero: g.mystery ? null : g.image };
    return { el: card, item, activate: () => (g.url ? openStorePage(g.key, title, item) : toast(t('store.mysteryWait'))),
      menu: () => (g.url && !owned ? [{ label: t('store.menu.epic'), run: () => openExternal(g.url) }] : null) };
  }

  const toCatalog = { label: t('search.openCatalog'), run: () => set({ storeTab: 'catalog' }) };
  function emptyBlock(text, hint, buttons) {
    const { el, btns } = emptyState({ title: text, hint, acts: buttons.map((b) => ({ label: b.label, run: () => {} })) });   // a press comes through the cell
    return { el, row: Object.assign(btns.map((el2, i) => ({ el: el2, activate: buttons[i].run })), { nothing: true }) };
  }

  function catCell(item) {
    const soon = item.comingSoon ? soonText(item) : null;
    const badge = item.score != null && !item.comingSoon ? t('det.positive', { p: item.score }) : item.ignored ? t('cat.ignoredNote') : null;
    return { el: createStoreCard(item, { soon, badge }), item, activate: () => openStorePage(item.key, item.title, item), menu: () => itemMenu(item, true) };
  }
  // what a tile of the list shows; the library is behind some of it, so a new library draws all of them anew
  const catSig = (i) => JSON.stringify([i.key, i.title, i.image, i.hero, i.price, i.free, i.ownership, i.inWishlist, i.ignored, i.score, i.comingSoon, i.releaseAt, i.releaseBy]);
  const gridCell = (item) => Object.assign(catCell(item), { sig: catSig(item) });
  const gridHead = () => JSON.stringify([{ ...cat.query, start: 0 }, filtersCount() ? summary() : '', STORE_COLS]);
  const moreText = () => t(cat.loading ? 'cat.loadingMore' : 'cat.more');
  const moreRow = () => { const el = pill('cbtn cmore', moreText()); return { el, box: h('div', { class: 'cmore-row' }, el), row: [{ el, activate: loadMore }] }; };

  /** The list with more games at its end: the tiles that stand there stay the same elements. False: it has to be drawn anew. */
  function growGrid() {
    if (!grid || !grid.flat.length || state.storeTab !== 'catalog' || cat.mode !== 'grid' || viewSig() !== shownSig || grid.head !== gridHead()) return false;
    const { flat } = grid, same = (c, item) => !!item && (c.item === item || c.sig === catSig(item));
    if (!flat.every((c, i) => same(c, cat.items[i]))) return false;
    const fresh = cat.items.slice(flat.length).map(gridCell);
    flat.push(...fresh);
    if (grid.more) grid.more.box.remove();
    list.append(...fresh.map((c) => c.el));
    grid.more = cat.hasMore ? moreRow() : null;
    if (grid.more) list.append(grid.more.box);
    cells = [cells[0], ...chunk(flat, STORE_COLS), ...(grid.more ? [grid.more.row] : [])];
    fr = Math.min(fr, cells.length - 1); fc = Math.min(fc, cells[fr].length - 1);
    note.hidden = !(cat.stale && !cat.offline);
    wire();
    return true;
  }

  const pill = (cls, ...kids) => h('button', { class: cls, type: 'button', tabindex: '-1' }, ...kids);
  function skeletons(n) { return Array.from({ length: n }, () => h('span', { class: 'scard skel', 'aria-hidden': 'true' }, h('span', { class: 'sfwrap' }, h('span', { class: 'sface' })), h('span', { class: 'sname' }), h('span', { class: 'smeta' }))); }

  function renderFront() {
    const f = cat.front || {}, waiting = !cat.front && !cat.frontFailed;   // what other sources have sent shows meanwhile
    const sections = [['cat.topSellers', f.topSellers, { sort: 'popular' }], ['cat.new', f.newReleases, { sort: 'new' }], ['cat.soon', f.comingSoon, { comingSoon: true, releasedOnly: false }]];
    // the catalogue itself is empty: say so first, the rows below it (viewed lately, other stores) stay usable
    if (!waiting && !sections.some(([, items]) => items && items.length) && !(f.genres || []).length) {
      const e = emptyBlock(t('cat.offline'), t('cat.offlineHint'), [{ label: t('cat.retry'), run: () => loadFront(true) }]);
      list.append(e.el); cells.push(e.row);
    }
    if (waiting) list.append(h('section', { class: 'crow' }, h('h3', null, t('cat.topSellers')), h('div', { class: 'crow-items' }, skeletons(4))));
    const genres = (f.genres || []).map((g) => ({ el: pill('cgenre', g.name), id: 'genre:' + g.id, activate: () => openList({ tags: [g.id] }) }));
    const genreRow = () => {
      if (!genres.length) return;
      list.append(h('section', { class: 'crow' }, h('h3', null, t('cat.genres')), h('div', { class: 'cgenres' }, genres.map((g) => g.el))));
      cells.push(...chunk(genres, GENRE_COLS));
    };
    for (const [title, items, patch] of sections) {
      if (title === 'cat.new') genreRow();   // right below what sells best
      if (!items || !items.length) continue;
      const row = uniq(items).map(catCell);
      const all = pill('scard call', h('span', { class: 'call-in' }, t('cat.all'), ico('chevron')));
      all.setAttribute('aria-label', t(title) + ': ' + t('cat.all'));
      row.push({ el: all, id: 'all:' + title, activate: () => openList(patch) });
      list.append(h('section', { class: 'crow' }, h('h3', null, t(title)), h('div', { class: 'crow-items' }, row.map((c) => c.el))));
      cells.push(row);
    }
    for (const src of ['gog', 'epic']) {
      const items = uniq(extras[src]);
      if (!items.length) continue;   // source off, unreachable or empty: no row
      const row = items.map((it) => ({ el: createStoreCard(it), item: it, activate: () => openStorePage(it.key, it.title, it), menu: () => itemMenu(it, true) }));
      list.append(h('section', { class: 'crow' }, h('h3', null, t('cat.src.' + src)), h('div', { class: 'crow-items' }, row.map((c) => c.el))));
      cells.push(row);
    }
    if (recent.length) {
      const row = uniq(recent).map((it) => itemCell(it));
      list.append(h('section', { class: 'crow' }, h('h3', null, t('cat.recent')), h('div', { class: 'crow-items' }, row.map((c) => c.el))));
      cells.push(row);
    }
  }

  function sortMenu(anchor) {
    openMenu(anchor, SORTS.map((s) => ({ check: cat.query.sort === s, label: t('cat.sort.' + s), run: () => setSort(s) })));
  }

  function openSheet() {
    // on the front "Show" opens the list even with nothing chosen
    if (cat.mode === 'grid') openFilters(cat.query, cat.meta, applyQuery);
    else openFilters(defaultQuery(), cat.meta, openList, { always: true });
    loadMeta().then((m) => m && updateFiltersMeta(m));
  }

  function renderGrid(old) {
    const n = filtersCount();
    const filtersBtn = pill('cbtn', t('cat.filters'));
    const sortBtn = pill('cbtn', t('cat.sortBy', { s: t('cat.sort.' + cat.query.sort) }), ico('chevron', 'down'));
    const toolRow = [{ el: filtersBtn, activate: openSheet }];
    const tool = h('div', { class: 'ctool' }, filtersBtn);
    // one chip next to the filters button resets them
    const sum = n ? summary() : '';
    if (n) {
      const chip = pill('cbtn ghost cchip', h('span', { class: 'cchip-t' }, sum || t('cat.reset')), h('b', null, '\u00d7'));
      chip.setAttribute('aria-label', t('cat.reset'));
      chip.setAttribute('aria-description', summary(undefined, undefined, n));
      tool.append(chip);
      toolRow.push({ el: chip, activate: resetFilters });
    }
    tool.append(sortBtn);
    toolRow.push({ el: sortBtn, activate: () => sortMenu(sortBtn) });
    list.append(tool);
    // the row wraps; a chip still longer than a whole line names fewer filters
    const said = tool.querySelector('.cchip-t');
    for (let most = 2; said && sum && most && said.scrollWidth > said.clientWidth + 1; most--) said.textContent = summary(undefined, undefined, most);
    cells.push(toolRow);
    if (cat.items.length) {
      const stand = new Map(old ? old.flat.map((c) => [c.sig, c]) : []);
      const cs = cat.items.map((i) => stand.get(catSig(i)) || gridCell(i));
      list.append(...cs.map((c) => c.el));
      cells.push(...chunk(cs, STORE_COLS));
      grid = { head: gridHead(), flat: cs, more: cat.hasMore ? moreRow() : null };
      if (grid.more) { list.append(grid.more.box); cells.push(grid.more.row); }
    } else if (cat.loading || !cat.loaded) {
      list.append(...skeletons(2 * STORE_COLS));
    } else if (cat.offline) {
      const e = emptyBlock(t('cat.offline'), t('cat.offlineHint'), [{ label: t('cat.retry'), run: () => openGrid(cat.query) }]);
      list.append(e.el); cells.push(e.row);
    } else {
      const e = emptyBlock(t('cat.empty'), t('cat.emptyHint'), n ? [{ label: t('cat.reset'), run: resetFilters }] : [{ label: t('cat.back'), run: closeList }]);
      list.append(e.el); cells.push(e.row);
    }
  }

  function renderCatalog(old) { if (cat.mode === 'front') renderFront(); else renderGrid(old); }

  function renderFree(home) {
    const items = home.free || [];
    const keep = (home.deals || []).filter((d) => d.discountPercent >= 100);
    if (!items.length && !keep.length) {
      const e = emptyBlock(t(home.offline ? 'cat.offline' : 'store.noFree'), home.offline ? t('store.offlineHint') : null, [home.offline ? { label: t('cat.retry'), run: retry } : toCatalog]);
      list.append(e.el); cells = [e.row];
    } else {
      // "this week" holds what is free now; announced games get their own section
      const live = items.filter((g) => g.state === 'now'), later = items.filter((g) => g.state !== 'now');
      cells = [];
      if (live.length || keep.length) {
        const row = [...live.map(freeCell), ...keep.map(dealCell)];
        list.append(h('h3', { class: 'sfh' }, t('store.freeWeek')), h('div', { class: 'crow-items' }, row.map((c) => c.el)));
        cells.push(row);
      }
      // something announced but nothing free yet: keep the heading so "this week" is not missing
      if (!live.length && !keep.length && later.length) list.append(h('h3', { class: 'sfh' }, t('store.freeWeek')), h('div', { class: 'sfnote' }, t('store.freeWeekNone')));
      if (later.length) {
        const row = later.map(freeCell);
        list.append(h('h3', { class: 'sfh' }, t('store.freeSoon')), h('div', { class: 'crow-items' }, row.map((c) => c.el)));
        cells.push(row);
      }
    }
    // free forever: the catalogue's free-to-play, most popular first
    const fl = uniq(forever).filter((x) => !(x.ownership && x.ownership.owned));
    if (fl.length) {
      const row = fl.slice(0, 10).map((it) => ({ el: createStoreCard(it, { badge: it.score != null ? t('det.positive', { p: it.score }) : null }), item: it, activate: () => openStorePage(it.key, it.title, it), menu: () => itemMenu(it, true) }));
      const all = pill('scard call', h('span', { class: 'call-in' }, t('cat.all'), ico('chevron')));
      all.setAttribute('aria-label', t('store.freeForever') + ': ' + t('cat.all'));
      row.push({ el: all, id: 'all:free', activate: () => { selectSub('catalog'); left = { tab: 'free' }; openGrid({ freeToPlay: true }); } });
      list.append(h('h3', { class: 'sfh' }, t('store.freeForever')), h('div', { class: 'crow-items' }, row.map((c) => c.el)));
      cells.push(row);
    }
  }

  function renderDeals(home) {
    const all = home.deals || [];
    if (!all.length) {
      const e = emptyBlock(t(home.offline ? 'cat.offline' : 'store.noDeals'), home.offline ? t('store.offlineHint') : null, [home.offline ? { label: t('cat.retry'), run: retry } : toCatalog]);
      list.append(e.el); cells = [e.row]; return;
    }
    const sortBtn = pill('cbtn', t('cat.sortBy', { s: t('store.dsort.' + dealsView.sort) }), ico('chevron', 'down'));
    const minBtn = pill('cbtn', dealsView.min ? t('store.dmin', { n: dealsView.min }) : t('store.dminAny'), ico('chevron', 'down'));
    const tool = h('div', { class: 'ctool' }, sortBtn, minBtn);
    const toolRow = [
      { el: sortBtn, activate: () => openMenu(sortBtn, DEAL_SORTS.map((s) => ({ check: dealsView.sort === s, label: t('store.dsort.' + s), run: () => { dealsView.sort = s; render(); } }))) },
      { el: minBtn, activate: () => openMenu(minBtn, DEAL_MINS.map((n) => ({ check: dealsView.min === n, label: (n ? t('store.dmin', { n }) : t('store.dminAny')), run: () => { dealsView.min = n; render(); } }))) },
    ];
    if (dealsView.min || dealsView.sort !== 'best') {
      const reset = pill('cbtn ghost', t('cat.reset'), h('b', null, '×'));
      tool.append(reset);
      toolRow.push({ el: reset, activate: () => { dealsView.sort = 'best'; dealsView.min = 0; render(); } });
    }
    list.append(tool);
    cells.push(toolRow);
    const shown = sortDeals(all);
    if (!shown.length) {
      const e = emptyBlock(t('store.dealsNone'), null, [{ label: t('cat.reset'), run: () => { dealsView.min = 0; render(); } }]);
      list.append(e.el); cells.push(e.row);
    } else {
      const cs = shown.filter((d, i) => shown.findIndex((x) => x.item.key === d.item.key) === i).map(dealCell);
      list.append(...cs.map((c) => c.el));
      cells.push(...chunk(cs, STORE_COLS));
    }
  }

  function renderSales() {
    if (!sales || !sales.length) return;
    const lines = sales.slice(0, 3).map((s) => h('div', { class: 'ssale' + (s.active ? ' on' : '') },
      h('b', null, t('sale.' + s.id)),
      h('span', null, s.active ? t('sale.until', { date: dateText(s.endsAt - 86400) }) : t('sale.from', { date: dateText(s.startsAt) })),
      h('i', null, t('sale.' + s.store))));
    list.append(h('section', { class: 'ssales' }, h('h3', null, t('sale.title')), ...lines));
  }

  function retry() {
    api.shopRefresh(true).catch(() => {});
    loadStore();
    toast(t('store.retrying'));
  }

  // Side data of the tabs; a failure just leaves the row out.
  const auxAt = {};
  const due = (k, secs) => { const n = Date.now(); if (auxAt[k] && n - auxAt[k] < secs * 1000) return false; auxAt[k] = n; return true; };
  async function loadAux() {
    const tab = state.storeTab;
    let changed = false;
    if (tab === 'catalog' && due('cat', 45)) {
      const s = state.shopSettings || {};
      const show = () => { if (state.storeTab === tab && cat.mode === 'front' && state.screen === 'store') render(); };   // each row as it comes: one of them may take long
      await Promise.all([
        api.shopRecent().then((r) => { recent = r || []; show(); }).catch(() => {}),
        s.gogCatalog !== false && (s.sources || {}).gog !== false ? api.shopCatalogExtra('gog').then((r) => { extras.gog = r || []; show(); }).catch(() => {}) : (extras.gog = []),
        s.epicCatalog && (s.sources || {}).epic !== false ? api.shopCatalogExtra('epic').then((r) => { extras.epic = r || []; show(); }).catch(() => {}) : (extras.epic = []),
      ]);
    } else if (tab === 'free' && due('free', 120)) {
      try {
        const q = { ...defaultQuery(), freeToPlay: true, hideOwned: true, sort: 'popular' };
        const page = await api.shopCatalog(q);
        forever = (page && page.items) || [];
      } catch (e) { console.error(e); }
      changed = true;
    } else if (tab === 'wishlist' && !sales) {
      try { sales = await api.shopSales(); } catch (e) { console.error(e); sales = []; }
      changed = true;
    }
    if (tab === 'wishlist' && due('wont', 60)) {
      try {
        const now = new Set(await api.shopWontRun(steamLang()));
        if (now.size !== wont.size || [...now].some((k) => !wont.has(k))) { wont = now; changed = true; }
      } catch (e) { console.error(e); }
    }
    if (changed && state.storeTab === tab && state.screen === 'store') render();
  }

  const rowName = (el) => el.previousElementSibling && el.previousElementSibling.textContent;
  function renderBody() {
    const home = state.store;
    const tab = state.storeTab, old = grid, faces = [...list.querySelectorAll('.sface')], aside = new Map([...list.querySelectorAll('.crow-items')].map((el) => [rowName(el), el.scrollLeft]));
    cells = []; grid = null;
    list.className = 'sbody ' + tab + (tab === 'catalog' ? ' ' + cat.mode : '');
    list.replaceChildren();
    note.hidden = tab === 'catalog' ? !(cat.mode === 'grid' && cat.stale && !cat.offline) : !(home && !home.lost && (home.offline || (home.failed && home.failed.length) || home.updatedAt));
    if (tab !== 'catalog' && home) note.textContent = [home.offline ? t('store.offline') : home.failed && home.failed.length ? t('store.oneFailed', { store: home.failed[0] === 'epic' ? 'Epic Games' : 'Steam' }) : null, home.updatedAt ? ageText(home.updatedAt) : null].filter(Boolean).join(' · ');
    else note.textContent = t('store.offline');
    if (tab === 'free' && home && home.offline && !(home.free || []).length || tab === 'deals' && home && home.offline && !(home.deals || []).length) note.hidden = true;   // nothing saved to show: the page itself says there is no connection
    if (!home && tab !== 'catalog') { list.append(...skeletons(2 * STORE_COLS)); return; }
    if (tab === 'catalog') {
      renderCatalog(old);
    } else if (tab === 'wishlist') {
      const items = sortWish(home.wishlist || []);
      if (!items.length && home.lost) {
        const e = emptyBlock(t('cat.offline'), t('store.offlineHint'), [{ label: t('cat.retry'), run: retry }]);
        list.append(e.el); cells = [e.row];
      } else if (!items.length) {
        const ways = addWays(), rest = () => ways.slice(1);
        const e = emptyBlock(t('store.emptyWish'), t('store.emptyWishHint'), home.steamSignedIn ? ways.slice(0, 1) : ways);
        if (home.steamSignedIn) {   // the other two ways wait behind the dots
          const dots = h('button', { class: 'more ringable', type: 'button', tabindex: '-1', 'aria-label': t('hint.actions'), 'aria-haspopup': 'menu' }, ico('dots'));
          const more = () => openMenu(dots, rest(), { title: t('store.emptyWish') });
          e.row[0].el.after(dots);
          e.row[0].menu = rest;
          e.row.push({ el: dots, activate: more, menu: rest });
        }
        list.append(e.el); cells = [e.row]; renderSales();   // the empty space shows the coming sales
      } else {
        // the choice of an order is there only while a wished game is still to come: without one there is nothing to choose
        const soon = items.some((w) => w.comingSoon && !isOwned(w));
        if (soon) {
          const btn = pill('cbtn', t('cat.sortBy', { s: t('store.wsort.' + wishOrder) }), ico('chevron', 'down'));
          list.append(h('div', { class: 'ctool' }, btn));
          cells.push([{ el: btn, activate: () => openMenu(btn, ['best', 'release'].map((s) => ({ label: t('store.wsort.' + s), check: wishOrder === s, run: () => { wishOrder = s; focusKey = null; shownSig = ''; render(); } }))) }]);
        }
        const add = pill('scard call cadd', h('span', { class: 'call-in' }, t('store.addGames'), ico('chevron')));
        const cs = [...(soon && wishOrder === 'release' ? byRelease(items) : items).map(wishCell),
          { el: add, id: 'add', activate: () => openMenu(add, addWays()), menu: addWays }];
        list.append(...cs.map((c) => c.el));
        cells.push(...chunk(cs, STORE_COLS));
      }
    } else if (tab === 'free') {
      renderFree(home);
    } else {
      renderDeals(home);
    }
    keepFaces(faces, list);
    // a row that stands scrolled sideways stays so when another one joins below
    for (const el of list.querySelectorAll('.crow-items')) if (aside.get(rowName(el))) el.scrollLeft = aside.get(rowName(el));
    // rows scroll by mouse drag; letting go focuses what is in view
    list.querySelectorAll('.crow-items').forEach((rowEl) => dragScroll(rowEl, { onEnd: () => focusInView(rowEl) }));
    wire();
    let found = false;
    const sig = viewSig(), nothing = cells.some((r) => r.nothing);
    // a game may stand in several rows: the one at the old place comes first
    const find = (id) => {
      if (idOf(cur()) === id) return true;
      const r = cells.findIndex((row) => row.some((c) => idOf(c) === id));
      if (r >= 0) { fr = r; fc = cells[r].findIndex((c) => idOf(c) === id); }
      return r >= 0;
    };
    if (nothing && !moved) focusKey = null;   // what came first (viewed lately) has the mark, but nobody chose it
    if (sig !== shownSig) moved = !!focusKey && find(focusKey);
    if (landing && tab === 'catalog' && cat.mode === 'front') {
      ({ fr, fc } = landing);
      found = !landing.id || find(landing.id);
      if (!found && cells.length) { fr = Math.min(fr, cells.length - 1); fc = Math.min(fc, cells[fr].length - 1); }   // as near as it gets while the rows arrive
      if (found) moved = true;
      return;
    }
    if (tab === 'catalog' && cat.mode === 'front' && !moved && !nothing) { fr = fc = 0; return; }
    if (focusKey) found = find(focusKey);
    if (!found) {
      if (nothing && !moved) { fr = cells.findIndex((r) => r.nothing); fc = 0; }   // an empty page: its button
      else if (sig === shownSig && cells.length) { fr = Math.min(fr, cells.length - 1); fc = Math.max(0, Math.min(fc, cells[fr].length - 1)); }   // same view rebuilt: keep the place
      else { fr = (tab === 'deals' || tab === 'wishlist') && !(cells[0] && cells[0][0] && cells[0][0].item) && cells[1] && cells[1][0] && cells[1][0].item ? 1 : 0; fc = 0; }   // open on the first game, not on the sorting
    }
  }

  /** Hover focuses, click activates, right click opens the menu. A tile that stays keeps its listeners and learns its new place. */
  function wire() {
    cells.forEach((row, r) => row.forEach((c, i) => {
      const known = !!c.at;
      c.at = [r, i];
      if (known) return;
      c.el.addEventListener('pointerenter', () => { if (fr !== c.at[0] || fc !== c.at[1]) { [fr, fc] = c.at; moved = true; paint(false); } });
      c.el.addEventListener('click', () => { [fr, fc] = c.at; c.activate && c.activate(); });
      c.el.addEventListener('contextmenu', (e) => {
        const m = c.menu && c.menu();
        if (!m) return;
        e.preventDefault(); [fr, fc] = c.at; paint(false);
        openMenu(null, withRegion(m), { at: { x: e.clientX, y: e.clientY } });
      });
    }));
  }

  onNetworkBack(() => { for (const k of Object.keys(auxAt)) delete auxAt[k]; refillCatalog(); if (state.screen === 'store') loadAux(); });

  /** After a drag the focus goes to the first card fully in view. */
  function focusInView(rowEl) {
    const r = cells.findIndex((row) => row[0] && row[0].el.parentElement === rowEl);
    if (r < 0) return;
    const left = rowEl.getBoundingClientRect().left - 2;
    const c = cells[r].findIndex((x) => x.el.getBoundingClientRect().left >= left);
    fr = r; fc = Math.max(0, c); moved = true; paint(false);
  }

  function paint(scrollIt) {
    cells.forEach((row, r) => row.forEach((c, i) => c.el.classList.toggle('focus', r === fr && i === fc)));
    const c = cur();
    focusKey = idOf(c);
    if (c && scrollIt) reveal(c.el);
    setBackdrop((c && c.item) || (cells.flat().find((x) => x.item) || {}).item);   // on a button: the first game of the view
    subBtns.forEach((b) => { const on = b.dataset.k === state.storeTab; b.classList.toggle('active', on); b.setAttribute('aria-current', on ? 'true' : 'false'); });
    moveStabLine();
  }

  /** The view as it stands: with another one the focus starts anew. */
  const viewSig = () => state.storeTab + (state.storeTab === 'catalog' ? cat.mode : '') + (cells.some((r) => r.nothing) ? ':none' : '');

  /** Where the focused tile stands in the list. */
  const placeOf = () => { const c = cur(); return c && c.el.isConnected ? { id: idOf(c), y: c.el.getBoundingClientRect().top - list.getBoundingClientRect().top } : null; };
  /** Cards out of view have a guessed height until they are seen: drawn again they take the one they had, or everything below them moves. */
  function keepHeights(tall) {
    const again = cells.flat().filter((c) => c.item && tall.get(idOf(c)));
    if (!again.length) return;
    const cs = getComputedStyle(again[0].el), pad = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) || 0;
    for (const c of again) c.el.style.containIntrinsicHeight = `auto ${tall.get(idOf(c)) - pad}px`;
  }

  function render(animate = false) {
    // more games at the end: the focused tile stays where it is, but from the "more" button the focus lands on a new tile, which may be under the hints
    if (!animate) { const was = cur(); if (growGrid()) { paint(cur() !== was && state.input !== 'mouse'); return; } }
    const at = viewSig() === shownSig ? scroll.scrollTop : 0, stood = placeOf(), tall = new Map(cells.flat().filter((c) => c.item).map((c) => [idOf(c), c.el.offsetHeight]));
    renderBody();
    keepHeights(tall);
    const sig = viewSig();
    // the same view with more in it stays where it is, the front comes back where one left it, another view starts at its top
    const top = landing ? landing.top : sig === shownSig ? at : 0;
    const landed = !!landing && moved;   // its row may stand scrolled sideways
    if (landed) landing = null;
    if (scroll.scrollTop !== top) scroll.scrollTop = top;
    // the tile where it was needs no scrolling; on the way in the screen still slides, and it would be measured too low
    const now = placeOf(), still = sig === shownSig && top === at && now && stood && now.id === stood.id && Math.abs(now.y - stood.y) < 2;
    paint((top > 0 || landed) && !still && state.input !== 'mouse');
    if (animate || sig !== shownSig) enter([...list.children].slice(0, 12), 0);
    shownSig = sig;
  }

  const places = {};   // section -> the game one was on
  let coming = null;
  function selectSub(k) {
    if (k === state.storeTab) return;
    places[state.storeTab] = focusKey;
    coming = places[k];
    landing = null;
    if (left && left.tab) left = null;   // the way back is the section one chose
    set({ storeTab: k });
    if (k === 'catalog') loadFront();
    loadAux();
  }

  function move(r, c) {
    if (!cells.length) return;
    r = Math.max(0, Math.min(cells.length - 1, r));
    c = Math.max(0, Math.min(cells[r].length - 1, c));
    moved = true; landing = null;
    if (r !== fr || c !== fc) { fr = r; fc = c; paint(true); }
    // read the next page before the user reaches the end
    if (state.storeTab === 'catalog' && cat.mode === 'grid' && cat.hasMore && !cat.loading && r >= cells.length - 2) loadMore();
  }

  // Off screen nothing is drawn: a change only marks the screen stale and it redraws on the way in.
  let stale = state.screen !== 'store';
  subscribe((keys) => {
    const own = keys.has('storeTab') || keys.has('store') || keys.has('catVer');
    const was = keys.has('storeTab') ? coming : null;
    if (keys.has('libVer')) grid = null;
    if (keys.has('catMore') && grid && grid.more) grid.more.el.textContent = moreText();
    if (keys.has('storeTab')) { focusKey = was; coming = null; }   // another tab starts at its top, or where one was
    if (own || keys.has('libVer')) { if (state.screen === 'store') { stale = false; render(keys.has('storeTab')); if (was) paint(true); } else stale = true; }
    if (keys.has('shopSettings')) delete auxAt.cat;
    if (keys.has('screen') && state.screen === 'store') {
      if (stale) { stale = false; render(false); }
      markSeen();
      if (state.storeTab === 'catalog') loadFront();
      loadStore();
      loadAux();
      paint(false);
    }
  });
  let drawnCols = GENRE_COLS + ' ' + STORE_COLS;
  window.addEventListener('resize', () => {
    requestAnimationFrame(moveStabLine);
    if (drawnCols === (drawnCols = GENRE_COLS + ' ' + STORE_COLS)) return;
    if (state.screen === 'store') { render(); paint(true); } else { shownSig = ''; stale = true; }
  });
  if (!stale) render();

  return {
    refresh: loadStore,
    cycle(d) {
      const k = beside(SUBS.map((s) => s[0]), state.storeTab, d);
      if (k) selectSub(k);
      return !!k;
    },
    command(cmd) {
      switch (cmd) {
        case 'left': move(fr, fc - 1); return true;
        case 'right': move(fr, fc + 1); return true;
        case 'down': move(fr + 1, fc); return true;
        case 'up': if (fr > 0) { move(fr - 1, fc); return true; } return false;
        case 'pageLeft': move(fr - 3, fc); return true;
        case 'pageRight': move(fr + 3, fc); return true;
        case 'first': move(0, 0); return true;
        case 'last': move(cells.length - 1, 0); return true;
        case 'accept': { const c = cur(); c && c.activate && c.activate(); return true; }
        case 'menu': { const c = cur(); const m = withRegion((c && c.menu && c.menu()) || []); if (m.length) openMenu(c ? c.el : null, m); return true; }
        case 'back':
          if (state.storeTab === 'catalog' && cat.mode === 'grid') { closeList(); return true; }
          if (!backToOverlay()) set({ screen: 'home' });
          return true;
        case 'filters': if (state.storeTab !== 'catalog') return false; openSheet(); return true;
        default: return false;
      }
    },
  };
}
