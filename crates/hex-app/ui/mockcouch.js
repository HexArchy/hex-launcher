// Mock of the system menu commands, see crates/hex-app/src/couch.rs. Nothing real is ever changed.
// Design-time: #nosound, #onesound (one output, nothing to switch), #laptop (battery), #lowbattery, #offline, #nopad, #xpad, #nosleep, #powerfail, #gamerun (a game is running).

const flag = (f) => location.hash.includes(f);

export function makeCouchCommands() {
  const outs = [{ id: 'tv', name: 'LG TV SSCR2 (NVIDIA High Definition Audio)', current: true, volume: 40 }, { id: 'phones', name: 'Headphones (WH-1000XM5)', current: false, volume: 65 }, { id: 'desk', name: 'Speakers (Realtek(R) Audio)', current: false, volume: 25 }];
  let muted = false;
  const cur = () => outs.find((o) => o.current);
  const audio = () => (flag('nosound') ? null : { volume: cur().volume, muted, outputs: (flag('onesound') ? outs.slice(0, 1) : outs).map(({ id, name, current }) => ({ id, name, current })) });
  const log = (...a) => { (window.__couch = window.__couch || []).push(a); };
  return {
    couch_status: async () => ({
      audio: audio(),
      battery: flag('laptop') ? { percent: 62, charging: true } : flag('lowbattery') ? { percent: 22, charging: false } : null,
      network: flag('offline') ? { kind: 'offline', internet: false } : { kind: 'wifi', internet: true },
      pads: flag('nopad') ? [] : flag('xpad') ? [{ name: 'Xbox', percent: null, level: 'low', charging: false }] : [{ name: 'DualSense', percent: 45, level: null, charging: false }],
      power: { sleep: !flag('nosleep'), restart: true, shutdown: true },
    }),
    couch_volume: async ({ volume, muted: m }) => { if (volume != null) cur().volume = volume; if (m != null) muted = m; log('volume', volume, m); },
    couch_output: async ({ id }) => { outs.forEach((o) => { o.current = o.id === id; }); log('output', id); return audio(); },
    couch_power: async ({ action, withGame }) => { log('power', action, withGame); if (flag('powerfail')) throw 'access denied'; },
  };
}
