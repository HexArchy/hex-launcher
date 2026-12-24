// No launcher on this computer, or no game at all: the same two ways on in the setup, on an empty Home and in an empty Library.
// Loaded when one of them is pressed. The question, the download and the check are getlauncher.js; it reads the library again by itself.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { LAUNCHER_ORDER, OPTIONAL_LAUNCHERS } from '../util.js';
import { askLauncher } from '../getlauncher.js';
import { addGameFlow } from '../custom.js';
import { state } from '../state.js';
import { openMenu, isMenuOpen } from './menu.js';
import { toast } from './toast.js';

/** What Hex can install or open on this system and is not here yet: [{ source, app }], the known stores first, Steam on top. */
export async function launcherOffers() {
  const all = await Promise.all(LAUNCHER_ORDER.map((source) => api.launcherSetupInfo(source).then((o) => o && !o.here && { source, app: o.app }).catch((e) => { console.error(e); return null; })));
  const list = all.filter(Boolean);
  return { main: list.filter((o) => !OPTIONAL_LAUNCHERS.includes(o.source)), rest: list.filter((o) => OPTIONAL_LAUNCHERS.includes(o.source)) };
}

export async function installLauncher() {
  const place = () => state.screen + '/' + state.overlay, from = place(), pressedAt = performance.now();
  const { main, rest } = await launcherOffers();
  if (place() !== from || isMenuOpen()) return;   // every store was asked: the person has gone on, or pressed twice
  const items = (list) => list.map((o) => ({ label: o.app, run: () => askLauncher(o.source) }));
  const show = (list, at = null) => openMenu(null, list, { title: t('nl.which'), pressedAt: at });
  if (!main.length && !rest.length) toast(t('nl.nothing'));
  else if (!main.length || !rest.length) show(items([...main, ...rest]), pressedAt);
  else show([...items(main), { label: t('nl.others'), run: () => show(items(rest)) }], pressedAt);
}

export const addGame = () => addGameFlow();
