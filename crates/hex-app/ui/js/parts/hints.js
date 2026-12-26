// The hint bar at the bottom: what the buttons do right now. Glyphs follow the last input device; with the mouse it hides.
import { state, subscribe, gameById, SPECIAL_LIB } from '../state.js';
import { isMenuOpen, isSubMenu } from './menu.js';
import { isSheetOpen, isSheetTags } from './filtersheet.js';
import { isAskOpen, isChoiceOpen } from './ask.js';
import { isPinOpen, pinHints } from './pinpad.js';
import { isOskOpen } from './osk.js';
import { isJoinFocused } from './joincard.js';
import { isPromptOpen, promptHints } from './prompt.js';
import { isUpdateOpen, updateHints } from './update.js';
import { isCouchOpen, couchHints } from './couch.js';
import { canGoNext } from '../undo.js';
import { isInHead } from '../backarrow.js';
import { hintNodes } from './glyphs.js';
import { startHint } from './gameblock.js';
import { mediaHints } from '../media.js';
import { everySeen } from './quiet.js';

const $ = (sel) => document.querySelector(sel);
/** The one marked thing of a screen: what "yes" is about. */
const MARKED = ':is(.focus, .is-focus, .on)';
/** "Yes" by what is marked: nothing for a thing that only tells or does nothing right now, what happens to the game for its tile, picture or main button, else `word`. */
function yes(el, word = 'hint.select') {
  if (!el || el.matches('[data-fact], [aria-disabled="true"], :disabled')) return [];
  const g = el.dataset.id && el.matches('.play, .wp-art, .nx-art, .wtile') ? gameById(el.dataset.id) : null;
  const does = g ? startHint(g) : word;
  return does ? [['accept', does]] : [];
}
/** A page of rows (parts/rows.js), or the button of one that is empty: "Actions" only where the marked row has some. */
function rowHints(id) {
  const row = $(`#${id} .st-row.on`), el = row || $(`#${id} .empty-page:not([hidden]) .empty-btn.is-focus`);
  return [...(row && row.dataset.kind === 'item' ? [] : yes(el)), ...(row && row.querySelector('.st-more:not([hidden])') ? [['menu', 'hint.actions']] : [])];
}
/** The top bar or the tabs of a screen have the focus: only what works from there. */
const inZone = () => document.documentElement.classList.contains('in-zone');
/** The tabs and buttons over the library: "Actions" are those of the library there (js/input.js). */
const inLibHead = () => !!document.activeElement?.closest?.('#lib-head');
/** On the magnifier of the top bar: the button that searches from everywhere, told where one took the long way to it. */
const found = () => (inZone() && document.activeElement?.matches('[data-find]') ? [['search', 'top.search']] : []);
/** "Yes" on Home: the game of the big tile starts, the library opens. */
function homeYes() {
  if (inZone() || $('#home.no-games')) return [['accept', 'hint.select']];
  if (state.homeRows) return yes($('#home .wtile.focus'));
  return state.focusId === SPECIAL_LIB ? [['accept', 'hint.open']] : yes($('#home .gblock .play'));
}
/** "Yes" on a game's page and on a page of the store: the marked button, on their second screen the marked card. */
const pageYes = (id) => yes($(`#${id}.det .pdet ${MARKED}`) || $(`#${id}:not(.det) ${MARKED}`));

function whatPlayHints() {
  const el = $('#whatplay').classList, next = el.contains('next');
  if (el.contains('moving')) return [['sides', 'nx.move'], ['accept', 'hint.done']];
  const on = $('#whatplay :is(.wp-art, .nx-art).focus, #whatplay .wp-btns .is-focus');   // a game or one of its buttons
  return [...(state.undo ? [['undo', 'hint.undo']] : []), ...yes(on || $(`#whatplay ${MARKED}`)), ...(on && (!next || document.querySelectorAll('#whatplay .nx-tile').length > 1) ? [['menu', next ? 'nx.move' : el.contains('last') ? 'wp.putOff' : 'wp.another']] : []), ...(el.contains('two') ? [['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
}

function statsHints() {
  const has = (s) => document.querySelector('#stats ' + s), day = has('.stt-day.on');
  const month = has('.stt-pick:not(.dim)') ? [['page', 'hint.month']] : [];
  if (day) return [['sides', 'stats.h.day'], ...(day.classList.contains('none') ? [] : [['accept', 'hint.open']]), ['tabs', 'hint.tabs'], ...month, ['back', 'hint.back']];
  return [...(state.undo ? [['undo', 'hint.undo']] : []), ['accept', has('.empty .on') ? 'hint.select' : 'hint.open'], ...(has('.hist-row.on:not(.out)') ? [['menu', 'hint.actions']] : []), ['tabs', 'hint.tabs'], ...month, ['back', 'hint.back']];
}

/** "Arrange Home": the marked row has another one of its group to change places with. */
function movable() {
  const group = /^(pin|hr)-/.exec($('#arrange .st-row.on')?.dataset.key || '')?.[0];
  return !!group && [...document.querySelectorAll('#arrange .st-row')].filter((r) => r.dataset.key.startsWith(group)).length > 1;
}

/** The overlays that are a list of rows and nothing else. */
const ROWS = ['copies', 'manage', 'artpick', 'artedit', 'saves', 'mods', 'gamescreen', 'gamehelp', 'downloads', 'folderscan'];

/** Hints for the current context: [[button, label key], ...]. Where Tab went on from the marked thing, "yes" is about what it went to. */
export function currentHints() {
  const list = hintsHere();
  if (!document.documentElement.classList.contains('off-mark')) return list;
  return [...yes(document.activeElement), ...list.filter(([b]) => b !== 'accept')];
}
function hintsHere() {
  if (isCouchOpen()) return couchHints();
  if (isUpdateOpen()) return updateHints();
  if (isOskOpen()) return [];   // the keyboard has its own line
  if (isAskOpen()) return [['accept', 'hint.select'], ['back', isChoiceOpen() ? 'hint.close' : 'hint.cancel']];
  if (isMenuOpen()) return [['accept', 'hint.select'], ['back', isSubMenu() ? 'hint.back' : 'hint.cancel']];
  if (isSheetOpen()) return isSheetTags() ? [['accept', 'hint.select'], ['back', 'hint.back']] : [['accept', $('#fsheet .fs-row.buttons.focus') ? 'hint.select' : 'hint.change'], ['back', 'hint.done']];
  if (isPinOpen()) return pinHints();
  if (isJoinFocused()) return [['accept', 'hint.select'], ['back', 'hint.close']];
  if (isPromptOpen()) return promptHints();
  if (isInHead()) return [['accept', 'hint.select'], ['back', 'hint.back']];
  if (state.overlay === 'wizard') return [['accept', 'hint.select'], ...(state.wizardBack ? [['back', 'hint.back']] : [])];
  if (state.overlay === 'search') {
    // a pad in the field: "yes" brings the keyboard back, also when nothing was found
    const field = state.input === 'pad' && document.activeElement?.matches('#search input');
    return [...(field ? [['accept', 'osk.title']] : $('#search .s-none .empty') ? [] : [['accept', 'hint.open']]), ['back', 'hint.close']];
  }
  if (state.overlay === 'arrange') return $('#arrange.moving') ? [['move', 'set.h.move'], ['accept', 'hint.done']] : [...($('#arrange .st-row.on') ? [['accept', 'hint.select']] : []), ...(movable() ? [['menu', 'set.h.move']] : []), ['back', 'hint.back']];
  if (state.overlay === 'settings' && document.querySelector('#settings .st-row.on .st-more:not([hidden])')) return [['accept', 'hint.select'], ['menu', 'hint.actions'], ['back', 'hint.back']];
  if (state.overlay === 'settings' && document.querySelector('#settings .st-tabs:not([hidden])')) return [['accept', 'hint.select'], ['tabs', 'hint.tabs'], ['system', 'hint.system'], ['back', 'hint.back']];
  if (state.overlay === 'kidgames') return [['accept', $('#kidgames .cbtn.focus, #kidgames .empty-page:not([hidden])') ? 'hint.select' : 'hint.mark'], ['back', 'hint.done']];
  if (state.overlay === 'settings') return [['accept', 'hint.select'], ['back', 'hint.back']];
  if (ROWS.includes(state.overlay)) return [...rowHints(state.overlay), ['back', 'hint.back']];
  if (state.overlay === 'edges') return [['move', 'ed.move'], ['accept', 'hint.done']];
  if (state.overlay === 'padtest') return $('#padtest.none') ? [['back', 'hint.back']] : [...(state.settings.vibration === 'off' ? [] : [['accept', 'ctl.buzzShort']]), ['menu', 'ctl.deadShort'], ['back', 'hint.back']];
  if (state.overlay === 'stats' && document.querySelector('#stats .yr.shown')) return [$('#stats .yr-keep') ? ['accept', 'hint.select'] : ['sides', 'yr.h.page'], ['back', 'hint.back']];
  if (state.overlay === 'stats') return statsHints();
  if (state.overlay === 'whatplay') return whatPlayHints();
  if (state.overlay === 'storage') return [['accept', 'hint.select'], ['back', 'hint.back']];
  if (state.overlay === 'trophies') return [['accept', document.querySelector('#trophies .empty .on') ? 'hint.select' : 'hint.open'], ['back', 'hint.back']];
  if (state.overlay === 'media') return mediaHints();
  if (state.overlay === 'patchnotes') return [['move', 'news.hint'], ...[['.pn-end .cbtn.site', 'news.site'], ['.pn-end .cbtn', 'news.steam'], ['.pn-nav .next', 'news.older'], ['.pn-nav .vbtn', 'news.newer']].filter(([s]) => document.querySelector(s + '.focus')).slice(0, 1).map(([, k]) => ['accept', k]), ['back', 'hint.back']];
  if (state.overlay === 'gametro') return [...(document.querySelector('#gametro .on:not([data-kind=item])') ? [['accept', document.querySelector('#gametro .empty .on') ? 'hint.select' : 'hint.open']] : []), ...(document.querySelector('#gametro .gtro-tools [role=tab]') ? [['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
  if (state.overlay === 'friends' && document.querySelector('#friends .fr-panel:is(.sub, .found)')) return [...(document.querySelector('#friends .on') ? [['accept', 'hint.select']] : []), ...(document.querySelector('#friends .fr-menu:not([hidden])') ? [['menu', 'hint.actions']] : []), ['back', 'hint.back']];
  if (state.overlay === 'friends') return [...(document.querySelector('#friends .on') ? [['accept', document.querySelector('#friends .empty .on') ? 'hint.select' : 'hint.open']] : []), ['menu', 'hint.actions'], ['back', 'hint.close']];
  // the message names a game (the next one after a finished one, or one just installed): for as long as it stands there, that is what the button does
  if (canGoNext()) return [...(state.undo ? [['undo', 'hint.undo']] : []), ...(state.screen === 'home' ? homeYes() : state.screen === 'page' ? pageYes('page') : [['accept', 'hint.select']]), ['filters', state.goNextHint || 'nx.goHint'], ...(state.screen === 'home' ? [['settings', 'hint.menu']] : [['back', 'hint.back']])];
  switch (state.screen) {
    case 'home':
      if (state.homeMove) return [['move', 'set.h.move'], ['accept', 'hint.done']];
      // five at most: the menu holds every other screen, so its button is the one to know
      return [...homeYes(), ...found(), ...(inZone() || $('#home.no-games') ? [] : [['menu', 'hint.actions']]), ...(state.homeRows ? [] : [...(state.games.length ? [['filters', 'wp.title']] : []), ['settings', 'hint.menu']]), ['system', 'hint.system'], ...(state.homeRows ? [['back', 'hint.back']] : [])];
    case 'library': return state.sel ? [['accept', 'hint.mark'], ['menu', 'hint.actions'], ['back', 'hint.cancel']] : [...(state.undo && !found().length ? [['undo', 'hint.undo']] : []), ['accept', inZone() || $('#library .lib-empty:not([hidden])') ? 'hint.select' : 'hint.open'], ...found(), ...(inZone() && !inLibHead() ? [] : [['menu', 'hint.actions']]), ...(state.games.length ? [['filters', 'hint.filters'], ['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
    case 'store': {
      const on = inZone() ? null : $('#store .sbody .focus'), game = !!on && on.matches('.scard[data-key]');
      return [...(state.undo && !found().length ? [['undo', 'hint.undo']] : []), ...(inZone() ? [['accept', 'hint.select'], ...found()] : yes(on, game ? 'hint.open' : 'hint.select')), ...(game ? [['menu', 'hint.actions']] : []), ...(state.storeTab === 'catalog' ? [['filters', 'hint.filters']] : []), ['tabs', 'hint.tabs'], ['back', 'hint.back']];
    }
    case 'page': return [...pageYes('page'), ['menu', 'hint.actions'], ...($('.page:not(.det) .pnl:not([hidden])') ? [['filters', 'my.note']] : []), ['back', 'hint.back']];
    case 'storepage': return [...pageYes('storepage'), ...($('#storepage:not(.det) .spmore:not([hidden])') ? [['menu', 'hint.actions']] : []), ['back', 'hint.back']];
    default: return [];
  }
}

export function mountHints(root) {
  let sig = '';
  const paint = () => {
    const mode = state.input === 'pad' ? 'pad' : 'kbd', kind = state.padKind, swap = state.padSwap;
    const list = currentHints();
    const next = mode + (mode === 'pad' ? ':' + kind + (swap ? '2' : '') : '') + '|' + list.map((x) => x.join(':')).join(',');
    root.hidden = !list.length;
    if (next === sig) return;
    sig = next;
    root.replaceChildren(...hintNodes(list, mode, kind));
  };
  subscribe(paint);
  // Menus, sheets and dialogs live outside the state store: repaint when the DOM changes (once per frame at most). The slow poll is a safety net.
  let queued = 0;
  const later = () => { if (!queued) queued = requestAnimationFrame(() => { queued = 0; paint(); }); };
  new MutationObserver(later).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['hidden', 'class', 'aria-disabled', 'data-overlay', 'data-screen'] });
  document.addEventListener('focusin', later);   // Tab changes nothing in the page
  everySeen(paint, 2000);
  paint();
}
