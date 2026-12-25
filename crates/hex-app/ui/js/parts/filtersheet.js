// The catalogue filter sheet, a panel that slides in from the right: choice and toggle rows, a tag picker view, Reset / Show.
// Back applies and closes.
import { h, ico } from '../dom.js';
import { t, lang } from '../i18n.js';
import { normalize } from '../util.js';
import { openOsk, closeOsk } from './osk.js';
import { moneyText } from './priceline.js';
import { defaultQuery, DISCOUNTS, RATINGS } from '../catalog.js';
import { state } from '../state.js';
import { toast } from './toast.js';
import { openMenu } from './menu.js';
import { reveal } from '../nav.js';
import { unitPx } from '../scale.js';

let el = null, open = false, openedAt = 0;
// A sheet sliding in under a resting mouse pointer must not move the focus.
const hoverOk = () => state.input === 'mouse' && performance.now() - openedAt > 600;
let draft = null, meta = null, onApply = null, start = null;
let wide = false;            // the rare filters of the store are shown too
let always = false;          // the main button applies an unchanged query too
let view = 'main';           // main | tags | all (every tag, filtered by typing)
let rows = [], f = 0;        // main view rows, focused row
let tagCells = [], tf = 0, tcol = 0;   // tag picker cells, focused cell, remembered column
let custom = null;           // another screen's sheet: { title, rows(draft, helpers), defaults(), hint, hintText(draft)?, show | showText(draft): the main button }
const COLS = 2;

export const isSheetOpen = () => open;
export const isSheetTags = () => open && view !== 'main';

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const cycle = (list, cur, d) => list[(Math.max(0, list.findIndex((x) => same(x, cur))) + d + list.length) % list.length];

const RELEASES = [['released', 'sheet.relReleased'], ['soon', 'sheet.relSoon'], ['any', 'sheet.relAny']];
const releaseOf = (q) => (q.comingSoon ? 'soon' : q.releasedOnly ? 'released' : 'any');
const RU = [['any', 'sheet.ruAny'], ['interface', 'sheet.ruInterface'], ['voice', 'sheet.ruVoice'], ['subtitles', 'sheet.ruSubs']];
const DECK = [['any', 'sheet.deckAny'], ['playable', 'sheet.deckPlayable'], ['verified', 'sheet.deckVerified']];

const STEPS = 5;   // more values than this are shown as a list: stepping through them would be blind
const upper = (s) => s.charAt(0).toUpperCase() + s.slice(1);   // like .fs-val
const choice = (id, label, list, get, set, text) => ({ id, label, kind: 'choice',
  value: () => text(get()), step: (d) => set(cycle(list, get(), d)),
  pick: list.length > STEPS ? ({ right, bottom }, done) => openMenu(null, list.map((v) => ({ label: upper(text(v)), check: same(v, get()), run: () => { set(v); done(); } })), { at: { x: right, y: bottom + 10 * unitPx(), right: true }, index: Math.max(0, list.findIndex((v) => same(v, get()))) }) : null });
const toggle = (id, label, key) => ({ id, label, kind: 'toggle', value: () => t(draft[key] ? 'sheet.on' : 'sheet.off'), on: () => draft[key], flip: () => { draft[key] = !draft[key]; } });

function buildRows() {
  if (custom) return [...custom.rows(draft, { choice, toggle }), { id: 'buttons', kind: 'buttons', sel: 0 }];
  const cur = (meta && meta.currency) || 'RUB';
  const prices = [null, ...((meta && meta.priceSteps) || [300, 500, 1000, 2000, 3500]).map((n) => n * 100)];
  const usual = defaultQuery(), used = (...keys) => keys.some((k) => [draft, start].some((q) => !same(q[k], usual[k])));
  const tagName = (id) => { const x = meta && (meta.tags.find((y) => y.id === id) || meta.genres.find((y) => y.id === id)); return x ? x.name : '#' + id; };
  // rare ones wait behind one row; one in use shows at once
  const rare = [
    [choice('release', t('sheet.release'), RELEASES.map((r) => r[0]), () => releaseOf(draft),
      (v) => { draft.comingSoon = v === 'soon'; draft.releasedOnly = v === 'released'; }, (v) => t(RELEASES.find((r) => r[0] === v)[1])), 'comingSoon', 'releasedOnly'],
    [choice('ru', t('sheet.ru'), RU.map((r) => r[0]), () => draft.ru, (v) => { draft.ru = v; }, (v) => t(RU.find((r) => r[0] === v)[1])), 'ru'],
    [choice('deck', t('sheet.deck'), DECK.map((r) => r[0]), () => draft.deck, (v) => { draft.deck = v; }, (v) => t(DECK.find((r) => r[0] === v)[1])), 'deck'],
    [toggle('free', t('sheet.free'), 'freeToPlay'), 'freeToPlay'],
    [toggle('pad', t('sheet.pad'), 'controller'), 'controller'],
    [toggle('ign', t('sheet.hideIgnored'), 'hideIgnored'), 'hideIgnored'],
  ];
  const shown = rare.filter(([, ...keys]) => wide || used(...keys)).map(([r]) => r);
  return [
    { id: 'tags', label: t('sheet.tags'), kind: 'tags', value: () => (!draft.tags.length ? t('sheet.tagsAny') : draft.tags.length <= 2 ? draft.tags.map(tagName).join(', ') : t('sheet.tagsN', { n: draft.tags.length })) },
    choice('price', t('sheet.price'), prices, () => draft.maxPrice, (v) => { draft.maxPrice = v; },
      (v) => (v == null ? t('sheet.priceAny') : t('sheet.priceTo', { price: moneyText({ minor: v, currency: cur }) }))),
    choice('disc', t('sheet.discount'), DISCOUNTS, () => draft.minDiscount, (v) => { draft.minDiscount = v; }, (v) => (v ? t('sheet.discFrom', { n: v }) : t('sheet.discAny'))),
    choice('rating', t('sheet.rating'), RATINGS, () => draft.minRating, (v) => { draft.minRating = v; }, (v) => (v ? t('sheet.ratingFrom', { n: v }) : t('sheet.ratingAny'))),
    toggle('owned', t('sheet.hideOwned'), 'hideOwned'),
    ...shown,
    ...(shown.length < rare.length ? [{ id: 'more', label: t('lf.more'), kind: 'text', value: () => '', edit: () => { wide = true; const had = rows.map((r) => r.id); drawMain(); f = rows.findIndex((r) => !had.includes(r.id)); paintMain(); } }] : []),
    { id: 'buttons', kind: 'buttons', sel: 0 },
  ];
}

function ensureEl() {
  if (el) return el;
  el = h('div', { class: 'fsheet', id: 'fsheet', hidden: true, role: 'dialog', 'aria-label': t('sheet.title') });
  el.addEventListener('pointerdown', (e) => { if (e.target === el) close(true); });
  document.getElementById('app').append(el);
  return el;
}

function drawMain() {
  view = 'main';
  rows = buildRows();
  const list = h('div', { class: 'fs-rows' });
  const foot = h('div', { class: 'fs-foot' });   // only the rows above scroll
  rows.forEach((r, i) => {
    let node;
    if (r.kind === 'buttons') {
      const reset = h('button', { class: 'fs-btn', type: 'button', tabindex: '-1', onclick: () => { r.sel = 1; f = i; doReset(); } }, t('sheet.reset'));
      const show = h('button', { class: 'fs-btn primary', type: 'button', tabindex: '-1', onclick: () => close(true, true) }, (custom && custom.show) || t('sheet.show'));
      node = h('div', { class: 'fs-row buttons' }, show, reset);   // the main one first, as in every dialog
      r.btns = [show, reset];
      r.btns.forEach((b, j) => b.addEventListener('pointerenter', () => { if (hoverOk()) { f = i; r.sel = j; paintMain(); } }));   // one white button with the mouse too
    } else {
      const val = r.kind === 'toggle' ? h('span', { class: 'sw', 'aria-hidden': 'true' }, h('i')) : h('span', { class: 'fs-val' });
      const prev = h('span', { class: 'fs-arrow', onclick: (e) => { e.stopPropagation(); f = i; r.step(-1); refresh(); } }, ico('chevron'));
      const next = h('span', { class: 'fs-arrow right', onclick: (e) => { e.stopPropagation(); f = i; r.step(1); refresh(); } }, ico('chevron'));
      node = h('button', { class: 'fs-row ' + r.kind, type: 'button', tabindex: '-1', dataset: { id: r.id }, 'aria-haspopup': r.pick ? 'menu' : null, onclick: () => { f = i; paintMain(); activate(); } },
        h('span', { class: 'fs-label' }, r.label),
        h('span', { class: 'fs-right' }, r.kind === 'choice' ? prev : r.kind === 'text' ? h('span', { class: 'fs-arrow', style: 'visibility:hidden', 'aria-hidden': 'true' }) : null, val, r.kind === 'choice' ? next : null, (r.kind === 'tags' || r.kind === 'text') ? ico('chevron', 'go') : null));
      r.val = val;
      if (r.kind === 'toggle') r.node = node;
    }
    node.addEventListener('pointerenter', () => { if (hoverOk() && f !== i) { f = i; paintMain(); } });
    r.node = node;
    (r.kind === 'buttons' ? foot : list).append(node);
  });
  el.replaceChildren(h('div', { class: 'fs-panel' }, h('h2', { class: 'fs-title' }, custom ? custom.title : t('sheet.title')), list, custom ? h('p', { class: 'fs-hint', dataset: { id: 'hint' } }, custom.hint) : null, foot));
  refresh();
}

function refresh() {
  rows.forEach((r) => {
    if (r.val && r.kind !== 'toggle') r.val.textContent = r.value();
    if (r.kind === 'toggle') { r.val.classList.toggle('on', !!r.on()); r.node.setAttribute('role', 'switch'); r.node.setAttribute('aria-checked', String(!!r.on())); }
    if (r.kind === 'toggle') r.node.classList.toggle('is-on', !!r.on());
  });
  if (custom && custom.hintText) el.querySelector('.fs-hint[data-id=hint]').textContent = custom.hintText(draft);
  if (custom && custom.showText) rows.find((r) => r.kind === 'buttons').btns[0].textContent = custom.showText(draft);
  paintMain();
}

function paintMain() {
  rows.forEach((r, i) => {
    r.node.classList.toggle('focus', i === f);
    if (r.kind === 'buttons') r.btns.forEach((b, j) => b.classList.toggle('sel', i === f && j === r.sel));
  });
  const r = rows[f];
  r && reveal(r.node);
}

function activate() {
  const r = rows[f];
  if (!r) return;
  if (r.pick) r.pick(r.node.getBoundingClientRect(), refresh);
  else if (r.kind === 'choice') { r.step(1); refresh(); }
  else if (r.kind === 'toggle') { r.flip(); refresh(); }
  else if (r.kind === 'tags') drawTags();
  else if (r.kind === 'text') r.edit(refresh);
  else if (r.kind === 'buttons') { if (r.sel) doReset(); else close(true, true); }
}

function doReset() {
  if (custom) { Object.assign(draft, custom.defaults()); refresh(); return; }
  const keep = { sort: draft.sort, lang: draft.lang };
  Object.assign(draft, defaultQuery(), keep);
  refresh();
}

// Tag picker: genres and popular tags; "All tags" opens a third view with a text filter.
const POPULAR = [3859, 4182, 1685, 3843, 7368, 1775, 4166, 1742, 3964, 3871, 4191, 4026, 3942, 1684, 4747, 4136, 597, 3959, 1663, 1697, 3839, 4726, 4085, 1654,
  6426, 3834, 4115, 1628, 29482, 1677, 1687, 1702, 3810, 1659, 1643];   // Steam tag ids, most used first
const POPULAR_N = 12;
const MAX_TAGS = 5;   // same cap as the backend (hex-shop MAX_TAGS)

/** By localized name; in Russian the names with no Cyrillic go last. */
const latinOnly = (n) => !/[^\u0000-\u024F]/.test(n);
export function sortTags(list, language = lang()) {
  const rank = (x) => (language === 'ru' && latinOnly(x.name) ? 1 : 0);
  return list.slice().sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name, language, { numeric: true, sensitivity: 'base' }));
}

const genreList = () => (meta && meta.genres) || [];
const tagList = () => { const gid = new Set(genreList().map((g) => g.id)); return ((meta && meta.tags) || []).filter((x) => !gid.has(x.id)); };

/** Genres, then the popular tags, plus any chosen one so it can be unchosen. */
function pickList() {
  const tags = tagList();
  const have = new Map(tags.map((x) => [x.id, x]));
  const pop = POPULAR.filter((id) => have.has(id)).slice(0, POPULAR_N).map((id) => have.get(id));
  if (pop.length < POPULAR_N / 2) for (const x of tags) { if (pop.length >= POPULAR_N) break; if (!pop.includes(x)) pop.push(x); }   // popular ids unknown: show the first ones
  for (const id of draft.tags) { const x = have.get(id); if (x && !pop.includes(x)) pop.push(x); }
  return [...sortTags(genreList()), ...sortTags(pop)];
}

/** The mouse moves the mark: only what is marked is white. */
const hovered = (cell) => { cell.b.addEventListener('pointerenter', () => { if (!hoverOk()) return; const n = tagCells.indexOf(cell); if (n !== tf) { tf = n; paintTags(); } }); return cell; };

function chip(tg) {
  const b = h('button', { class: 'fs-tag', type: 'button', tabindex: '-1', dataset: { id: tg.id } }, tg.name);
  b.classList.toggle('is-on', draft.tags.includes(tg.id));
  b.setAttribute('aria-pressed', String(draft.tags.includes(tg.id)));
  const cell = { b, id: tg.id, kind: 'tag' };
  b.addEventListener('click', () => { tf = tagCells.indexOf(cell); toggleTag(); });
  return hovered(cell);
}

/** Row and column of every cell: chips fill a grid of COLS columns, other cells sit alone. */
function place() {
  let r = -1, k = 0;
  for (const c of tagCells) {
    if (c.kind === 'tag') { if (k % COLS === 0) r++; c.row = r; c.col = k % COLS; k++; } else { r++; c.row = r; c.col = 0; k = 0; }
  }
}

/** `from`: back from the list of all tags, onto the row that opened it. */
function drawTags(from = false) {
  view = 'tags';
  closeOsk();
  const chips = pickList().map(chip);
  const grid = h('div', { class: 'fs-tags' }, chips.map((c) => c.b));
  const more = h('button', { class: 'fs-btn fs-more', type: 'button', tabindex: '-1', onclick: () => { tf = tagCells.findIndex((c) => c.kind === 'all'); drawAllTags(); } }, h('span', null, t('sheet.allTags')), ico('chevron', 'go'));
  const done = h('button', { class: 'fs-btn primary fs-done', type: 'button', tabindex: '-1', onclick: () => { drawMain(); } }, t('sheet.back'));
  const empty = !chips.length ? h('p', { class: 'fs-hint' }, t('sheet.metaFail')) : null;
  el.replaceChildren(h('div', { class: 'fs-panel' }, h('h2', { class: 'fs-title' }, t('sheet.tags')), h('p', { class: 'fs-hint top' }, t('sheet.tagsHint')), empty, grid, tagList().length ? more : null, done));
  tagCells = [...chips, ...(tagList().length ? [hovered({ b: more, id: null, kind: 'all' })] : []), hovered({ b: done, id: null, kind: 'done' })];
  place();
  tf = Math.max(0, tagCells.findIndex((c) => (from ? c.kind === 'all' : c.kind === 'tag' && draft.tags.includes(c.id))));
  tcol = tagCells[tf].col;
  paintTags();
}

/** Third view: every tag, filtered by typing (the on-screen keyboard opens on a gamepad). */
function drawAllTags(press = false) {
  view = 'all';
  const find = h('input', { class: 'fs-find', type: 'text', placeholder: t('sheet.tagFind'), 'aria-label': t('sheet.tagFind'), autocomplete: 'off', spellcheck: 'false', maxlength: '40' });
  const grid = h('div', { class: 'fs-tags' });
  const none = h('p', { class: 'fs-hint', hidden: true }, t('sheet.tagNone'));
  const done = h('button', { class: 'fs-btn primary fs-done', type: 'button', tabindex: '-1', onclick: () => drawTags(true) }, t('sheet.back'));
  const inputCell = { b: find, id: null, kind: 'input' }, doneCell = hovered({ b: done, id: null, kind: 'done' });
  const all = sortTags(tagList());
  const fill = () => {
    const q = normalize(find.value.trim());
    const chips = all.filter((x) => !q || normalize(x.name).includes(q)).map(chip);
    grid.replaceChildren(...chips.map((c) => c.b));
    none.hidden = chips.length > 0;
    tagCells = [inputCell, ...chips, doneCell];
    place();
    if (tf >= tagCells.length) tf = 0;
    paintTags(false);
  };
  const leave = () => { if (document.activeElement === find) find.blur(); closeOsk(); tf = tagCells.length > 2 ? 1 : tagCells.length - 1; tcol = tagCells[tf].col; paintTags(); };
  find.addEventListener('input', fill);
  find.addEventListener('focus', () => { tf = 0; paintTags(false); });
  find.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); leave(); }
    else if (e.key === 'Escape') { e.preventDefault(); if (find.value) { find.value = ''; fill(); } else drawTags(true); }
  });
  el.replaceChildren(h('div', { class: 'fs-panel' }, h('h2', { class: 'fs-title' }, t('sheet.allTagsTitle')), find, grid, none, done));
  tagCells = [inputCell, doneCell];
  fill();
  tf = 0; tcol = 0; paintTags(false);
  if (state.input === 'pad') openOsk(find, { press, ondone: leave });
  else find.focus();
}

function toggleTag() {
  const c = tagCells[tf];
  if (!c) return;
  if (c.kind === 'done') { if (view === 'all') drawTags(true); else drawMain(); return; }
  if (c.kind === 'all') { drawAllTags(true); return; }
  if (c.kind === 'input') { if (state.input === 'pad') openOsk(c.b, { press: true, ondone: () => { c.b.blur(); tf = Math.min(1, tagCells.length - 1); paintTags(); } }); else c.b.focus(); return; }
  if (!draft.tags.includes(c.id) && draft.tags.length >= MAX_TAGS) { toast(t('sheet.tagsMax')); return; }
  draft.tags = draft.tags.includes(c.id) ? draft.tags.filter((x) => x !== c.id) : [...draft.tags, c.id];
  c.b.classList.toggle('is-on', draft.tags.includes(c.id));
  c.b.setAttribute('aria-pressed', String(draft.tags.includes(c.id)));
}

function paintTags(scroll = true) {
  tagCells.forEach((c, i) => c.b.classList.toggle('focus', i === tf));
  const c = tagCells[tf];
  if (scroll && c && c.kind !== 'input') reveal(c.b);
}

/** Move on the cell layout, remembering the column across up/down. */
function tagMove(cmd) {
  const n = tagCells.length, cur = tagCells[tf];
  const vert = (d) => {
    const r = Math.max(0, Math.min(tagCells[n - 1].row, cur.row + d));
    const line = tagCells.filter((c) => c.row === r);
    tf = tagCells.indexOf(line[Math.min(tcol, line.length - 1)]);
  };
  switch (cmd) {
    case 'left': tf = Math.max(0, tf - 1); tcol = tagCells[tf].col; break;
    case 'right': tf = Math.min(n - 1, tf + 1); tcol = tagCells[tf].col; break;
    case 'up': vert(-1); break;
    case 'down': vert(1); break;
    case 'pageLeft': tf = Math.max(0, tf - COLS * 5); tcol = tagCells[tf].col; break;
    case 'pageRight': tf = Math.min(n - 1, tf + COLS * 5); tcol = tagCells[tf].col; break;
    case 'first': tf = 0; break;
    case 'last': tf = n - 1; break;
    case 'accept': toggleTag(); return;
    case 'back': case 'filters': if (view === 'all') drawTags(true); else drawMain(); return;
    default: return;
  }
  paintTags();
}

/** `query` is copied; `onapply(query)` runs on close when something changed, with `always` on the main button in any case.
 *  `rows` marks another screen's sheet (see `custom`). */
export function openFilters(query, metaData, apply, spec = null) {
  custom = spec && spec.rows ? spec : null; always = !!(spec && spec.always);
  draft = JSON.parse(JSON.stringify(query));
  start = JSON.parse(JSON.stringify(query));
  meta = metaData; onApply = apply; f = 0; wide = false;
  openedAt = performance.now();
  const ae = document.activeElement; if (ae && ae !== document.body && ae.blur) ae.blur();   // no ring left behind the sheet
  ensureEl();
  drawMain();
  el.hidden = false;
  open = true;
  requestAnimationFrame(() => el.classList.add('shown'));
}

/** Give the sheet new metadata that arrived after it opened (genres load late). */
export function updateFiltersMeta(metaData) {
  if (!open) return;
  meta = metaData;
  if (view === 'main') { const keep = f; drawMain(); f = keep; paintMain(); }
  else if (view === 'tags' && !tagCells.some((c) => c.kind === 'tag')) drawTags();   // the picker was open empty: fill it in
}

/** Counts and lines again, when what they depend on arrived after the sheet was opened. */
export function refreshSheet(spec) { if (open && spec && custom === spec && view === 'main') refresh(); }

export function closeFilters() { close(false); }

function close(applyIt, asked = false) {
  if (!open) return;
  closeOsk();
  open = false;
  el.classList.remove('shown');
  const changed = !same(draft, start) || (asked && always);
  const cb = onApply, q = draft;
  setTimeout(() => { if (!open) el.hidden = true; }, 220);
  if (applyIt !== false && changed && cb) cb(q);
}

export function sheetCommand(cmd) {
  if (view === 'tags' || view === 'all') { tagMove(cmd); return true; }
  const r = rows[f];
  switch (cmd) {
    case 'up': f = Math.max(0, f - 1); paintMain(); break;
    case 'down': f = Math.min(rows.length - 1, f + 1); paintMain(); break;
    case 'first': f = 0; paintMain(); break;
    case 'last': f = rows.length - 1; paintMain(); break;
    case 'left': case 'right':
      if (r.kind === 'choice') { r.step(cmd === 'left' ? -1 : 1); refresh(); }
      else if (r.kind === 'buttons') { r.sel = cmd === 'left' ? 0 : 1; paintMain(); }
      else if (r.kind === 'toggle') { r.flip(); refresh(); }
      else if (r.kind === 'tags' && cmd === 'right') drawTags();
      else if (r.kind === 'text' && cmd === 'right') r.edit(refresh);
      break;
    case 'accept': activate(); break;
    case 'back': case 'filters': close(true); break;
    default: break;
  }
  return true;
}
