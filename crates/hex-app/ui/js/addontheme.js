// The theme an add-on may give Hex: a few colours of the page. On its own, because it applies at the start and the rest of the add-ons does not.
import { api } from './ipc.js';

const THEME_VARS = ['--bg-base', '--bg-layer', '--bg-plain', '--bg-settings', '--accent', '--accent-ink', '--tint'];

export function applyAddonTheme(theme) {
  const st = document.documentElement.style;
  for (const v of THEME_VARS) st.removeProperty(v);
  if (theme && theme.vars) for (const [k, v] of Object.entries(theme.vars)) if (THEME_VARS.includes(k)) st.setProperty(k, v);
}

export async function loadAddonTheme() {
  try { applyAddonTheme(await api.addonsActiveTheme()); } catch (e) { console.error(e); }
}
