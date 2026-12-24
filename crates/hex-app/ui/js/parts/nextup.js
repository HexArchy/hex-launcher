// The pictures of the neighbours: once the focus rests on Home, the backdrop and the logo of the next game in the direction of travel are
// loaded, decoded and measured, then those of the game behind. One at a time from idle time; a held arrow prepares nothing.
// They are held without being in the page, so they cost no layer; background.js takes them over (art.js takeHero).
import { state, subscribe, homeGames, homeRows } from '../state.js';
import { debounce } from '../util.js';
import { onBattery } from '../power.js';
import { isQuiet } from './quiet.js';
import { heroSrc, holdHero, releaseHeroes, logoInfo } from './art.js';

const REST_MS = 250;   // after the backdrop of the focused game itself (background.js, 170 ms)
const idle = () => new Promise((ok) => (window.requestIdleCallback ? window.requestIdleCallback(ok, { timeout: 600 }) : setTimeout(ok, 60)));

const may = () => state.screen === 'home' && !state.overlay && !isQuiet() && !document.hidden && !document.documentElement.classList.contains('lite') && !state.settings.wallpaper;
/** The games beside each other where the focus is. */
const line = () => (state.homeRows ? (homeRows().find((r) => r.id === document.querySelector('.hr-row.cur')?.dataset.id) || {}).games : homeGames()) || [];
const local = (src) => /^https?:\/\/heximg\.localhost|^heximg:/.test(src);

let was = null, dir = 1, turn = 0;
/** Who comes next from `id`, most likely first. */
export function neighbours(list, id) {
  const i = list.findIndex((g) => g.id === id), j = was ? list.findIndex((g) => g.id === was) : -1;
  if (i >= 0 && j >= 0 && i !== j) dir = i > j ? 1 : -1;
  was = id;
  return i < 0 ? [] : [list[i + dir], list[i - dir]].filter(Boolean);
}

export async function prepare() {
  if (!may()) return;
  const my = ++turn, next = neighbours(line(), state.focusId);
  if (onBattery()) next.length = Math.min(1, next.length);
  for (const g of next) {
    await idle();
    if (my !== turn || !may()) return;
    const src = heroSrc(g);
    if (src && (local(src) || (state.settings.downloadArt !== false && !navigator.connection?.saveData))) await holdHero(src);
    if (my !== turn) return;
    if (g.logo) await logoInfo(g.logo);
  }
}

export function startNextup() {
  const rest = debounce(prepare, REST_MS), drop = () => { turn++; releaseHeroes(); };
  document.addEventListener('visibilitychange', () => { if (document.hidden) drop(); else rest(); });
  subscribe((keys) => {
    if (keys.has('screen') && state.screen !== 'home') { drop(); return; }
    if (keys.has('focusId')) turn++;   // what is not begun yet is no longer wanted
    if (['focusId', 'screen', 'overlay', 'libVer', 'homeRows'].some((k) => keys.has(k))) rest();
  });
  rest();
}
