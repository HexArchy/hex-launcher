// Search: full-screen dimmed overlay, big input line, results as square tiles in two sections (opened from the Store, its section is the first):
// "В библиотеке" (games you have), up to five settings, screens and actions (js/searchfind.js, never doing anything by themselves) and "В магазине" (Steam store search for your region). An owned game shows up only as owned.
import { h, ico } from '../dom.js';
import { flyToPage } from '../parts/fly.js';
import { onNetworkBack } from '../offline.js';
import { api } from '../ipc.js';
import { state, set, subscribe, pageFromOverlay, takeOverlayAt, returnTo, gameById, recentlyPlayed, isChild } from '../state.js';
import { searchGames, warmSearch } from '../libsearch.js';
import { play } from '../actions.js';
import { emptyState } from '../parts/empty.js';
import { t } from '../i18n.js';
import { debounce } from '../util.js';
import { say } from '../parts/a11y.js';
import { repeated, setFocusCell, COLS, STORE_COLS } from './grid.js';
import { createVGrid } from './vgrid.js';
import { createStoreCard, keepFaces } from '../parts/storecard.js';
import { openStorePage } from '../shop.js';
import { openOsk, closeOsk, isOskOpen, oskTarget } from '../parts/osk.js';
import { unitPx } from '../scale.js';
import { reveal } from '../nav.js';
import { unfinished } from '../ime.js';
import { learn } from '../settingsindex.js';
import { findPlaces, ready } from '../searchfind.js';
import { nameIn } from '../searchwords.js';
import { holdsKey } from '../keyshape.js';
import { redeemRow } from '../redeem.js';

export function mountSearch(root) {
  const input = h('input', { class: 's-input', type: 'text', placeholder: t('search.placeholder'), autocomplete: 'off', spellcheck: 'false', 'aria-label': t('search.placeholder') });
  const bar = h('div', { class: 's-bar' }, ico('search'), input);
  const hint = h('p', { class: 's-hint', hidden: true });   // only for the search row that asks for a game's key
  // the last few things searched for (kept in this webview's storage, only on this PC): one press runs them again
  const qrow = h('div', { class: 's-qrow', hidden: true });
  const libHead = h('h2', { class: 's-head', hidden: true }, t('search.inLibrary'));
  const grid = h('div', { class: 'lib-grid', role: 'listbox', 'aria-label': t('search.inLibrary') });
  const setHead = h('h2', { class: 's-head rows', hidden: true }, t('search.inSettings'));
  const sets = h('div', { class: 's-sets', hidden: true });
  const storeHead = h('h2', { class: 's-head', hidden: true }, t('search.inStore'));
  const sgrid = h('div', { class: 'sgrid s-sgrid' });
  const storeNote = h('div', { class: 's-note', hidden: true });
  const note = h('div', { class: 's-none' });
  const mine = [libHead, grid, setHead, sets], shop = [storeHead, sgrid, storeNote];
  const scroll = h('div', { class: 'lib-scroll s-scroll' }, hint, qrow, ...mine, ...shop, note);
  root.append(h('button', { class: 'st-back ringable', type: 'button', tabindex: '-1', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back')), bar, scroll);
  const leave = () => { if (state.searchFrom) returnTo(state.searchFrom, { searchFrom: null }); else set({ overlay: null }); };
  // one letter matches most of a big library: only the rows in view are built
  let libFocus = null;             // id of the focused library tile
  const vg = createVGrid({ scroll, grid, showSource: false, offset: () => grid.offsetTop, focusId: () => libFocus });
  // The native caret sits flush against the last letter; this one is drawn a small gap further (measured on a hidden copy of the text).
  const caret = h('i', { class: 's-caret', 'aria-hidden': 'true' });
  const ruler = h('span', { class: 's-ruler', 'aria-hidden': 'true' });
  bar.append(caret, ruler);
  function placeCaret() {
    const on = document.activeElement === input || (isOskOpen() && oskTarget() === input);
    caret.hidden = !on || (input.selectionStart !== input.selectionEnd && document.activeElement === input);
    if (caret.hidden) return;
    ruler.textContent = input.value.slice(0, input.selectionStart == null ? input.value.length : input.selectionStart);
    const gap = ruler.textContent && (input.selectionStart == null || input.selectionStart === input.value.length) ? 16 * unitPx() : 0;
    caret.style.left = Math.max(0, input.offsetLeft + ruler.offsetWidth - input.scrollLeft + gap) + 'px';
  }
  let careting = 0;   // a letter tells of itself three times: placed once, in the frame that shows it
  const caretSoon = () => { careting ||= requestAnimationFrame(() => { careting = 0; placeCaret(); }); };
  ['input', 'keyup', 'click', 'focus', 'blur', 'scroll'].forEach((ev) => input.addEventListener(ev, caretSoon));
  document.addEventListener('selectionchange', () => { if (state.overlay === 'search') caretSoon(); });
  new MutationObserver(caretSoon).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });


  const QKEY = 'hex.searchRecent', QMAX = 6;
  const loadQ = () => { try { const v = JSON.parse(localStorage.getItem(QKEY) || '[]'); return Array.isArray(v) ? v.filter((x) => typeof x === 'string' && !holdsKey(x)).slice(0, QMAX) : []; } catch { return []; } };
  function rememberQ() {
    const q = input.value.trim();
    if (q.length < 2 || holdsKey(q)) return;   // a game's key is kept nowhere
    const rest = loadQ().filter((x) => x.toLowerCase() !== q.toLowerCase());
    try { localStorage.setItem(QKEY, JSON.stringify([q, ...rest].slice(0, QMAX))); } catch { /* storage off: nothing to remember */ }
  }
  let qList = [];                  // recent queries shown while nothing is typed

  let libList = [], setList = [], shopList = [];
  let shopState = 'idle';          // idle | loading | done | hidden (no answer: the section stays out of the way)
  let learned = false;             // asked once per opening what this PC has (settingsindex.js)
  let fi = -1;                     // index into flat(); -1: the input has the focus
  let ticket = 0;
  let left = null;                 // a result opened a screen of its own: closing it comes back here
  let shopTerm = '';               // what the store is asked for: the query, or the name of the game in it
  let answered = null;             // the store's last answer: { term, items }, for the way back from one of its games
  let wanted = null;               // the store card to return to when its results arrive

  // focus order: recent queries (one row), library tiles, settings, store cards; opened from the Store, its cards before the rest
  let order = ['q', 'lib', 'set', 'store'];
  const FOUND = {
    q: () => (isOskOpen() ? [] : qList).map((q) => ({ kind: 'q', id: q })), lib: () => libList.map((g) => ({ kind: 'lib', id: g.id })),
    set: () => setList.map((s) => ({ kind: 'set', id: setId(s), item: s })), store: () => shopList.map((s) => ({ kind: 'store', id: s.key, item: s })),
  };
  const flat = () => order.flatMap((k) => FOUND[k]());
  const shopFirst = () => order[1] === 'store';
  function arrange() {
    const first = state.screen === 'store';
    if (first === shopFirst()) return;
    order = first ? ['q', 'store', 'lib', 'set'] : ['q', 'lib', 'set', 'store'];
    scroll.append(...(first ? [...shop, ...mine] : [...mine, ...shop]), note);
  }
  const setId = (s) => s.page + '/' + s.key;
  // a game's key stands last, below everything that was found
  const settingsFor = (q) => [...(holdsKey(q) ? [] : findPlaces(q)), ...(isChild() ? [] : redeemRow(q, () => sets.lastElementChild))];
  const isKey = (s) => !!s && s.page === 'redeem';
  const colsOf = (s) => ({ q: Infinity, lib: COLS, set: 1, store: STORE_COLS })[order[s]];   // of the four sections
  const lens = () => order.map((k) => FOUND[k]().length);
  const start = (s) => lens().slice(0, s).reduce((a, b) => a + b, 0), startOf = (k) => start(order.indexOf(k));
  const sectionOf = (i) => { let s = 0; while (s < 3 && i >= start(s + 1)) s++; return s; };

  /** What Enter in the field opens: the best match. Nothing while the field is empty, and a game's key is only marked by the first Enter. */
  const enterOpens = () => { const x = input.value.trim() ? flat()[0] : null; return x && !isKey(x.item) ? x : null; };

  function paint(scrollIt) {
    const cur = fi >= 0 ? flat()[fi] : null;
    const inLib = !!cur && cur.kind === 'lib';
    libFocus = inLib ? cur.id : null;
    if (inLib && scrollIt && !vg.has(cur.id)) vg.reveal(fi - startOf('lib'));
    setFocusCell(grid, libFocus, !!scrollIt && inLib);
    let target = null;
    // the focus is in the field: what Enter opens has a ring as well. Not with a gamepad, whose A opens the keyboard there
    const first = fi < 0 && state.input !== 'pad' ? enterOpens() : null;
    const is = (x, kind, id) => !!x && x.kind === kind && x.id === id;
    const mark = (c, kind, id, cls) => { const on = is(cur, kind, id); if (cls) c.classList.toggle(cls, on); c.classList.toggle('first', is(first, kind, id)); if (on && kind !== 'q') target = c; };
    for (const c of qrow.children) mark(c, 'q', c.dataset.q, 'focus');
    for (const c of grid.children) c.classList.toggle('first', is(first, 'lib', c.dataset.id));
    for (const c of sgrid.children) mark(c, 'store', c.dataset.key, 'focus');
    for (const c of sets.children) mark(c, 'set', c.dataset.id, 'on');
    if (target && scrollIt) reveal(target);
  }

  function renderLib() {
    libHead.hidden = !libList.length;
    grid.hidden = !libList.length;
    vg.setList(libList, { marked: repeated(libList) });
  }
  function renderSets() {
    sets.replaceChildren(...setList.map((s) => h('button', { class: 'st-row ringable s-set', type: 'button', tabindex: '-1', dataset: { id: setId(s) }, onclick: () => { rememberQ(); openSetting(s); } },
      h('span', { class: 'st-tx' }, h('span', { class: 'st-l' }, s.label), s.where ? h('span', { class: 'st-d' }, s.where) : null), h('span', { class: 'st-go' }, ico('chevron')))));
    sets.hidden = setHead.hidden = !setList.length;
    setHead.textContent = t(isKey(setList[0]) ? 'rk.head' : 'search.inSettings');
  }
  let told = '';
  function renderShop() {
    const faces = [...sgrid.querySelectorAll('.sface')];
    sgrid.replaceChildren(...shopList.map((s) => createStoreCard(s)));
    keepFaces(faces, sgrid);
    const term = input.value.trim();
    const show = term.length >= 2 && (shopState === 'loading' || shopState === 'done') && !(shopState === 'done' && !shopList.length && setList.length);   // something was found: an empty shop is no news
    storeHead.hidden = !show;
    const shopHead = t(shopList.length && shopList.every((s) => s.guess) ? 'search.guess' : 'search.inStore');   // the store has nothing of that name, but something close to it
    storeHead.textContent = shopHead;
    sgrid.hidden = !shopList.length;
    storeNote.hidden = !(show && !shopList.length);
    storeNote.textContent = shopState === 'loading' ? t('search.storeLoading') : t('search.storeNone');
    // nothing anywhere: one plain line
    const term2 = input.value.trim();
    const none = !!term2 && !(holdsKey(term2) && !isChild()) && !libList.length && !setList.length && !shopList.length && shopState !== 'loading';
    const shop = !isChild() && !state.offline;   // a child has no store, and without network it has no answer
    // no way to the catalogue from here: it has no field for a word, and the shop has just been asked for this one
    const e = none ? emptyState({ title: t('search.none'), hint: t(!shop && !isChild() ? 'search.noneOffline' : shopState === 'hidden' ? 'cat.offline' : 'search.noneChild'), acts: [] }) : null;
    note.replaceChildren(...(e ? [e.el] : []));
    if (none) storeNote.hidden = true, storeHead.hidden = true;
    // the focus stays in the field: a reader is told what Enter opens, or that there is nothing
    const word = none ? t('search.none') : term2 && shopFirst() && shopList.length ? shopHead + ': ' + shopList[0].title : term2 && libList.length ? t('search.inLibrary') + ': ' + libList[0].title : term2 && setList.length ? (isKey(setList[0]) ? '' : t('search.inSettings') + ': ') + setList[0].label + (setList[0].named ? ', ' + setList[0].where : '') : term2 && shopList.length ? shopHead + ': ' + shopList[0].title : '';
    if (word !== told) { told = word; if (word) say(word); }
  }

  function run() {
    const q = input.value;
    const empty = !q.trim();
    const name = empty || holdsKey(q) ? '' : nameIn(q);   // "играть hades" is hades
    libList = empty ? recentlyPlayed(COLS) : searchGames(q);   // nothing typed yet: the games you played last
    if (name && !libList.length) libList = searchGames(name);
    qList = empty ? loadQ() : [];
    qrow.replaceChildren(...qList.map((x) => h('button', { class: 'cbtn ghost s-q', type: 'button', tabindex: '-1', dataset: { q: x }, onclick: () => useQ(x) }, ico('search'), h('span', null, x))));
    qrow.hidden = !qList.length;
    // one calm row: pills that would wrap to a second line are left out (and out of the focus order)
    const kids = [...qrow.children];
    if (kids.length > 1 && kids[0].offsetParent) {
      const top = kids[0].offsetTop, keep = kids.findIndex((k) => k.offsetTop > top);
      if (keep > 0) { kids.slice(keep).forEach((k) => k.remove()); qList = qList.slice(0, keep); }
    }
    hint.hidden = true;
    libHead.textContent = t(empty ? 'search.recent' : 'search.inLibrary');
    shopList = [];
    setList = settingsFor(q);
    // the very name of a place: a game that only sounds like it ("настройки", Counter-Strike) does not stand before it
    const low = q.trim().toLowerCase();
    if (setList.length && setList[0].label.toLowerCase() === low) libList = libList.filter((g) => g.title.toLowerCase().includes(low));
    else if (libList.length && setList.length && setList[0].exact) libList = searchGames(q, true);   // the same for a word of its name ("аккаунт")
    if (!learned && q.trim().length > 2) { learned = true; Promise.all([learn(), ready()]).then(() => { if (state.overlay === 'search') again(); }); }
    renderLib(); renderSets();
    const term = shopTerm = name || q.trim();
    ticket++;
    // "удалить hades" is about a game you have: the shop has no answer to it
    if (term.length >= 2 && !isChild() && !holdsKey(term) && !(setList.some((s) => s.named) && !name)) { shopState = 'loading'; askStore(term, ticket); } else shopState = 'idle';
    renderShop();
    fi = -1; paint(false);
  }

  /** The focus stays on what had it. When that is gone (another list, an answer that never came) it is in the field: never nowhere. */
  function stay(keep) {
    if (keep) fi = flat().findIndex((x) => x.kind === keep.kind && x.id === keep.id);
    if (fi < 0 && state.overlay === 'search') input.focus();
  }
  /** The answer came: a setting may have joined or gone. */
  function again() {
    const keep = fi >= 0 ? flat()[fi] : null;
    setList = settingsFor(input.value);
    renderSets(); renderShop();
    stay(keep); paint(false);
  }
  const askStore = debounce(async (term, my) => {
    if (my !== ticket) return;
    let items;
    try { items = await api.shopSearch(term); } catch { items = null; }
    if (my !== ticket || state.overlay !== 'search') return;
    if (!Array.isArray(items)) { shopState = shopList.length ? 'done' : 'hidden'; wanted = null; renderShop(); paint(false); return; }
    answered = { term, items };
    showStore(items);
  }, 300);
  function showStore(items) {
    // an owned game appears in the library section (matched by store id / title in the backend), never as something to buy
    const have = new Set(libList.map((g) => g.id));
    for (const s of items) {
      const gid = s.ownership && s.ownership.owned && s.ownership.gameId;
      const g = gid && gameById(gid);
      if (g && !have.has(g.id)) { libList = [...libList, g]; have.add(g.id); }
    }
    const keep = fi >= 0 ? flat()[fi] : null;
    // owned and found in the library: shown there; owned but not matched: stays in the store section with its "In library" mark
    shopList = items.filter((s) => !(s.ownership && s.ownership.owned && s.ownership.gameId && gameById(s.ownership.gameId)));
    shopState = 'done';
    if (shopFirst()) { renderShop(); renderLib(); } else { renderLib(); renderShop(); }   // the tiles in view are drawn by where they stand
    if (wanted && fi < 0) { fi = flat().findIndex((x) => x.id === wanted); wanted = null; if (fi >= 0) input.blur(); paint(true); return; }
    wanted = null;
    stay(keep);
    paint(shopFirst());   // the cards came in above the focus
  }
  onNetworkBack(() => { if (state.overlay === 'search' && !shopList.length && ['hidden', 'done'].includes(shopState)) askStore(shopTerm, ++ticket); });

  function useQ(x) { input.value = x; run(); input.focus(); input.setSelectionRange(x.length, x.length); }
  function focusResult(i) {
    const n = flat().length;
    if (!n) { focusInput(); return; }
    fi = Math.max(0, Math.min(n - 1, i));
    input.blur();
    paint(true);
  }
  /** Enter in the field: what is marked, by the pointer too. */
  function enter() { const x = flat()[fi] || enterOpens(); if (x) openItem(x); else focusResult(0); }
  function focusInput() { fi = -1; paint(false); input.focus(); }
  let keying = false;   // a key is being typed: the letters and digits of an address, no Cyrillic
  const showKeys = (press) => openOsk(input, { press: press === true, kind: keying ? 'url' : 'text', onclose: () => { if (state.overlay === 'search' && flat().length) focusResult(0); } });   // Back as well as Done: a field without its keyboard is no place to stand
  function openGame(id) { if (String(id).startsWith('addon:')) { set({ overlay: null }); play(id); return; } const at = { q: input.value, id }; flyToPage(grid.querySelector(`.lcell[data-id="${CSS.escape(id)}"]`), () => pageFromOverlay(id, at)); }
  const openShop = (s) => openStorePage(s.key, s.title, s, { q: input.value, id: s.key });
  function pasteKey() { keying = true; input.value = ''; run(); hint.textContent = t('rk.placeHint'); hint.hidden = false; say(hint.textContent); focusInput(); if (state.input === 'pad') showKeys(); }
  function openSetting(s) {
    const at = { q: input.value, id: setId(s) };
    left = s.run ? { screen: state.screen, pageId: state.pageId, at, gone: false } : null;
    if (s.run) { s.run({ ...at, pasteKey }); return; }
    const own = s.key.startsWith('nav-');   // a page opens itself, a row is shown on its page
    set({ overlay: 'settings', overlayAt: { page: own ? s.key.slice(4) : s.page, key: own ? null : s.key, from: at } });
  }
  function openItem(x) {
    if (x.kind === 'q') { useQ(x.id); return; }
    rememberQ();   // a query that led to a game is worth offering again
    if (x.kind === 'lib') openGame(x.id); else if (x.kind === 'set') openSetting(x.item); else openShop(x.item);
  }

  function vertical(dir) {
    const n = flat().length;
    if (!n) return focusInput();
    if (fi < 0) { focusResult(0); return; }
    const s = sectionOf(fi), len = lens(), lo = start(s), cols = colsOf(s), col = s ? (fi - lo) % cols : 0;
    if (fi + dir * cols >= lo && fi + dir * cols < lo + len[s]) return focusResult(fi + dir * cols);
    let to = s + dir;
    while (to >= 0 && to < 4 && !len[to]) to += dir;
    if (to < 0) return focusInput();
    if (to > 3) return;
    const row = dir > 0 || !to ? 0 : Math.floor((len[to] - 1) / colsOf(to)) * colsOf(to);   // from below: its last row
    focusResult(start(to) + Math.min(len[to] - 1, row + (to ? Math.min(col, colsOf(to) - 1) : 0)));
  }

  input.addEventListener('input', (e) => { if (!unfinished(e)) { run(); stay(); } });
  input.addEventListener('compositionend', run);   // `stay`: Ctrl+Z of the browser changes the field also while a result has the focus
  input.addEventListener('focus', () => { if (fi >= 0) { fi = -1; paint(false); } });   // Tab came back to it: one ring at a time
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { e.preventDefault(); if (!e.repeat) enter(); }
    else if (e.key === 'ArrowDown' || e.key === 'Tab') { e.preventDefault(); if (!e.shiftKey) focusResult(0); }   // the browser's Tab would leave the field for nothing
    else if (e.key === 'Escape') { e.preventDefault(); leave(); }
    e.stopPropagation();
  });
  qrow.addEventListener('pointerover', (e) => { const c = e.target.closest('.s-q'); if (c) { fi = qList.indexOf(c.dataset.q); paint(false); } });
  sets.addEventListener('pointerover', (e) => { const c = e.target.closest('.s-set'); if (c) { fi = startOf('set') + [...sets.children].indexOf(c); paint(false); } });
  grid.addEventListener('pointerover', (e) => { const c = e.target.closest('.lcell'); if (c) { const i = libList.findIndex((g) => g.id === c.dataset.id); if (i >= 0) { fi = startOf('lib') + i; paint(false); } } });
  grid.addEventListener('click', (e) => { const c = e.target.closest('.lcell'); if (c) { rememberQ(); openGame(c.dataset.id); } });
  grid.addEventListener('dblclick', (e) => { const c = e.target.closest('.lcell'); if (c) { set({ overlay: null }); play(c.dataset.id); } });
  sgrid.addEventListener('pointerover', (e) => { const c = e.target.closest('.scard'); if (c) { const i = shopList.findIndex((s) => s.key === c.dataset.key); if (i >= 0) { fi = startOf('store') + i; paint(false); } } });
  sgrid.addEventListener('click', (e) => { const c = e.target.closest('.scard'); if (c) { const s = shopList.find((x) => x.key === c.dataset.key); if (s) { rememberQ(); openShop(s); } } });

  subscribe((keys) => {
    if (keys.has('input') && state.overlay === 'search') paint(false);
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'search', back = left;
    if (on || !state.overlay) left = null; else if (left) left.gone = true;
    if (back && back.gone && !state.overlay && state.screen === back.screen && state.pageId === back.pageId) { set({ overlay: 'search', overlayAt: back.at }); return; }
    root.hidden = !on;
    if (on) arrange();
    const at = on && takeOverlayAt();
    if (on && (!at || at.paste) && !keys.has('searchFrom')) state.searchFrom = null;   // opened anew, over no screen of the menu
    if (at && at.keep && !at.id) { requestAnimationFrame(() => root.classList.add('shown')); input.value = at.q; run(); input.focus(); }   // back in the field
    else if (at && at.paste) { requestAnimationFrame(() => root.classList.add('shown')); pasteKey(); }   // "Redeem a game key" of a store page
    else if (at) {   // back from a found game: the same results, the focus on that game
      requestAnimationFrame(() => root.classList.add('shown'));
      input.value = at.q; run();
      fi = flat().findIndex((x) => (x.kind === 'lib' || x.kind === 'set') && x.id === at.id);
      if (fi < 0) { wanted = at.id; input.focus(); } else paint(true);   // a store card: once the store has answered
      if (answered && answered.term === shopTerm && shopState === 'loading') showStore(answered.items);   // at once; the store is asked again behind it. Without an answer the card waits for one
    } else if (on) { warmSearch(); setTimeout(ready, 60); requestAnimationFrame(() => root.classList.add('shown')); if (!input.value) run(); input.focus(); if (state.input === 'pad') requestAnimationFrame(showKeys); }
    else {
      ticket++; closeOsk(); keying = false;
      root.classList.remove('shown'); input.value = ''; input.blur(); learned = false; libList = []; setList = []; shopList = []; qList = []; renderSets(); qrow.replaceChildren(); qrow.hidden = true; shopState = 'idle';
      vg.setList([]); libHead.hidden = true; hint.hidden = true; renderShop();
    }
  });

  return {
    here: () => ({ q: input.value, id: document.activeElement === input ? null : (flat()[fi] || {}).id }),
    /** Open with an initial character (typing anywhere). Open already: more keys came while this file was loading. */
    open(text = '') { if (state.overlay === 'search') text = input.value + text; set({ overlay: 'search' }); if (text) { input.value = text; run(); } },
    command(cmd) {
      if (document.activeElement === input && cmd !== 'back') {
        if (cmd === 'accept' && state.input === 'pad') { showKeys(true); return true; }
        if (cmd === 'accept') { enter(); return true; }
        if (cmd === 'down') { focusResult(0); return true; }
        return false;
      }
      switch (cmd) {
        case 'left': focusResult(fi - 1); return true;
        case 'right': focusResult(fi + 1); return true;
        case 'down': vertical(1); return true;
        case 'up': vertical(-1); return true;
        case 'accept': { const x = flat()[fi]; if (x) openItem(x); return true; }
        case 'back': leave(); return true;
        default: return true;
      }
    },
  };
}
