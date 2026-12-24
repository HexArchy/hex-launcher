// The hint bar at the bottom: what the buttons do right now. Glyphs follow the last input device; with the mouse it hides.
import { state, subscribe } from '../state.js';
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
import { hintNodes } from './glyphs.js';
import { cat } from '../catalog.js';
import { mediaHints } from '../media.js';
import { everySeen } from './quiet.js';

function whatPlayHints() {
  const el = document.getElementById('whatplay').classList;
  if (el.contains('moving')) return [['move', 'nx.move'], ['accept', 'hint.done']];
  return [...(state.undo ? [['undo', 'hint.undo']] : []), ['accept', 'hint.select'], ...(document.querySelector(el.contains('next') ? '#whatplay .nx-tile' : '#whatplay .wp-card') ? [['menu', el.contains('next') ? 'nx.move' : 'wp.another']] : []), ...(el.contains('two') ? [['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
}

function statsHints() {
  const has = (s) => document.querySelector('#stats ' + s), day = has('.stt-day.on');
  const month = has('.stt-pick:not(.dim)') ? [['page', 'hint.month']] : [];
  if (day) return [['move', 'stats.h.day'], ...(day.classList.contains('none') ? [] : [['accept', 'hint.open']]), ['tabs', 'hint.tabs'], ...month, ['back', 'hint.back']];
  return [...(state.undo ? [['undo', 'hint.undo']] : []), ['tabs', 'hint.tabs'], ...month, ['accept', 'hint.open'], ...(has('.hist-row.on:not(.out)') ? [['menu', 'hint.actions']] : []), ['back', 'hint.back']];
}

/** Hints for the current context: [[button, label key], ...]. */
export function currentHints() {
  if (isCouchOpen()) return couchHints();
  if (isUpdateOpen()) return updateHints();
  if (isOskOpen()) return [];   // the keyboard has its own line
  if (isAskOpen()) return [['accept', 'hint.select'], ['back', isChoiceOpen() ? 'hint.close' : 'hint.cancel']];
  if (isMenuOpen()) return [['accept', 'hint.select'], ['back', isSubMenu() ? 'hint.back' : 'hint.cancel']];
  if (isSheetOpen()) return isSheetTags() ? [['accept', 'hint.select'], ['back', 'hint.back']] : [['accept', 'hint.change'], ['filters', 'hint.apply'], ['back', 'hint.back']];
  if (isPinOpen()) return pinHints();
  if (isJoinFocused()) return [['accept', 'hint.select'], ['back', 'soc.j.later']];
  if (isPromptOpen()) return promptHints();
  if (state.overlay === 'wizard') return [['accept', 'hint.select'], ...(state.wizardBack ? [['back', 'hint.back']] : [])];
  if (state.overlay === 'search') return [...(document.querySelector('#search .s-none .empty') ? [] : [['accept', 'hint.open']]), ['back', 'hint.close']];
  if (state.overlay === 'copies') return [['accept', 'hint.select'], ['menu', 'hint.actions'], ['back', 'hint.back']];
  if (state.overlay === 'arrange') return [['accept', 'hint.select'], ['menu', 'set.h.move'], ['back', 'hint.back']];
  if (state.overlay === 'settings' && document.querySelector('#settings .st-row.on .st-more:not([hidden])')) return [['accept', 'hint.select'], ['menu', 'hint.actions'], ['back', 'hint.back']];
  if (state.overlay === 'downloads' && document.querySelector('#downloads .st-row.on .st-more:not([hidden])')) return [['accept', 'hint.select'], ['menu', 'hint.actions'], ['back', 'hint.back']];
  if (state.overlay === 'settings' && document.querySelector('#settings .st-tabs:not([hidden])')) return [['accept', 'hint.select'], ['tabs', 'hint.tabs'], ['back', 'hint.back']];
  if (state.overlay === 'downloads' && !document.querySelector('#downloads :is(.st-row.on, .empty-page:not([hidden]) .empty-btn)')) return [['back', 'hint.back']];
  if (state.overlay === 'kidgames') return [['accept', 'hint.mark'], ['back', 'hint.done']];
  if (state.overlay === 'settings' || state.overlay === 'manage' || state.overlay === 'artpick' || state.overlay === 'artedit' || state.overlay === 'saves' || state.overlay === 'mods' || state.overlay === 'gamescreen' || state.overlay === 'gamehelp' || state.overlay === 'downloads') return [['accept', 'hint.select'], ['back', 'hint.back']];
  if (state.overlay === 'folderscan') return [['accept', 'hint.select'], ...(document.querySelector('#folderscan .st-row.on .st-more:not([hidden])') ? [['menu', 'hint.actions']] : []), ['back', 'hint.back']];
  if (state.overlay === 'edges') return [['move', 'ed.move'], ['accept', 'hint.done']];
  if (state.overlay === 'padtest') return [...(state.settings.vibration === 'off' ? [] : [['accept', 'ctl.buzzShort']]), ['menu', 'ctl.deadShort'], ['back', 'hint.back']];
  if (state.overlay === 'stats' && document.querySelector('#stats .yr.shown')) return [...(document.querySelector('#stats .yr-row.on') ? [] : [['move', 'yr.h.page']]), ...(document.querySelector('#stats .yr-keep') ? [['accept', 'hint.select']] : []), ['back', 'hint.back']];
  if (state.overlay === 'stats') return statsHints();
  if (state.overlay === 'whatplay') return whatPlayHints();
  if (state.overlay === 'storage') return [['accept', 'hint.select'], ['back', 'hint.back']];
  if (state.overlay === 'trophies') return [['accept', document.querySelector('#trophies .empty .on') ? 'hint.select' : 'hint.open'], ['back', 'hint.back']];
  if (state.overlay === 'media') return mediaHints();
  if (state.overlay === 'patchnotes') return [['move', 'news.hint'], ...[['.pn-end .cbtn', 'news.steam'], ['.pn-nav .next', 'news.older'], ['.pn-nav .vbtn', 'news.newer']].filter(([s]) => document.querySelector(s + '.focus')).slice(0, 1).map(([, k]) => ['accept', k]), ['back', 'hint.back']];
  if (state.overlay === 'gametro') return [...(document.querySelector('#gametro .on:not([data-kind=item])') ? [['accept', document.querySelector('#gametro .empty .on') ? 'hint.select' : 'hint.open']] : []), ...(document.querySelector('#gametro .gtro-tools [role=tab]') ? [['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
  if (state.overlay === 'friends' && document.querySelector('#friends .fr-panel.sub')) return [...(document.querySelector('#friends .on') ? [['accept', 'hint.select']] : []), ...(document.querySelector('#friends .fr-menu:not([hidden])') ? [['menu', 'hint.actions']] : []), ['back', 'hint.back']];
  if (state.overlay === 'friends') return [...(document.querySelector('#friends .on') ? [['accept', 'hint.open']] : []), ['menu', 'hint.actions'], ['back', 'hint.close']];
  // the message about a finished game names the next one: for as long as it stands there, that is what the button does
  if (canGoNext()) return [...(state.undo ? [['undo', 'hint.undo']] : []), ['accept', 'hint.select'], ['filters', 'nx.goHint'], ...(state.screen === 'home' ? [['settings', 'hint.menu']] : [['back', 'hint.back']])];
  switch (state.screen) {
    case 'home':
      if (state.homeMove) return [['move', 'set.h.move'], ['accept', 'hint.done']];
      // five at most: the menu holds every other screen, so its button is the one to know
      return [['accept', 'hint.select'], ['menu', 'hint.actions'], ...(state.homeRows ? [['filters', 'hint.games']] : [...(state.games.length ? [['filters', 'wp.title']] : []), ['settings', 'hint.menu']]), ['system', 'hint.system'], ...(state.homeRows ? [['back', 'hint.back']] : [])];
    case 'library': return state.sel ? [['accept', 'hint.mark'], ['menu', 'hint.actions'], ['back', 'hint.cancel']] : [...(state.undo ? [['undo', 'hint.undo']] : []), ['accept', document.querySelector('#library .lib-empty:not([hidden])') ? 'hint.select' : 'hint.open'], ['menu', 'hint.actions'], ...(state.games.length ? [['filters', 'hint.filters'], ['tabs', 'hint.tabs']] : []), ['back', 'hint.back']];
    case 'store': return [['accept', 'hint.open'], ['menu', 'hint.actions'], ...(state.storeTab === 'catalog' && cat.mode === 'grid' ? [['filters', 'hint.filters']] : []), ['tabs', 'hint.tabs'], ['back', 'hint.back']];
    case 'page': return [['accept', 'hint.select'], ['menu', 'hint.actions'], ...(document.querySelector('.page:not(.det) .pnl:not([hidden])') ? [['filters', 'my.note']] : []), ['back', 'hint.back']];
    case 'storepage': return [['accept', 'hint.select'], ['back', 'hint.back']];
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
  new MutationObserver(later).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['hidden', 'class', 'data-overlay', 'data-screen'] });
  everySeen(paint, 2000);
  paint();
}
