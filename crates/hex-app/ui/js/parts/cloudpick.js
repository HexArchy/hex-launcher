// Choosing a shared folder: the clouds of this computer by their own names, then any other folder. Used by the library sync and the sign-in transfer.
import { t } from '../i18n.js';
import { openMenu } from './menu.js';

/** A cloud's own name instead of a path nobody knows ("iCloud Drive" lies in "com~apple~CloudDocs"). */
export function folderName(offers, p) {
  const o = offers.find((x) => p === x.path || (p.startsWith(x.path) && /[\\/]/.test(p[x.path.length])));
  return o ? o.name + p.slice(o.path.length) : p;
}

/** Two folders with one name are told apart by their place. */
const offerText = (offers, o) => (offers.filter((x) => x.name === o.name).length > 1 ? `${o.name} · ${o.path}` : o.name) + (o.inUse ? ` · ${t('sync.inUse')}` : '');

/** `choose(null)` asks for a folder with the dialog; without any offer that happens at once. */
export function pickCloud({ at, offers, folder, title, choose }) {
  if (!offers.length) return choose(null);
  openMenu(at, [...offers.map((o) => ({ label: offerText(offers, o), check: o.path === folder, run: () => choose(o.path) })), { label: t('sync.other'), run: () => choose(null) }], { title });
}
