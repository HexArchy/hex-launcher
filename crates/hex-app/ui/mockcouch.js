// Mock of the system menu commands, see crates/hex-app/src/couch.rs. Nothing real is ever changed.
// Design-time: #nosound, #onesound (one output, nothing to switch), #laptop (battery), #lowbattery, #offline, #nopad, #xpad, #padlow (a pad runs empty), #nosleep, #powerfail, #gamerun (a game is running), #timerset (the sleep timer runs), #timernight / #timergame (its last minute / its question over a game after a moment), #offgame (the same question for a shutdown after the downloads), #dlnow (something downloads: sleep can wait for it), #dlnight / #dloff (the countdown to sleep / shut down after a moment).

const flag = (f) => location.hash.includes(f);

export function makeCouchCommands({ emit } = {}) {
  const outs = [{ id: 'tv', name: 'LG TV SSCR2 (NVIDIA High Definition Audio)', current: true, volume: 40 }, { id: 'phones', name: 'Headphones (WH-1000XM5)', current: false, volume: 65 }, { id: 'desk', name: 'Speakers (Realtek(R) Audio)', current: false, volume: 25 }];
  let muted = false;
  const cur = () => outs.find((o) => o.current);
  const audio = () => (flag('nosound') ? null : { volume: cur().volume, muted, outputs: (flag('onesound') ? outs.slice(0, 1) : outs).map(({ id, name, current }) => ({ id, name, current })) });
  let plan = flag('timerset') ? 'sleep' : null, at = plan && Math.round(Date.now() / 1000) + 3600;
  if (emit && flag('timernight')) setTimeout(() => emit('couch-later', { action: 'sleep', left: 60, timer: true }), 1500);
  if (emit && flag('timergame')) setTimeout(() => emit('couch-later', { action: 'sleep', left: 0, ask: true }), 1500);
  if (emit && flag('offgame')) setTimeout(() => emit('couch-later', { action: 'shutdown', left: 0, ask: true }), 1500);
  if (emit && (flag('dlnight') || flag('dloff'))) setTimeout(() => emit('couch-later', { action: flag('dloff') ? 'shutdown' : 'sleep', left: 60 }), 1500);
  const log = (...a) => { (window.__couch = window.__couch || []).push(a); };
  return {
    // &offline: no network (with &nonet the store has saved data); &netback=<ms>: it comes back by itself
    network_gone: async () => {
      const m = /&netback=(\d+)/.exec(location.hash);
      if (m) setTimeout(() => { history.replaceState(null, '', location.hash.replace(/&(offline|nonet|catoffline|netback=\d+|fail=[\w.]+)(?=&|$)/g, '')); emit('network-gone', false); }, +m[1]);
      return /[#&]offline(?=&|$)/.test(location.hash);
    },
    couch_status: async () => ({
      audio: audio(),
      battery: flag('laptop') ? { percent: 62, charging: true } : flag('lowbattery') ? { percent: 22, charging: false } : null,
      network: flag('offline') ? { kind: 'offline', internet: false } : { kind: 'wifi', internet: true },
      pads: flag('nopad') ? [] : flag('padlow') ? [{ name: 'DualSense', percent: 9, level: null, charging: false }] : flag('xpad') ? [{ name: 'Xbox', percent: null, level: 'low', charging: false }] : [{ name: 'DualSense', percent: 45, level: null, charging: false }],
      power: { sleep: !flag('nosleep'), restart: true, shutdown: true },
      later: { available: flag('dlnow') || (flag('#downloads') && !flag('dlnone') && !flag('dlquiet')), action: plan, at },
    }),
    couch_later: async ({ action }) => { plan = action; at = null; log('later', action); },
    couch_timer: async ({ minutes }) => { plan = 'sleep'; at = Math.round(Date.now() / 1000 + minutes * 60); log('timer', minutes); },
    couch_volume: async ({ volume, muted: m }) => { if (volume != null) cur().volume = volume; if (m != null) muted = m; log('volume', volume, m); },
    couch_output: async ({ id }) => { if (flag('nosound') || !outs.some((o) => o.id === id)) throw 'not found: sound output'; outs.forEach((o) => { o.current = o.id === id; }); log('output', id); return audio(); },
    couch_power: async ({ action, withGame }) => { log('power', action, withGame); if (flag('powerfail')) throw 'access denied'; },
  };
}
