// The start loads only what Home needs: a screen or a part that opens later comes in through lazyView / import() (js/lazy.js, js/open.js).
import test from 'node:test';
import assert from 'node:assert/strict';
import { startModules } from '../../tools/start-files.mjs';

const list = startModules();
const via = (file) => { const at = list.find((m) => m.file === file); return at && [file, ...(at.from ? via(at.from) : [])]; };

test('nothing that opens later is part of the start', () => {
  for (const f of ['views/settings', 'views/store', 'views/storepage', 'views/stats', 'views/trophies', 'views/downloads', 'views/media', 'views/friends', 'views/wizard', 'views/manage', 'views/storage',
    'views/page', 'views/library', 'views/search', 'views/folderscan', 'libfilter', 'searchindex', 'addons', 'addonstores', 'custom', 'phone', 'preload', 'parts/pathpicker', 'parts/dashplay']) {
    const way = via(`js/${f}.js`);
    assert.ok(!way, `${way?.join(' <- ')}: open it through js/open.js or import() it (docs/performance.md, "Start with some thirty screens")`);
  }
});

test('the start stays small', () => {
  const kb = list.filter((m) => !/\/i18n\w*\.js$/.test(m.file)).reduce((n, m) => n + m.bytes, 0) / 1024;
  const most = [...list].sort((a, b) => b.bytes - a.bytes).slice(0, 12).map((m) => m.file).join(', ');
  // generous on purpose; whoever meets it looks at node tools/start-files.mjs first
  assert.ok(list.length < 125 && kb < 720, `${list.length} modules, ${Math.round(kb)} KB without texts; the largest: ${most}`);
});
