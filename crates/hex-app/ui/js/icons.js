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
  bag: '<rect x="3.2" y="4.6" width="17.6" height="14.8" rx="3.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M3.4 9.4h17.2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M10 13.2l4 2.4-4 2.4Z" fill="currentColor"/>',
  grid: '<g fill="currentColor"><rect x="3" y="3" width="7.2" height="7.2" rx="1.8"/><rect x="13.8" y="3" width="7.2" height="7.2" rx="1.8"/><rect x="3" y="13.8" width="7.2" height="7.2" rx="1.8"/><rect x="13.8" y="13.8" width="7.2" height="7.2" rx="1.8"/></g>',
  dots: '<g fill="currentColor"><circle cx="4.5" cy="12" r="2.3"/><circle cx="12" cy="12" r="2.3"/><circle cx="19.5" cy="12" r="2.3"/></g>',
  download: '<path d="M12 4v10m0 0-4-4m4 4 4-4M5 19h14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  chevron: '<path d="m6 9 6 6 6-6" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  min: '<path d="M5 12h14" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  max: '<rect x="6" y="6" width="12" height="12" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.8"/>',
  restore: '<path d="M9 7h8v8M15 17H7V9h8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>',
  close: '<path d="m6 6 12 12M18 6 6 18" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  fullscreen: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  windowed: '<path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.4" fill="currentColor"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  back: '<path d="m15 5-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>',
};

export function iconHTML(name) {
  return `<svg viewBox="0 0 24 24" width="100%" height="100%" focusable="false">${ICONS[name] || ''}</svg>`;
}
