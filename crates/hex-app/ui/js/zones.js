// The clock of this place over the last years. Days of the play log are cut in the backend; with only today's offset an evening of last
// summer would land on the wrong day wherever clocks change.
const WEEK = 7 * 86400;

/** Every change of the UTC offset: [[unix time, minutes ahead of UTC], ...], the first entry is the start of the range. */
export function zoneSteps(now = Math.floor(Date.now() / 1000), years = 12, offsetAt = (ts) => -new Date(ts * 1000).getTimezoneOffset()) {
  let at = now - years * 366 * 86400, off = offsetAt(at);
  const out = [[at, off]];
  while (at < now) {
    const next = Math.min(at + WEEK, now), o = offsetAt(next);
    if (o !== off) {
      let a = at, b = next;   // a: still the old offset, b: the new one
      while (b - a > 60) { const m = Math.floor((a + b) / 2); if (offsetAt(m) === off) a = m; else b = m; }
      b -= b % 60;   // clocks change on a full minute
      out.push([offsetAt(b) === off ? b + 60 : b, o]);
      off = o;
    }
    at = next;
  }
  return out;
}

let known = null, day = -1;
/** What every command about days gets. Worked out once a day. */
export function zoneArgs() {
  const today = Math.floor(Date.now() / 86400000);
  if (!known || day !== today) { known = zoneSteps(); day = today; }
  return { tzOffsetMin: -new Date().getTimezoneOffset(), zones: known };
}
