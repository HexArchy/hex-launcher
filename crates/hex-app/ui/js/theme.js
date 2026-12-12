// Theme, accent and custom wallpaper: attributes on <html> that css/theme.css reads. Applied at boot and whenever settings change.
import { state } from './state.js';

export const THEMES = ['dark', 'graphite', 'black'];
export const ACCENTS = ['white', 'silver', 'blue', 'green', 'amber', 'rose'];
/** The tint the background gets when a screen has no art of its own (rgb, dark). */
const TINTS = { dark: '8 11 17', graphite: '15 15 17', black: '0 0 0' };

export const defaultTint = () => TINTS[state.settings.theme] || TINTS.dark;

export function applyTheme() {
  const r = document.documentElement;
  const s = state.settings;
  r.dataset.theme = THEMES.includes(s.theme) ? s.theme : 'dark';
  r.dataset.accent = ACCENTS.includes(s.accent) ? s.accent : 'white';
}
