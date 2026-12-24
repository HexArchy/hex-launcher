// "Your year in games" of the demo: counted from the demo's own play log, with the kinds of pages crates/hex-store/src/wrapup.rs tells. Unlike the
// launcher's mock it makes nothing up, so its numbers agree with the statistics next to it.
const pad2 = (n) => String(n).padStart(2, '0');
const ymd = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
const HOUR = 3600, DAY = 86400, LONG = 60;   // days without a game before coming back to it is worth a page
/** A day of play begins at five in the morning. */
const dayOf = (ts) => ymd(new Date((ts - 5 * HOUR) * 1000));

export function makeYear({ log, find }) {
  function review(period) {
    const month = period.length > 4, now = new Date(), all = log().filter((r) => find(r.id)).sort((a, b) => a.start - b.start);
    // a year is told from December on, a month when it is over
    if (month ? period >= ymd(now).slice(0, 7) : +period > now.getFullYear() || (+period === now.getFullYear() && now.getMonth() < 11)) return null;
    const rows = all.filter((r) => dayOf(r.start).startsWith(period));
    const sum = (list) => list.reduce((a, r) => a + r.secs, 0), group = (list, key) => { const m = new Map(); for (const r of list) { const k = key(r); if (!m.has(k)) m.set(k, []); m.get(k).push(r); } return [...m]; };
    const longest = (list) => list.map(([k, x]) => ({ k, rows: x, secs: sum(x) })).sort((a, b) => b.secs - a.secs);
    const by = longest(group(rows, (r) => r.id)), days = longest(group(rows, (r) => dayOf(r.start))), secs = sum(rows);
    if (secs < (month ? 3 : 5) * HOUR || days.length < (month ? 3 : 5)) return null;
    const used = new Set();
    const page = (kind, id, x = {}) => { used.add(id); return { kind, id, title: find(id).title, secs: 0, date: '', count: 0, late: false, ...x }; };
    /** The best game for a page that only needs a picture: one that has not been seen yet. */
    const fresh = () => (by.find((g) => !used.has(g.k)) || by[0]).k;
    const first = by[0], pages = [page('top', first.k, { secs: first.secs, count: new Set(first.rows.map((r) => dayOf(r.start))).size })];
    if (!month) { const m = longest(group(rows, (r) => dayOf(r.start).slice(0, 7)))[0], g = longest(group(m.rows, (r) => r.id)); pages.push(page('month', (g.find((x) => !used.has(x.k)) || g[0]).k, { title: find(g[0].k).title, secs: m.secs, date: m.k })); }
    const e = days[0], eg = longest(group(e.rows, (r) => r.id))[0];
    pages.push(page('evening', eg.k, { secs: e.secs, date: e.k, late: e.rows.every((r) => new Date(r.start * 1000).getHours() >= 17) }));
    const began = all.length ? all[0].start : 0;
    if (!month) {
      const firsts = by.map((g) => ({ ...g, at: all.find((r) => r.id === g.k).start })).filter((g) => !used.has(g.k));
      const find1 = firsts.filter((g) => dayOf(g.at).startsWith(period) && g.at > began + 60 * DAY).sort((a, b) => b.secs - a.secs)[0];
      if (find1) pages.push(page('find', find1.k, { secs: find1.secs, date: dayOf(find1.at) }));
      const gaps = [];
      for (const g of by) { const mine = all.filter((r) => r.id === g.k); for (let i = 1; i < mine.length; i++) { const gap = mine[i].start - mine[i - 1].start - mine[i - 1].secs; if (gap > LONG * DAY && dayOf(mine[i].start).startsWith(period)) gaps.push({ id: g.k, gap, at: mine[i].start, secs: sum(mine.slice(i)) }); } }
      const b = gaps.filter((x) => !used.has(x.id)).sort((x, y) => y.gap - x.gap)[0];
      if (b) pages.push(page('back', b.id, { secs: b.secs, date: dayOf(b.at), count: Math.floor(b.gap / DAY) }));
      const done = by.filter((g) => find(g.k).status === 'done' && dayOf(find(g.k).lastPlayed).startsWith(period)), d = done.find((g) => !used.has(g.k)) || done[0];
      if (d) pages.push(page('finished', d.k, { secs: find(d.k).playtimeSecs, date: dayOf(find(d.k).lastPlayed), count: done.length - 1 }));
    }
    pages.push(page('games', fresh(), { title: first && find(first.k).title, count: by.length }));
    pages.unshift(page('hours', fresh(), { title: '', secs, count: days.length }));
    return { period, since: dayOf(began), soFar: false, secs, games: by.length, activeDays: days.length, before: null, top: by.slice(0, 5).map((g) => ({ id: g.k, title: find(g.k).title, secs: g.secs })), pages };
  }
  const blobOf = async (png) => (await fetch('data:image/png;base64,' + png)).blob();
  return {
    /** What the statistics page asks: which years can be told, and the month it shows. */
    told: (month) => ({ years: [...new Set(log().map((r) => +dayOf(r.start).slice(0, 4)))].sort().reverse().filter((y) => review(String(y))), monthTold: !!review(month) }),
    commands: {
      year_review: async ({ period }) => review(period),
      year_trophies: async () => null,   // the demo has no trophies
      year_picture_can_copy: async () => !!(navigator.clipboard && navigator.clipboard.write && window.ClipboardItem),
      year_picture_copy: async ({ png }) => { await navigator.clipboard.write([new ClipboardItem({ 'image/png': await blobOf(png) })]); },
      /** The one thing of the demo that can be kept: an ordinary download of the browser. */
      year_picture_save: async ({ period, png }) => {
        const a = document.createElement('a'), url = URL.createObjectURL(await blobOf(png));
        a.href = url; a.download = `Hex ${period}.png`;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 10000);
        return a.download;
      },
      year_picture_show: async () => {},
    },
  };
}
