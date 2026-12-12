// Minimal DASH player on Media Source Extensions for Steam trailers (static manifest, isoff-live, SegmentTemplate with a fixed duration,
// separate video and audio sets). Steam no longer serves mp4/webm, only DASH and HLS, and WebView2 cannot play HLS.
// Memory stays small on purpose: one representation, at most LOOKAHEAD seconds buffered ahead, BEHIND seconds kept behind the playhead.
const LOOKAHEAD = 24;
const BEHIND = 8;

const seconds = (s) => {
  const m = /^PT(?:(\d+(?:\.\d+)?)H)?(?:(\d+(?:\.\d+)?)M)?(?:(\d+(?:\.\d+)?)S)?$/.exec(s || '');
  return m ? (+m[1] || 0) * 3600 + (+m[2] || 0) * 60 + (+m[3] || 0) : 0;
};
const fill = (tpl, id, n) => tpl.replace(/\$RepresentationID\$/g, id).replace(/\$Number(?:%0(\d+)d)?\$/g, (_, w) => String(n).padStart(+w || 0, '0'));

/** Reads the manifest into { duration, video, audio } where a track is { mime, init, media(n), segDur, count }. */
export function parseMpd(xml, base, maxHeight) {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  if (doc.querySelector('parsererror')) throw new Error('bad manifest');
  const duration = seconds(doc.documentElement.getAttribute('mediaPresentationDuration'));
  const period = doc.getElementsByTagName('Period')[0];
  if (!period || !duration) throw new Error('empty manifest');
  const track = (rep, set) => {
    const st = rep.getElementsByTagName('SegmentTemplate')[0] || set.getElementsByTagName('SegmentTemplate')[0];
    if (!st) return null;
    const scale = +st.getAttribute('timescale') || 1;
    const segDur = (+st.getAttribute('duration') || 0) / scale;
    if (!segDur) return null;
    const id = rep.getAttribute('id');
    const start = +st.getAttribute('startNumber') || 1;
    return {
      mime: `${rep.getAttribute('mimeType') || set.getAttribute('mimeType')}; codecs="${rep.getAttribute('codecs') || set.getAttribute('codecs')}"`,
      height: +rep.getAttribute('height') || 0,
      bandwidth: +rep.getAttribute('bandwidth') || 0,
      init: new URL(fill(st.getAttribute('initialization'), id, 0), base).href,
      media: (n) => new URL(fill(st.getAttribute('media'), id, start + n), base).href,
      segDur, count: Math.ceil(duration / segDur - 1e-6),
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

/** Starts `url` in `video`. Resolves once the manifest is parsed and feeding has begun; `destroy()` releases everything. Rejects when the webview cannot play it. */
export async function playDash(video, url, { maxHeight = 720 } = {}) {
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
    // release the media source: stop and detach the buffers, then drop the element's source and the object URL (decoder and media cache stay with Chromium)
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
  const mpd = parseMpd(await get(url, 'text'), url, maxHeight);
  for (const t of [mpd.video, mpd.audio].filter(Boolean)) if (!MediaSource.isTypeSupported(t.mime)) throw new Error('codec not supported: ' + t.mime);
  ms = new MediaSource();
  objUrl = URL.createObjectURL(ms);
  video.src = objUrl;
  await new Promise((res, rej) => { ms.addEventListener('sourceopen', res, { once: true }); video.addEventListener('error', () => rej(new Error('media error')), { once: true }); });
  if (dead) return { destroy };
  ms.duration = mpd.duration;
  const lanes = [mpd.video, mpd.audio].filter(Boolean).map((t) => ({ t, sb: ms.addSourceBuffer(t.mime), next: 0, busy: false, inited: false }));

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
        if (!l.inited) { const init = await get(l.t.init, 'buf'); if (dead) return; await run(l.sb, () => l.sb.appendBuffer(init)); l.inited = true; }
        const n = l.next, buf = await get(l.t.media(n), 'buf');
        if (dead || n !== l.next) continue;   // a seek moved the lane meanwhile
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
      l.next = Math.max(0, Math.floor(at / l.t.segDur));
    }
    pump();
  }
  video.addEventListener('timeupdate', pump);
  video.addEventListener('seeking', onSeek);
  pump();
  return { destroy };
}
