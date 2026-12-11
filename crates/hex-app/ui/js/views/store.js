// Store tab: hero (cheaper wishlist game / yearly low / free game), sub-tabs Желаемое · Бесплатно · Скидки, tiles.
// Focus: top bar <-> hero button <-> sub-tabs (zones, driven by input.js) <-> content (rows of cells, driven here).
import { h, enter } from '../dom.js';
import { state, set, subscribe } from '../state.js';
import { t } from '../i18n.js';
import { createStoreCard, fillStoreFace, storeArt } from '../parts/storecard.js';
import { priceLine, dateText } from '../parts/priceline.js';
import { openMenu } from '../parts/menu.js';
import { STORE_COLS } from './grid.js';
import { loadStore, openStorePage, openExternal, toggleWish, importSteamWishlist, setBackdrop, steamUrl, markSeen } from '../shop.js';

const SUBS = [['wishlist', 'store.wishlist'], ['free', 'store.free'], ['deals', 'store.deals']];
const VERDICT_RANK = { atLow: 0, goodPrice: 1, normal: 2, unknown: 3 };

const chunk = (list, n) => { const out = []; for (let i = 0; i < list.length; i += n) out.push(list.slice(i, i + n)); return out; };
/** Wishlist order: cheaper first (drop, then yearly low / good price), then by title. */
const sortWish = (l) => [...l].sort((a, b) => (b.dropped - a.dropped) || ((VERDICT_RANK[a.verdict] ?? 3) - (VERDICT_RANK[b.verdict] ?? 3)) || a.title.localeCompare(b.title, 'ru', { sensitivity: 'base' }));
const freeTitle = (g) => (!g.url && /mystery/i.test(g.title) ? t('store.mystery') : g.title);

export function mountStore(root) {
  // ---- hero
  const heroArt = h('span', { class: 'shero-art' });
  const heroTitle = h('h2', { class: 'shero-t' });
  const heroSub = h('div', { class: 'shero-s' });
  const heroBtn = h('button', { class: 'play shero-btn ringable', type: 'button', onclick: () => heroAction && heroAction() });
  const hero = h('div', { class: 'shero', id: 'store-hero', hidden: true }, heroArt, h('span', { class: 'shero-scrim' }), h('div', { class: 'shero-tx' }, heroTitle, heroSub, heroBtn));
  // ---- sub-tabs
  const subBtns = SUBS.map(([k, key]) => h('button', { class: 'stab', type: 'button', dataset: { k }, onclick: () => selectSub(k) }, t(key)));
  const tabs = h('nav', { class: 'stabs', id: 'store-tabs', 'aria-label': t('tab.store') }, subBtns);
  const note = h('div', { class: 'snote', hidden: true }, t('store.offline'));
  const head = h('div', { class: 'shead' }, tabs, note);
  const list = h('div', { class: 'sbody' });
  const scroll = h('div', { class: 'sscroll' }, list);
  root.append(hero, head, scroll);

  let heroAction = null, heroItem = null;
  let cells = [];            // rows of { el, item?, activate, menu? }
  let fr = 0, fc = 0, focusKey = null, shownSig = '';

  const cur = () => (cells[fr] && cells[fr][fc]) || null;

  // ---- content builders
  function itemMenu(item) {
    const rows = [{ label: t('store.menu.open'), run: () => openStorePage(item.key, item.title) }];
    if (!(item.ownership && item.ownership.owned)) rows.push({ label: item.inWishlist ? t('store.removeWish') : t('store.addWish'), run: () => toggleWish(item.key, item.title, item.inWishlist) });
    const u = steamUrl(item.key);
    if (u) rows.push({ label: t('store.menu.web'), run: () => openExternal(u) });
    return rows;
  }
  function itemCell(item, opts) {
    return { el: createStoreCard(item, opts), item, activate: () => openStorePage(item.key, item.title), menu: () => itemMenu(item) };
  }
  function wishCell(w) {
    const badge = w.verdict === 'atLow' ? t('store.lowNote') : w.verdict === 'goodPrice' ? t('store.goodPrice') : null;
    return itemCell(w, { price: w.priceNow || w.price, badge });
  }
  function dealCell(d) {
    const badge = d.endsAt ? t('store.freeUntil', { date: dateText(d.endsAt) }) : null;
    return itemCell(d.item, { price: d.item.price, badge });
  }
  function freeRow(g) {
    const owned = g.ownership && g.ownership.owned;
    const face = storeArt(g.image, freeTitle(g), { ring: false, owned });
    const when = g.state === 'now'
      ? [t('store.freeNow'), g.endsAt ? t('store.freeUntil', { date: dateText(g.endsAt) }) : null]
      : [t('store.freeSoon'), g.startsAt ? t('store.freeFrom', { date: dateText(g.startsAt) }) : null];
    const card = h('button', { class: 'sfcard' + (g.state === 'now' ? '' : ' soon'), type: 'button', tabindex: '-1', 'aria-label': freeTitle(g) },
      face, h('span', { class: 'sftx' }, h('span', { class: 'sname' }, freeTitle(g)),
        h('span', { class: 'sfwhen' }, owned ? t('store.owned') : when.filter(Boolean).join(' · '))));
    const item = { key: g.key, title: freeTitle(g), image: g.image, hero: g.image };
    const row = [{ el: card, item, activate: () => g.url && openStorePage(g.key, freeTitle(g)),
      menu: () => (g.url ? [{ label: t('store.menu.epic'), run: () => openExternal(g.url) }] : null) }];
    const wrap = h('div', { class: 'sfrow' }, card);
    if (g.url && !owned) {
      const claim = h('button', { class: 'play sclaim ringable', type: 'button', tabindex: '-1' }, t('store.claimEpic'));
      wrap.append(claim);
      row.push({ el: claim, item, activate: () => openExternal(g.url) });
    }
    return { wrap, row };
  }

  function emptyBlock(text, hint, buttons) {
    const btns = buttons.map((b) => h('button', { class: 'play sempty-btn ringable', type: 'button', tabindex: '-1' }, b.label));
    const el = h('div', { class: 'sempty' }, h('b', null, text), hint ? h('span', null, hint) : null, btns.length ? h('div', { class: 'sempty-act' }, btns) : null);
    return { el, row: btns.map((el2, i) => ({ el: el2, activate: buttons[i].run })) };
  }

  // ---- render
  function renderHero() {
    const home = state.store;
    const hr = home && home.hero;
    hero.hidden = !hr;
    heroAction = null; heroItem = null;
    if (!hr) return;
    const free = hr.kind === 'freeGame';
    const it = free ? hr.free : hr.item;
    if (!it) { hero.hidden = true; return; }
    const title = free ? freeTitle(it) : it.title;
    heroItem = { key: it.key, title, hero: it.hero || it.image, image: it.image };
    fillStoreFace(heroArt, it.hero || it.image, title, { fit: false });
    heroTitle.textContent = t(hr.kind === 'wishlistDrop' ? 'store.heroDrop' : hr.kind === 'yearLow' ? 'store.heroLow' : 'store.heroFree', { title });
    heroSub.replaceChildren();
    if (free) {
      const when = it.endsAt ? t('store.freeUntil', { date: dateText(it.endsAt) }) : '';
      heroSub.append(h('span', { class: 'sfwhen' }, [t('store.freeNow'), when].filter(Boolean).join(' · ')));
      heroBtn.textContent = t('store.claimEpic');
      heroAction = () => openExternal(it.url);
    } else {
      heroSub.append(priceLine(it.priceNow || it.price));
      heroBtn.textContent = t('store.open');
      heroAction = () => openStorePage(it.key, it.title);
    }
  }

  function renderBody() {
    const home = state.store;
    const tab = state.storeTab;
    cells = [];
    list.className = 'sbody ' + tab;
    list.replaceChildren();
    note.hidden = !(home && home.offline);
    if (!home) { list.append(h('div', { class: 'sempty' }, h('b', null, t('store.loading')))); return; }
    if (tab === 'wishlist') {
      const items = sortWish(home.wishlist || []);
      if (!items.length) {
        const buttons = [];
        if (home.steamSignedIn) buttons.push({ label: t('store.importSteam'), run: doImport });
        buttons.push({ label: t('store.addSearch'), run: () => set({ overlay: 'search' }) });
        const e = emptyBlock(t('store.emptyWish'), t('store.emptyWishHint'), buttons);
        list.append(e.el); cells = [e.row];
      } else {
        const cs = items.map(wishCell);
        list.append(...cs.map((c) => c.el));
        cells = chunk(cs, STORE_COLS);
      }
    } else if (tab === 'free') {
      const items = home.free || [];
      if (!items.length) { const e = emptyBlock(t('store.noFree'), null, []); list.append(e.el); }
      else {
        const rows = [...items].sort((a, b) => (a.state === 'now' ? 0 : 1) - (b.state === 'now' ? 0 : 1)).map(freeRow);
        list.append(...rows.map((r) => r.wrap));
        cells = rows.map((r) => r.row);
      }
    } else {
      const items = home.deals || [];
      if (!items.length) { const e = emptyBlock(t('store.noDeals'), null, []); list.append(e.el); }
      else {
        const cs = items.map(dealCell);
        list.append(...cs.map((c) => c.el));
        cells = chunk(cs, STORE_COLS);
      }
    }
    // pointer: hover = focus, click = activate, right click = menu
    cells.forEach((row, r) => row.forEach((c, i) => {
      c.el.addEventListener('pointerenter', () => { if (fr !== r || fc !== i) { fr = r; fc = i; paint(false); } });
      c.el.addEventListener('click', () => { fr = r; fc = i; c.activate && c.activate(); });
      c.el.addEventListener('contextmenu', (e) => {
        const m = c.menu && c.menu();
        if (!m) return;
        e.preventDefault(); fr = r; fc = i; paint(false);
        openMenu(null, m, { at: { x: e.clientX, y: e.clientY } });
      });
    }));
    // keep the focused item across rebuilds
    let found = false;
    if (focusKey) cells.forEach((row, r) => row.forEach((c, i) => { if (!found && c.item && c.item.key === focusKey) { fr = r; fc = i; found = true; } }));
    if (!found) { fr = 0; fc = 0; }
  }

  const doImport = () => importSteamWishlist();

  function paint(scrollIt) {
    cells.forEach((row, r) => row.forEach((c, i) => c.el.classList.toggle('focus', r === fr && i === fc)));
    const c = cur();
    focusKey = c && c.item ? c.item.key : null;
    if (c && scrollIt) c.el.scrollIntoView({ block: 'nearest' });
    setBackdrop((c && c.item) || heroItem);
    subBtns.forEach((b) => { const on = b.dataset.k === state.storeTab; b.classList.toggle('active', on); b.setAttribute('aria-current', on ? 'true' : 'false'); });
  }

  function render(animate = false) {
    renderHero();
    renderBody();
    paint(false);
    const sig = state.storeTab;
    if (animate || sig !== shownSig) enter([...list.children].slice(0, 12), 0);
    shownSig = sig;
  }

  function selectSub(k) {
    if (k === state.storeTab) return;
    focusKey = null;
    set({ storeTab: k });
  }

  function move(r, c) {
    if (!cells.length) return;
    r = Math.max(0, Math.min(cells.length - 1, r));
    c = Math.max(0, Math.min(cells[r].length - 1, c));
    fr = r; fc = c;
    paint(true);
  }

  subscribe((keys) => {
    if (keys.has('storeTab') || keys.has('store') || keys.has('libVer')) render(keys.has('storeTab'));
    if (keys.has('screen') && state.screen === 'store') {
      markSeen();
      loadStore();
      paint(false);
    }
  });
  render();

  return {
    refresh: loadStore,
    cycleSub(d) {
      const keys = SUBS.map((s) => s[0]);
      selectSub(keys[(keys.indexOf(state.storeTab) + d + keys.length) % keys.length]);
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
        case 'menu': { const c = cur(); const m = c && c.menu && c.menu(); if (m) openMenu(c.el, m); return true; }
        case 'back': set({ screen: 'home' }); return true;
        default: return false;
      }
    },
  };
}
