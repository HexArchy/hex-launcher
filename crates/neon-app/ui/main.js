// PLACEHOLDER entry point: proves the bridge (Tauri or mock) works. The UI agent replaces this file.
import { api, isTauri, onLibraryChanged } from './api.js';

const $ = (id) => document.getElementById(id);

function render(lib) {
  $('summary').textContent =
    `${lib.games.length} игр, лаунчеров: ${lib.launchers.length}` + (isTauri ? '' : ' (mock-данные)');
  $('list').replaceChildren(...lib.games.map((g) => {
    const li = document.createElement('li');
    const a = document.createElement('span'); a.textContent = g.title;
    const b = document.createElement('span'); b.className = 'muted'; b.textContent = g.source;
    li.append(a, b);
    return li;
  }));
}

$('mode').textContent = isTauri ? '' : 'браузерный режим';
$('wb-min').onclick = () => api.windowMinimize();
$('wb-max').onclick = () => api.windowToggleMaximize();
$('wb-close').onclick = () => api.windowClose();

onLibraryChanged(render);
api.getLibrary().then(render).catch((e) => { $('summary').textContent = 'Ошибка: ' + e; });
