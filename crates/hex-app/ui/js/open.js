// Opens a screen whose module is loaded on first use (main.js mounts it, see lazy.js). Everything outside such a screen opens it from here:
// a static import of the view would pull it back into the start.
const opener = (load, name) => (...args) => load().then((m) => m[name](...args)).catch((e) => console.error(e));

export const openStats = opener(() => import('./views/stats.js'), 'openStats');
export const openTrophies = opener(() => import('./views/trophies.js'), 'openTrophies');
export const openGameTrophies = opener(() => import('./views/gametro.js'), 'openGameTrophies');
export const openPatchNotes = opener(() => import('./views/patchnotes.js'), 'openPatchNotes');
export const openWhatPlay = opener(() => import('./views/whatplay.js'), 'openWhatPlay');
export const openArrange = opener(() => import('./views/arrange.js'), 'openArrange');
export const openPadTest = opener(() => import('./views/padtest.js'), 'openPadTest');
export const openEdges = opener(() => import('./views/edges.js'), 'openEdges');
export const openStorage = opener(() => import('./views/storage.js'), 'openStorage');
export const openTemp = opener(() => import('./views/storage.js'), 'openTemp');
export const openKidGames = opener(() => import('./views/kidgames.js'), 'openKidGames');
export const openManage = opener(() => import('./views/manage.js'), 'openManage');
export const openGameHelp = opener(() => import('./views/gamehelp.js'), 'openGameHelp');
export const openArtPick = opener(() => import('./views/artpick.js'), 'openArtPick');
