// The visitor's system, told the same way as js/i18n.js does (so the texts and the paths agree), and the made-up disks and
// folders of the demo: Windows has drive letters, a Mac and Linux do not.
const UA = navigator.userAgent;
export const OS = /Mac/i.test(UA) && !/iPhone|iPad/i.test(UA) ? 'macos' : /Linux/i.test(UA) && !/Android/i.test(UA) ? 'linux' : 'windows';
const pick = (o) => o[OS];

/** `games`: where the demo's store games live; `other`: what else fills the disk. Sizes in GB. */
export const DISKS = pick({
  windows: [{ id: 'D:\\', name: 'D:', label: { en: 'Games (demo)', ru: 'Игры (демо)' }, total: 1863, other: 212, folder: 'D:\\Games' },
    { id: 'C:\\', name: 'C:', label: { en: 'System (demo)', ru: 'Система (демо)' }, total: 931, other: 264, folder: 'C:\\Games' }],
  macos: [{ id: '/', name: '/', label: { en: 'demo', ru: 'демо' }, total: 994, other: 236, folder: '~/Games' },
    { id: '/Volumes/Games', name: 'Games', label: { en: 'External (demo)', ru: 'Внешний (демо)' }, total: 2000, other: 388, folder: '/Volumes/Games' }],
  linux: [{ id: '/mnt/games', name: 'games', label: { en: 'demo', ru: 'демо' }, total: 1863, other: 212, folder: '/mnt/games' },
    { id: '/', name: '/', label: { en: 'demo', ru: 'демо' }, total: 468, other: 131, folder: '~/Games' }],
});

/** A folder for the saves of a game. */
export const savesFolder = (name) => pick({ windows: 'C:\\Users\\Player\\Saved Games\\', macos: '~/Library/Application Support/', linux: '~/.local/share/' }) + name;

/** Launchers that exist on this system read their own libraries; Heroic holds Epic (Linux) and GOG games, Steam the rest. */
export function sourceHere(source) {
  if (OS === 'windows' || ['steam', 'itch', 'custom'].includes(source)) return source;
  if (source === 'gog' || (source === 'epic' && OS === 'linux')) return 'heroic';
  return source === 'epic' ? 'epic' : 'steam';
}
