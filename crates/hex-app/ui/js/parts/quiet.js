// Two switches on <html>, with no timers or frame loop (and `everySeen` for those who need a timer):
//  .quiet  the window is hidden or a game is running: CSS animations and transitions stop, videos pause.
//          The native side does the rest, see crates/hex-app/src/background.rs.
//  .lite   the page keeps missing its frame budget (long tasks): blur, backdrop-filter and filters are switched off.
import { state, subscribe } from '../state.js';
import { isStageShowing } from './stage.js';

const root = document.documentElement;

/** `fn` every `ms` while the window can be seen, and at once when it comes back: a hidden page has no timer that only draws. Returns what ends it. */
export function everySeen(fn, ms) {
  let id = 0;
  const sync = () => { clearInterval(id); id = document.hidden ? 0 : setInterval(fn, ms); };
  const back = () => { sync(); if (!document.hidden) fn(); };
  document.addEventListener('visibilitychange', back);
  sync();
  return () => { clearInterval(id); document.removeEventListener('visibilitychange', back); };
}

export function isQuiet() { return root.classList.contains('quiet'); }

function sync() {
  // a running game counts only while it is in front: not during the launch screen, and not once the user is back in the
  // launcher (the pad must work there at once, even before the game's process has gone)
  const playing = Object.keys(state.running || {}).length > 0 && !isStageShowing() && !document.hasFocus();
  const quiet = document.hidden || playing;
  if (quiet === root.classList.contains('quiet')) return;
  root.classList.toggle('quiet', quiet);
  if (quiet) document.querySelectorAll('video').forEach((v) => { try { v.pause(); } catch (e) { /* gone */ } });
}

export function mountQuiet() {
  document.addEventListener('visibilitychange', sync);
  window.addEventListener('focus', sync);
  window.addEventListener('blur', sync);
  subscribe(sync);
  sync();
  // three long tasks within ten seconds (outside quiet) turn the heavy effects off for the session
  try {
    const hits = [];
    new PerformanceObserver((list) => {
      if (isQuiet() || root.classList.contains('lite')) return;
      const t = performance.now();
      for (const e of list.getEntries()) if (e.duration > 80) hits.push(t);
      while (hits.length && t - hits[0] > 10000) hits.shift();
      if (hits.length >= 3) root.classList.add('lite');
    }).observe({ type: 'longtask', buffered: false });
  } catch (e) { /* no long task entries: nothing to watch */ }
}
