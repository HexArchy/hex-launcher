// Minimal DASH player on Media Source Extensions for Steam trailers and Steam's own recordings (static manifest, SegmentTemplate with a
// fixed duration or a timeline, separate video and audio sets). Steam serves only DASH and HLS now, and WebView2 cannot play HLS.
// Memory stays small: one representation, at most LOOKAHEAD seconds buffered ahead and BEHIND seconds behind the playhead.
const LOOKAHEAD = 24;
const BEHIND = 8;

const seconds = (s) => {
  const m = /^PT(?:(\d+(?:\.\d+)?)H)?(?:(\d+(?:\.\d+)?)M)?(?:(\d+(?:\.\d+)?)S)?$/.exec(s || '');
  return m ? (+m[1] || 0) * 3600 + (+m[2] || 0) * 60 + (+m[3] || 0) : 0;
};
const fill = (tpl, id, n, at = 0) => tpl.replace(/\$RepresentationID\$/g, id).replace(/\$Time\$/g, String(at)).replace(/\$Number(?:%0(\d+)d)?\$/g, (_, w) => String(n).padStart(+w || 0, '0'));

/** The pieces of a `SegmentTimeline`: `[{ t, at }]`, the time as written and in seconds from the start. */
function timeline(st, scale, offset, duration) {
  const list = [];
  let t = 0;
  for (const s of st.getElementsByTagName('S')) {
    const d = +s.getAttribute('d') || 0;
    if (!d) return null;
    if (s.hasAttribute('t')) t = +s.getAttribute('t');
    let more = +s.getAttribute('r') || 0;
    if (more < 0) more = Math.ceil((duration + offset - t / scale) * scale / d) - 1;   // "until the end"
    for (; more >= 0 && list.length < 50000; more--, t += d) list.push({ t, at: t / scale - offset });
  }
  return list.length ? list : null;
}

/** Reads the manifest into `{ duration, video, audio }`; a track is `{ mime, init, media(n), index(seconds), segDur, count, offset }`.
 *  `resolve(name)`: the address of a file named in it, for a recording on this PC; else names are relative to `base`. */
export function parseMpd(xml, base, maxHeight, resolve = (name) => new URL(name, base).href) {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  if (doc.querySelector('parsererror')) throw new Error('bad manifest');
  const duration = seconds(doc.documentElement.getAttribute('mediaPresentationDuration'));
  const period = doc.getElementsByTagName('Period')[0];
  if (!period || !duration) throw new Error('empty manifest');
  const track = (rep, set) => {
    const st = rep.getElementsByTagName('SegmentTemplate')[0] || set.getElementsByTagName('SegmentTemplate')[0];
    if (!st) return null;
    const scale = +st.getAttribute('timescale') || 1;
    const offset = (+st.getAttribute('presentationTimeOffset') || 0) / scale;
    const parts = timeline(st, scale, offset, duration);
    const segDur = parts ? duration / parts.length : (+st.getAttribute('duration') || 0) / scale;
    if (!segDur) return null;
    const id = rep.getAttribute('id');
    const first = st.getAttribute('startNumber'), start = first == null ? 1 : +first || 0;
    return {
      mime: `${rep.getAttribute('mimeType') || set.getAttribute('mimeType')}; codecs="${rep.getAttribute('codecs') || set.getAttribute('codecs')}"`,
      height: +rep.getAttribute('height') || 0,
      bandwidth: +rep.getAttribute('bandwidth') || 0,
      init: resolve(fill(st.getAttribute('initialization'), id, 0)),
      media: (n) => resolve(fill(st.getAttribute('media'), id, start + n, parts ? parts[n].t : 0)),
      index: (at) => { if (!parts) return Math.max(0, Math.floor(at / segDur)); let n = parts.length - 1; while (n > 0 && parts[n].at > at) n--; return n; },
      segDur, offset, count: parts ? parts.length : Math.ceil(duration / segDur - 1e-6),
    };
  };
  const pick = (kind) => {
    const set = [...period.getElementsByTagName('AdaptationSet')].find((s) => (s.getAttribute('contentType') || s.getAttribute('mimeType') || '').startsWith(kind));
    if (!set) return [];
    return [...set.getElementsByTagName('Representation')].map((r) => track(r, set)).filter(Boolean).sort((a, b) => a.height - b.height || a.bandwidth - b.bandwidth);
  };
  const vs = pick('video');
  const video = vs.find((v) => v.height >= maxHeight * 0.8) || vs[vs.length - 1];
  const audio = pick('audio')[0] || null;
  if (!video) throw new Error('no video track');
  return { duration, video, audio };
}

const whenIdle = (sb) => (sb.updating ? new Promise((r) => sb.addEventListener('updateend', r, { once: true })) : Promise.resolve());
async function run(sb, fn) { await whenIdle(sb); fn(); await whenIdle(sb); }

/** Starts `url` in `video` and resolves once feeding has begun; `destroy()` releases everything. Rejects when the webview cannot play it.
 *  `after`: the decoder waits for this promise, the first pieces are fetched meanwhile. `signal`: gives it all up, at any moment.
 *  `resolve`: see parseMpd; such a recording may start late in its own clock and end one piece early. */
export async function playDash(video, url, { maxHeight = 720, resolve, after = null, signal = null } = {}) {
  if (!window.MediaSource) throw new Error('no MSE');
  const ac = new AbortController();
  let dead = false, objUrl = null, ms = null;
  const get = async (u, kind) => {
    const r = await fetch(u, { signal: ac.signal, credentials: 'omit', referrerPolicy: 'no-referrer' });
    if (!r.ok) throw new Error(`${r.status} ${u}`);
    return kind === 'text' ? r.text() : r.arrayBuffer();
  };
  const destroy = () => {
    if (dead) return;
    dead = true;
    ac.abort();
    video.removeEventListener('timeupdate', pump);
    video.removeEventListener('seeking', onSeek);
    try { video.pause(); } catch (_) { /* gone already */ }
    // release the media source, the element's source and the object URL
    try {
      if (ms) {
        for (const sb of [...ms.sourceBuffers]) { try { sb.abort(); } catch (_) { /* not open */ } try { ms.removeSourceBuffer(sb); } catch (_) { /* gone */ } }
        if (ms.readyState === 'open') ms.endOfStream();
      }
    } catch (_) { /* closed already */ }
    try { video.removeAttribute('src'); video.load(); } catch (_) { /* gone already */ }
    if (objUrl) URL.revokeObjectURL(objUrl);
    objUrl = null; ms = null;
  };
  if (signal) { if (signal.aborted) throw new DOMException('given up', 'AbortError'); signal.addEventListener('abort', destroy, { once: true }); }
  const mpd = parseMpd(await get(url, 'text'), url, maxHeight, resolve);
  for (const t of [mpd.video, mpd.audio].filter(Boolean)) if (!MediaSource.isTypeSupported(t.mime)) throw new Error('codec not supported: ' + t.mime);
  // the first pieces of each track, on their way while the decoder still waits
  const ahead = new Map();
  if (after) {
    for (const t of [mpd.video, mpd.audio].filter(Boolean)) for (const u of [t.init, t.media(0)]) { const p = get(u, 'buf'); p.catch(() => {}); ahead.set(u, p); }
    await after;
    if (dead) return { destroy };
  }
  const piece = (u) => { const p = ahead.get(u); ahead.delete(u); return p ? p.catch((e) => { if (dead) throw e; return get(u, 'buf'); }) : get(u, 'buf'); };
  ms = new MediaSource();
  objUrl = URL.createObjectURL(ms);
  video.src = objUrl;
  await new Promise((res, rej) => { ms.addEventListener('sourceopen', res, { once: true }); video.addEventListener('error', () => rej(new Error('media error')), { once: true }); });
  if (dead) return { destroy };
  ms.duration = mpd.duration;
  const lanes = [mpd.video, mpd.audio].filter(Boolean).map((t) => ({ t, sb: ms.addSourceBuffer(t.mime), next: 0, busy: false, inited: false }));

  for (const l of lanes) if (l.t.offset) l.sb.timestampOffset = -l.t.offset;
  if (resolve) {
    // a clip cut out of a longer recording can keep the times of the whole: its first piece says where it begins
    const l = lanes[0];
    const init = await get(l.t.init, 'buf'), one = await get(l.t.media(0), 'buf');
    if (dead) return { destroy };
    await run(l.sb, () => l.sb.appendBuffer(init));
    await run(l.sb, () => l.sb.appendBuffer(one));
    l.inited = true;
    const late = l.sb.buffered.length ? l.sb.buffered.start(0) : 0;
    if (late > 0.5) {
      await run(l.sb, () => l.sb.remove(0, Infinity));
      for (const x of lanes) x.sb.timestampOffset -= late;
    } else l.next = 1;
  }

  const bufferedEnd = (sb) => {
    const b = sb.buffered, now = video.currentTime;
    for (let i = 0; i < b.length; i++) if (b.start(i) <= now + 0.3 && b.end(i) >= now) return b.end(i);
    return now;
  };
  async function feed(l) {
    if (l.busy || dead) return;
    l.busy = true;
    try {
      while (!dead && l.next < l.t.count && bufferedEnd(l.sb) - video.currentTime < LOOKAHEAD) {
        if (!l.inited) { const init = await piece(l.t.init); if (dead) return; await run(l.sb, () => l.sb.appendBuffer(init)); l.inited = true; }
        const n = l.next;
        let buf = null;
        try { buf = await piece(l.t.media(n)); } catch (e) { if (!resolve || dead || n < l.t.count - 2) throw e; l.next = l.t.count; break; }
        if (dead || n !== l.next) continue;   // a seek moved the lane
        await run(l.sb, () => l.sb.appendBuffer(buf));
        l.next = n + 1;
        if (video.currentTime > BEHIND + 4 && l.sb.buffered.length && l.sb.buffered.start(0) < video.currentTime - BEHIND) await run(l.sb, () => l.sb.remove(0, video.currentTime - BEHIND));
      }
      if (!dead && lanes.every((x) => x.next >= x.t.count && !x.sb.updating) && ms.readyState === 'open') ms.endOfStream();
    } catch (e) { if (!dead && e.name !== 'AbortError') video.dispatchEvent(new Event('error')); } finally { l.busy = false; }
  }
  function pump() { lanes.forEach(feed); }
  function onSeek() {
    const at = video.currentTime;
    for (const l of lanes) {
      const b = l.sb.buffered;
      let inside = false;
      for (let i = 0; i < b.length; i++) if (b.start(i) <= at && b.end(i) > at + 0.5) inside = true;
      if (inside) continue;
      l.next = l.t.index(at);
    }
    pump();
  }
  video.addEventListener('timeupdate', pump);
  video.addEventListener('seeking', onSeek);
  pump();
  return { destroy };
}
