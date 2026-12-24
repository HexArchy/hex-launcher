// Inline SVG glyphs. White only, currentColor. No emoji.
const gear = (() => {
  const n = 8, cx = 12, cy = 12, ro = 10.4, ri = 8, p = [];
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    const w = Math.PI / n;
    for (const [r, da] of [[ri, -w * 0.95], [ro, -w * 0.5], [ro, w * 0.5], [ri, w * 0.95]]) {
      p.push([cx + r * Math.cos(a + da), cy + r * Math.sin(a + da)]);
    }
  }
  const d = 'M' + p.map(([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`).join('L') + 'Z';
  return `<path fill="currentColor" fill-rule="evenodd" d="${d}M12 8.4a3.6 3.6 0 1 0 0 7.2 3.6 3.6 0 0 0 0-7.2Z"/>`;
})();

const ICONS = {
  search: '<circle cx="10.5" cy="10.5" r="6.6" fill="none" stroke="currentColor" stroke-width="2.6"/><path d="M15.6 15.6 21 21" stroke="currentColor" stroke-width="2.8" stroke-linecap="round"/>',
  settings: gear,
  friends: '<circle cx="9" cy="8" r="3.6" fill="currentColor"/><path d="M2.6 19.4c0-3.7 2.8-6 6.4-6s6.4 2.3 6.4 6z" fill="currentColor"/><circle cx="16.6" cy="9" r="2.7" fill="currentColor" opacity=".7"/><path d="M17.2 13.6c2.7.2 4.2 2.1 4.2 4.6h-4.1c0-1.8-.5-3.3-1.5-4.3.4-.2.9-.3 1.4-.3z" fill="currentColor" opacity=".7"/>',
  bell: '<path d="M6 17.2V11a6 6 0 0 1 12 0v6.2l1.6 1.6H4.4L6 17.2Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/><path d="M10 21a2.2 2.2 0 0 0 4 0" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>',
  plus: '<path d="M12 4.5v15M4.5 12h15" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  phone: '<rect x="6.4" y="2.8" width="11.2" height="18.4" rx="2.6" fill="none" stroke="currentColor" stroke-width="2"/><path d="M10.6 18h2.8" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  puzzle: '<rect x="3.4" y="3.4" width="7" height="7" rx="1.8" fill="none" stroke="currentColor" stroke-width="2"/><rect x="3.4" y="13.6" width="7" height="7" rx="1.8" fill="none" stroke="currentColor" stroke-width="2"/><rect x="13.6" y="13.6" width="7" height="7" rx="1.8" fill="none" stroke="currentColor" stroke-width="2"/><path d="M17.1 3.2v7.6M13.3 7h7.6" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  bag: '<rect x="3.2" y="4.6" width="17.6" height="14.8" rx="3.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M3.4 9.4h17.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M10 13.2l4 2.4-4 2.4Z" fill="currentColor"/>',
  grid: '<g fill="currentColor"><rect x="3" y="3" width="7.2" height="7.2" rx="1.8"/><rect x="13.8" y="3" width="7.2" height="7.2" rx="1.8"/><rect x="3" y="13.8" width="7.2" height="7.2" rx="1.8"/><rect x="13.8" y="13.8" width="7.2" height="7.2" rx="1.8"/></g>',
  pin: '<path d="M8 3.5h8l-1.2 6.3 3.4 3.7v1.7H5.8v-1.7l3.4-3.7L8 3.5Z" fill="currentColor"/><path d="M12 15v6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>',
  dots: '<g fill="currentColor"><circle cx="4.5" cy="12" r="2.3"/><circle cx="12" cy="12" r="2.3"/><circle cx="19.5" cy="12" r="2.3"/></g>',
  download: '<path d="M12 4v10m0 0-4-4m4 4 4-4M5 19h14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  chevron: '<path d="m6 9 6 6 6-6" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  min: '<path d="M5 12h14" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  max: '<rect x="6" y="6" width="12" height="12" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.8"/>',
  restore: '<path d="M9 7h8v8M15 17H7V9h8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>',
  pause: '<path d="M7 5h3.6v14H7zM13.4 5H17v14h-3.6z" fill="currentColor"/>',
  play: '<path d="M8 5.2v13.6a.6.6 0 0 0 .92.5l10.6-6.8a.6.6 0 0 0 0-1L8.92 4.7A.6.6 0 0 0 8 5.2Z" fill="currentColor"/>',
  volume: '<path d="M4 9.5v5h3.6L12 18.4V5.6L7.6 9.5H4Z" fill="currentColor"/><path d="M15.4 9a4.2 4.2 0 0 1 0 6M17.8 6.6a7.6 7.6 0 0 1 0 10.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  mute: '<path d="M4 9.5v5h3.6L12 18.4V5.6L7.6 9.5H4Z" fill="currentColor"/><path d="m15.5 9.5 5 5m0-5-5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  thumb: '<path d="M2.5 10h3.8v11H2.5zM8.2 21h8.9c.8 0 1.5-.5 1.8-1.2l2.4-6.2c.8-2.1-.7-4.4-3-4.4h-4.6l.7-3.7c.1-.6-.1-1.3-.5-1.7L12.8 2 8.2 8.4V21Z" fill="currentColor"/>',
  close: '<path d="m6 6 12 12M18 6 6 18" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  fullscreen: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  windowed: '<path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  pen: '<path d="M4.2 19.8l1-4.4L16.1 4.5a1.7 1.7 0 0 1 2.4 0l1 1a1.7 1.7 0 0 1 0 2.4L8.6 18.8z M14.3 6.3l3.4 3.4" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/>',
  bin: '<path d="M4.6 7h14.8M9.4 6.8V4.4h5.2v2.4M6.6 7.2l.8 12.4h9.2l.8-12.4" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.4" fill="currentColor"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  back: '<path d="m15 5-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>',
  shiftkey: '<path d="M12 4.5 4.5 12h4v6.5h7V12h4L12 4.5Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>',
  backspace: '<path d="M9 6h10.5a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H9L3.5 12 9 6Zm3.5 3.5 5 5m0-5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  viewkey: '<rect x="4" y="7" width="11" height="11" rx="2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M9 7V5.5A1.5 1.5 0 0 1 10.5 4H18.5A1.5 1.5 0 0 1 20 5.5v8a1.5 1.5 0 0 1-1.5 1.5H15" fill="none" stroke="currentColor" stroke-width="2"/>',
  startkey: '<path d="M5 7h14M5 12h14M5 17h14" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  dpad: '<path d="M9.5 3h5v6.5H21v5h-6.5V21h-5v-6.5H3v-5h6.5V3Z" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>',
  power: '<path d="M12 3v8.5" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/><path d="M7 6.2a8 8 0 1 0 10 0" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  moon: '<path d="M20 14.2A8.4 8.4 0 0 1 9.8 4a8.4 8.4 0 1 0 10.2 10.2Z" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linejoin="round"/>',
  restart: '<path d="M19.4 12a7.4 7.4 0 1 1-2.3-5.4L19.6 9" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/><path d="M19.8 4v5.2h-5.2" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/>',
  exit: '<path d="M13.5 4H6.2A1.7 1.7 0 0 0 4.5 5.7v12.6A1.7 1.7 0 0 0 6.2 20h7.3M10 12h10m0 0-3.6-3.6M20 12l-3.6 3.6" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"/>',
  speaker: '<rect x="6" y="3" width="12" height="18" rx="2.6" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="14.5" r="3" fill="none" stroke="currentColor" stroke-width="2.2"/><circle cx="12" cy="7.4" r="1.3" fill="currentColor"/>',
  wifi: '<path d="M3.5 9.8a12.5 12.5 0 0 1 17 0M6.8 13.4a7.8 7.8 0 0 1 10.4 0" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><circle cx="12" cy="17.6" r="1.9" fill="currentColor"/>',
  netoff: '<path d="M3.5 9.8a12.5 12.5 0 0 1 17 0M6.8 13.4a7.8 7.8 0 0 1 10.4 0" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" opacity=".45"/><path d="m5 4 14 16" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>',
  wired: '<rect x="8.5" y="3.5" width="7" height="5.5" rx="1.4" fill="none" stroke="currentColor" stroke-width="2.1"/><rect x="3" y="15" width="7" height="5.5" rx="1.4" fill="none" stroke="currentColor" stroke-width="2.1"/><rect x="14" y="15" width="7" height="5.5" rx="1.4" fill="none" stroke="currentColor" stroke-width="2.1"/><path d="M12 9v3M6.5 15v-3h11v3" fill="none" stroke="currentColor" stroke-width="2.1"/>',
  battery: '<rect x="2.5" y="7" width="16.5" height="10" rx="2.6" fill="none" stroke="currentColor" stroke-width="2.1"/><path d="M21.5 10.5v3" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><rect x="5.3" y="9.8" width="7.5" height="4.4" rx="1" fill="currentColor"/>',
  pad: '<path d="M7.5 6.5h9c2.3 0 3.5 1.6 4 4.2l.9 4.5c.5 2.6-2.2 3.8-3.8 1.9l-1.8-2.1H8.2l-1.8 2.1c-1.6 1.9-4.3.7-3.8-1.9l.9-4.5c.5-2.6 1.7-4.2 4-4.2Z" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/><path d="M8.8 9v3.2M7.2 10.6h3.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/><circle cx="15.6" cy="10.6" r="1.3" fill="currentColor"/>',
  clock: '<circle cx="12" cy="12" r="8.6" fill="none" stroke="currentColor" stroke-width="2.2"/><path d="M12 7.4V12l3.2 2.2" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
  bars: '<path d="M5.5 20v-6.5M12 20V4.5M18.5 20V10" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>',
  heart: '<path d="M12 20S3.6 15 3.6 8.9A4.5 4.5 0 0 1 12 6.6a4.5 4.5 0 0 1 8.4 2.3C20.4 15 12 20 12 20Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>',
  hearton: '<path d="M12 20S3.6 15 3.6 8.9A4.5 4.5 0 0 1 12 6.6a4.5 4.5 0 0 1 8.4 2.3C20.4 15 12 20 12 20Z" fill="currentColor" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/>',
  picture: '<rect x="3" y="4.6" width="18" height="14.8" rx="3" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="8.4" cy="9.8" r="1.7" fill="currentColor"/><path d="m4 17.6 5-4.4 3.2 2.6 4-4.2 4.6 4.6" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>',
  disk: '<rect x="3" y="12.4" width="18" height="7.2" rx="2.4" fill="none" stroke="currentColor" stroke-width="2"/><path d="m3.6 13.4 2.6-7.2a2 2 0 0 1 1.9-1.4h7.8a2 2 0 0 1 1.9 1.4l2.6 7.2" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="17" cy="16" r="1.3" fill="currentColor"/>',
  trophy: '<path d="M7 3.5h10V9a5 5 0 0 1-10 0V3.5Z" fill="currentColor"/><path d="M7 5.6H4v1.6a3.8 3.8 0 0 0 3.4 3.8M17 5.6h3v1.6a3.8 3.8 0 0 1-3.4 3.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><rect x="10.9" y="13.6" width="2.2" height="3.6" fill="currentColor"/><rect x="7.8" y="17" width="8.4" height="3.4" rx="1.2" fill="currentColor"/>',
};

export function iconHTML(name) {
  return `<svg viewBox="0 0 24 24" width="100%" height="100%" focusable="false">${ICONS[name] || ''}</svg>`;
}
