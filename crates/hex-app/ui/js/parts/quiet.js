// Two switches on <html>, both free while nothing happens (no timers, no frame loop):
//  .quiet  the window is hidden or a game is running: every CSS animation / transition stops, videos pause. Native side does the rest
//          (background priority, EcoQoS, memory trim), see crates/hex-app/src/background.rs.
//  .lite   the page keeps missing its frame budget (long tasks): blur / backdrop-filter / filters are switched off, heavy effects
//          are the first thing a weak PC can do without.
import { state, subscribe } from '../state.js';

const root = document.documentElement;

export function isQuiet() { return root.classList.contains('quiet'); }

function sync() {
  const playing = Object.keys(state.running || {}).length > 0;
  const quiet = document.hidden || playing;
  if (quiet === root.classList.contains('quiet')) return;
  root.classList.toggle('quiet', quiet);
  if (quiet) document.querySelectorAll('video').forEach((v) => { try { v.pause(); } catch (e) { /* gone */ } });
}

export function mountQuiet() {
  document.addEventListener('visibilitychange', sync);
  subscribe(sync);
  sync();
  // weak PC: three long tasks within ten seconds (outside of quiet) turn the heavy effects off for the rest of the session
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
