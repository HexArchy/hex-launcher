// The one question before a game is uninstalled, from "Manage game" and from "Disk space": what, from which drive, how much it frees, and
// under it what happens after the yes. `how`: hex (Hex deletes the files), setup (the game's own uninstaller), windows (its page in Windows
// settings), client (the launcher asks once more), page (the launcher opens, the user uninstalls there). Loaded on first use.
import { state, gameById } from '../state.js';
import { sourceApp, fmtSize } from '../util.js';
import { openMenu } from './menu.js';
import { t } from '../i18n.js';

const short = (s, n) => (s.length > n ? s.slice(0, n - 1).trimEnd() + '…' : s);
const NEXT = { hex: 'uninstall.nextHex', setup: 'uninstall.nextSetup', windows: 'uninstall.nextWin', client: 'uninstall.nextClient', page: 'uninstall.nextPage' };

/** `disk`: what "Disk space" knows better than the library: { title, source, drive, bytes, shared }. */
export function askUninstall(id, { anchor, how, disk = null, run, ...opts }) {
  const g = gameById(id) || disk, dir = g.installDir || '';
  const twin = !disk && dir && state.games.find((x) => x.id !== id && x.installed && x.installDir === dir);   // two entries, one folder
  const { drive = (/^[A-Za-z]:/.exec(dir) || [''])[0].toUpperCase(), bytes = g.sizeBytes, shared = twin ? twin.title : null } = disk || {};
  const name = short(g.title, 40);
  const title = [shared ? t('dsk.askShared', { t: short(shared, 24) }) : bytes ? t('dsk.askFree', { s: fmtSize(bytes) }) : '',
    drive ? t('uninstall.askFrom', { t: name, d: drive }) : t('uninstall.askGame', { t: name })].filter(Boolean).join(' ');
  openMenu(anchor || document.body, [{ label: t('ask.cancel'), run: () => {} }, { label: t('uninstall.do'), run }], { title, full: true, note: t(NEXT[how], { app: sourceApp(g.source) }), ...opts });
}
