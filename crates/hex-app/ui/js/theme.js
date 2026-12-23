// Theme and accent: attributes on <html> that css/theme.css reads. Applied at boot and whenever settings change.
import { state } from './state.js';

export const THEMES = ['dark', 'graphite', 'black'];
export const ACCENTS = ['white', 'silver', 'grey'];
/** The background tint (rgb) for a screen without art. */
const TINTS = { dark: '8 11 17', graphite: '15 15 17', black: '0 0 0' };

export const defaultTint = () => TINTS[state.settings.theme] || TINTS.dark;

export const CONTRASTS = ['auto', 'on', 'off'];
// Windows contrast themes and "increase contrast" on macOS; read here so that "auto" follows a change at once
const osContrast = window.matchMedia('(prefers-contrast: more), (forced-colors: active)');
osContrast.addEventListener?.('change', () => applyTheme());

export function applyTheme() {
  const r = document.documentElement;
  const s = state.settings;
  r.dataset.theme = THEMES.includes(s.theme) ? s.theme : 'dark';
  r.dataset.accent = ACCENTS.includes(s.accent) ? s.accent : 'white';
  const c = (/[&#]hc=(on|off)/.exec(location.hash) || [])[1] || s.contrast;   // design-time: #home/0&hc=on
  r.classList.toggle('hc', c === 'on' || (c !== 'off' && (osContrast.matches || !!state.env?.highContrast)));
}
