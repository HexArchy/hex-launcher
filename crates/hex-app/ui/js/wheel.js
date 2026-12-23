// Turns a stream of wheel events into single steps (one tile, one screen). A mouse wheel gives one event per notch. A Mac
// trackpad gives dozens per swipe and goes on by itself after the fingers left: that tail must not run through the library.
const FIRST = 40;        // px for a step
const NEXT = 130;        // trackpad: px for every further step of the same swipe
const PAUSE = 250;       // ms without events: a new gesture

/** `mac`: the page runs in WKWebView. Returns step(event, now) -> -1 | 0 | 1. */
export function wheelSteps(mac) {
  let acc = 0, at = -1e9, last = 0, peak = 0, tail = false, stepped = false;
  return (e, now) => {
    const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    const fresh = now - at > PAUSE;
    if (fresh || (acc && Math.sign(d) !== Math.sign(acc))) { acc = 0; peak = 0; last = 0; tail = false; stepped = false; }
    // WebKit tells a notched wheel by whole ticks of 120, whatever the acceleration made of the delta
    const ticks = Math.abs(e.wheelDeltaY || e.wheelDeltaX || 0), m = Math.abs(d);
    const notch = !mac || (ticks > 0 && ticks % 120 === 0 && ticks !== Math.round(m * 3));
    if (mac && notch) {
      if (!fresh && now - at < 60) return 0;   // a fast spin sends a burst
      at = now;
      return Math.sign(d);
    }
    at = now;
    if (mac) {
      if (tail && m > last * 1.6 && m > 6) { tail = false; peak = 0; acc = 0; stepped = false; }   // the fingers are back
      peak = Math.max(peak, m);
      last = m;
      if (stepped && m < peak * 0.4) tail = true;
      if (tail) return 0;
    }
    acc += d;
    if (Math.abs(acc) < (mac && stepped ? NEXT : FIRST)) return 0;
    acc = 0; stepped = true;
    return Math.sign(d);
  };
}
