// Mock of the addon commands (crates/hex-app/src/addons.rs). Same names and shapes. The sandbox does not exist in a plain browser, so
// `mockHandle` (called by js/addons.js instead of the iframe) plays the part of the sample addons from examples/addons.
// Design-time flags in the hash: #noaddons (empty list), #addonslow (the random-game addon never answers: shows the timeout path).

const H = location.hash;
const flag = (f) => H.includes(f);

const perm = (name, granted, risk = 'low', host = null) => ({ name, key: name.startsWith('net:') ? 'net' : name, host, risk, granted });

const SAMPLES = () => [
  {
    id: 'dev.hex.random-game', name: { ru: 'Случайная игра', en: 'Random game' }, version: '1.0.0', apiVersion: 1, author: 'Hex Launcher',
    description: { ru: 'Ряд на главном экране: пять случайных игр из библиотеки', en: 'A row on Home: five random games from your library' },
    icon: null, hasEntry: true, enabled: true, error: null, storageBytes: 0, overrides: [], exeRoots: [],
    permissions: [perm('home.sections', true), perm('games.read', true, 'medium'), perm('storage', true)],
    contributes: { homeSections: [{ id: 'random', title: { ru: 'Случайные', en: 'Random' } }], gameActions: [], librarySources: [], themes: [],
      settings: [{ key: 'count', type: 'number', label: { ru: 'Сколько игр показывать', en: 'How many games to show' }, min: 3, max: 12, default: 5 },
        { key: 'installedOnly', type: 'toggle', label: { ru: 'Только установленные', en: 'Installed only' }, default: false }] },
    settings: { count: 5, installedOnly: false },
  },
  {
    id: 'dev.hex.theme-dusk', name: { ru: 'Сумерки', en: 'Dusk' }, version: '1.0.0', apiVersion: 1, author: 'Hex Launcher',
    description: { ru: 'Тема с тёплым закатным фоном', en: 'A warm, dusky colour theme' },
    icon: null, hasEntry: false, enabled: true, error: null, storageBytes: 0,
    permissions: [perm('theme', true)],
    contributes: { homeSections: [], gameActions: [], librarySources: [], settings: [],
      themes: [{ id: 'dusk', name: { ru: 'Сумерки', en: 'Dusk' }, vars: { '--bg-base': '#14101a', '--bg-layer': '#191320', '--bg-plain': '#201829', '--bg-settings': '#120e18', '--accent': '255 205 170' } }] },
    settings: {},
  },
  {
    id: 'dev.example.shortcuts', name: { ru: 'Свои ярлыки', en: 'My shortcuts' }, version: '0.3.1', apiVersion: 1, author: 'Example',
    description: { ru: 'Добавляет в библиотеку программы и ссылки из списка', en: 'Adds programs and links from a list to the library' },
    icon: null, hasEntry: true, enabled: false, error: null, storageBytes: 0,
    permissions: [perm('library.source', false), perm('launch.exe', false, 'high'), perm('net:api.example.com', false, 'medium', 'api.example.com')],
    contributes: { homeSections: [], gameActions: [], librarySources: [{ id: 'list', title: { ru: 'Ярлыки', en: 'Shortcuts' } }], themes: [], settings: [] },
    settings: {},
  },
];

// examples/addons/mock-store, loaded from a folder in developer mode (#...&addondev)
const MOCK_STORE = () => ({
  id: 'dev.hex.mock-store', name: { ru: 'Тестовый магазин', en: 'Mock store' }, version: '1.0.0', apiVersion: 2, author: 'Hex Launcher',
  description: { ru: 'Пример магазина с ненастоящими загрузками', en: 'A sample store with pretend downloads' },
  icon: null, hasEntry: true, enabled: true, error: null, storageBytes: 412, overrides: [], exeRoots: [], devPath: 'D:\\addons\\mock-store',
  permissions: [perm('store.provider', true, 'medium'), perm('storage', true)],
  contributes: { homeSections: [], gameActions: [], librarySources: [], themes: [], settings: [], events: [],
    stores: [{ id: 'mock', name: { ru: 'Тестовый магазин', en: 'Mock store' }, capabilities: ['library', 'launch', 'install', 'update', 'uninstall', 'pause', 'cancel', 'progress', 'move', 'driveChoice'] }] },
  settings: {},
});

const EA_FIX = () => ({
  id: 'dev.hex.ea-fix', name: { ru: 'EA fix (пример)', en: 'EA fix (example)' }, version: '1.0.0', apiVersion: 1, author: 'Hex Launcher',
  description: { ru: 'Пример: заменяет встроенную интеграцию EA. Только для разработчиков, данные тестовые.', en: 'Example: replaces the built-in EA integration. For developers only, the data is mock.' },
  icon: null, hasEntry: true, enabled: false, error: null, storageBytes: 0, overrides: ['ea'], exeRoots: [],
  permissions: [perm('override:ea', false, 'high', 'ea')].map((p) => ({ ...p, key: 'override' })),
  contributes: { homeSections: [], gameActions: [], librarySources: [], themes: [], settings: [], provider: { capabilities: ['library', 'launch', 'art'] },
    commands: [], gamePanels: [], storeSources: [], metadata: [], wallpapers: [], launchHooks: [], tasks: [], locales: {} },
  settings: {},
});

const BUILTIN = [['steam', 'Steam'], ['epic', 'Epic Games'], ['ea', 'EA'], ['gog', 'GOG'], ['ubisoft', 'Ubisoft'], ['battlenet', 'Battle.net'], ['xbox', 'Xbox'], ['hydra', 'Hydra']];

export function makeAddonCommands() {
  let addons = flag('noaddons') ? [] : [...SAMPLES(), EA_FIX(), ...(flag('addondev') ? [MOCK_STORE()] : [])];
  let dev = flag('addondev');
  const logs = {};   // id -> lines
  const write = (id, level, source, text) => { const l = (logs[id] = logs[id] || []); l.push({ seq: (l.length ? l[l.length - 1].seq : 0) + 1, at: Date.now(), level, source, text }); };
  if (dev) { write('dev.hex.mock-store', 'info', 'addon', 'store ready, 4 games'); write('dev.hex.mock-store', 'warn', 'hex', 'store.library: 1 of 5 entries were dropped, for example {"title":"No id"}. An entry needs an id'); write('dev.hex.mock-store', 'error', 'addon', "Cannot read properties of undefined (reading 'title') (main.js:42:18)"); }
  const linked = (path, name) => {
    if (!dev) throw 'developer mode is off';
    if (!/^[A-Za-z]:\\/.test(path)) throw 'folder not found';
    const a = { ...MOCK_STORE(), id: 'dev.example.my-addon', name, version: '0.1.0', author: 'Your name', description: 'A row on Home', enabled: false, devPath: path, storageBytes: 0,
      permissions: [perm('home.sections', false)], contributes: { homeSections: [{ id: 'hello', title: 'Hello' }], gameActions: [], librarySources: [], themes: [], settings: [], events: [], stores: [] } };
    addons = [...addons.filter((x) => x.id !== a.id), a];
    return { id: a.id, name: a.name, version: a.version, replaced: null, needsGrant: ['home.sections'] };
  };
  const overrides = {};   // builtin id -> addon id
  let fallbacks = {};
  let theme = null;   // { addon, id }
  const find = (id) => addons.find((a) => a.id === id);
  const need = (id) => { const a = find(id); if (!a) throw 'not installed'; return a; };
  const themeInfo = (a, t) => ({ addon: a.id, addonName: a.name, id: t.id, name: t.name, vars: t.vars });
  const themes = () => addons.filter((a) => a.enabled && a.permissions.some((p) => p.name === 'theme' && p.granted)).flatMap((a) => a.contributes.themes.map((t) => themeInfo(a, t)));
  const clip = (s, n) => String(s == null ? '' : s).replace(/[\u0000-\u001f]/g, '').trim().slice(0, n);
  const store = {};

  return {
    addons_list: () => JSON.parse(JSON.stringify(addons)),
    addons_install: async ({ path }) => {
      if (!String(path || '').trim()) throw 'empty path';
      if (/bad/i.test(path)) throw 'file type not allowed in an addon: tool.exe';
      const a = { id: 'dev.example.imported', name: 'Imported', version: '1.0.0', apiVersion: 1, author: 'Someone', description: 'An addon installed from a file',
        icon: null, hasEntry: true, enabled: false, error: null, storageBytes: 0, permissions: [perm('storage', false), perm('notifications', false)],
        contributes: { homeSections: [], gameActions: [], librarySources: [], themes: [], settings: [] }, settings: {} };
      addons = [...addons.filter((x) => x.id !== a.id), a];
      return { id: a.id, name: a.name, version: a.version, replaced: null, needsGrant: a.permissions.map((p) => p.name) };
    },
    addons_remove: ({ id }) => { need(id); addons = addons.filter((a) => a.id !== id); if (theme && theme.addon === id) theme = null; },
    addons_set_enabled: ({ id, enabled }) => { const a = need(id); a.enabled = !!enabled; if (enabled) a.error = null; if (!enabled && theme && theme.addon === id) theme = null; },
    addons_set_permission: ({ id, perm: p, on }) => { const a = need(id); const x = a.permissions.find((q) => q.name === p); if (!x) throw 'the addon did not declare this permission'; x.granted = !!on; if (!on && p === 'theme' && theme && theme.addon === id) theme = null; },
    addons_grant_all: ({ id }) => { need(id).permissions.forEach((p) => { if (p.name !== 'launch.exe' && p.key !== 'override') p.granted = true; }); },
    addons_entry: () => '',
    addons_call: async ({ id, method, params }) => {
      const a = need(id);
      if (!a.enabled) throw { code: 'disabled', message: 'the addon is off' };
      if (method === 'storage.set') { store[id + params.key] = params.value; return { value: true, effect: null }; }
      if (method === 'storage.get') return { value: store[id + params.key] ?? null, effect: null };
      if (method === 'toast') return { value: true, effect: { kind: 'toast', text: clip(params.text, 120) } };
      throw { code: 'unknown_method', message: method };
    },
    addons_sanitize: ({ id, kind, value }) => {
      const a = need(id);
      const has = (n) => a.permissions.some((p) => p.name === n && p.granted);
      if (!a.enabled) throw { code: 'disabled', message: 'the addon is off' };
      if (!(kind === 'tiles' ? has('home.sections') : has('library.source'))) throw { code: 'denied', message: 'permission not granted' };
      const list = Array.isArray(value) ? value : (value && value.items) || [];
      return list.filter((x) => x && typeof x.id === 'string' && x.title).slice(0, kind === 'tiles' ? 30 : 500).map((x) => ({
        id: clip(x.id, 64), title: clip(x.title, 80), subtitle: x.subtitle ? clip(x.subtitle, 120) : null, art: null, ...mockLink(x.launch),
        game: has('games.read') && x.game ? clip(x.game, 64) : null }));
    },
    addons_launch: () => {},
    addons_set_setting: ({ id, key, value }) => {
      const a = need(id);
      const f = a.contributes.settings.find((s) => s.key === key);
      if (!f) throw 'no such setting';
      if (f.type === 'number' && !(typeof value === 'number' && value >= f.min && value <= f.max)) throw 'out of range';
      a.settings = { ...a.settings, [key]: value };
      return a.settings;
    },
    addons_themes: () => themes(),
    addons_active_theme: () => (theme ? themes().find((t) => t.addon === theme.addon && t.id === theme.id) || null : null),
    addons_set_theme: ({ addon, theme: tid }) => {
      if (!addon || !tid) { theme = null; return null; }
      const t = themes().find((x) => x.addon === addon && x.id === tid);
      if (!t) throw 'no such theme';
      theme = { addon, id: tid };
      return t;
    },
    // API 2: broken folders, events, stores, developer mode (crates/hex-app/src/addons_dev.rs)
    addons_broken: () => (flag('addonbroken') ? [{ folder: 'my-addon', message: 'The folder must be named like the id in hexaddon.json: dev.example.my-addon' }] : []),
    addons_event: () => [],
    addons_store_answer: ({ id, kind, value }) => {
      if (!need(id).enabled) throw { code: 'disabled', message: 'the addon is off' };
      const list = Array.isArray(value) ? value : (value && value.items) || [];
      if (kind === 'library') return list.map((g) => ({ id: g.id, title: clip(g.title, 80), subtitle: g.subtitle || null, installed: !!g.installed, updateAvailable: !!g.updateAvailable, version: g.version || null, sizeBytes: g.sizeBytes || null, art: { cover: null, square: null, hero: null, logo: null, icon: null } }));
      if (kind === 'downloads') return list.map((d) => ({ title: null, kind: 'install', issue: null, error: null, bytesDone: null, bytesTotal: null, speedBps: null, etaSecs: null, ...d }));
      return { toast: (value && value.toast) || null, launch: null, refused: false, play: null };
    },
    addons_drives: () => [{ drive: 'C:', freeBytes: 86 * 1024 ** 3 }, { drive: 'D:', freeBytes: 412 * 1024 ** 3 }],
    addons_dev_get: () => dev,
    addons_dev_set: ({ on }) => { dev = !!on; if (!dev) addons.forEach((a) => { if (a.devPath) a.enabled = false; }); },
    addons_dev_link: ({ path }) => linked(path, 'My add-on'),
    addons_dev_create: ({ path, name }) => linked(path, clip(name, 60)),
    addons_dev_reload: ({ id }) => { need(id); return { id, ok: true, error: null, needsGrant: [] }; },
    addons_dev_poll: () => [],
    addons_dev_check: ({ target }) => ({ ok: true, id: target, version: '1.0.0', problems: [
      { level: 'warning', file: 'hexaddon.json', field: 'permissions', message: 'The permission "storage" is declared but the code never uses it', hint: 'Remove it: people allow short lists more readily' }] }),
    addons_dev_pack: ({ id }) => { const a = need(id); return 'D:\\addons\\' + a.id + '-' + a.version + '.hexaddon'; },
    addons_dev_log: ({ id, after }) => (logs[id] || []).filter((l) => l.seq > after),
    addons_dev_log_clear: ({ id }) => { logs[id] = []; },
    addons_dev_note: ({ id, level, text }) => write(id, level, 'hex', text),
    addons_strike: () => false,
    addons_open_folder: () => {},
    addons_check_updates: () => { throw 'registry is not enabled'; },
    addons_providers: () => BUILTIN.map(([id, name]) => {
      const cands = addons.filter((a) => (a.overrides || []).includes(id));
      const act = overrides[id] && find(overrides[id]);
      const on = act && act.enabled && act.permissions.some((p) => p.name === 'override:' + id && p.granted);
      return { id, name, capabilities: ['library', 'launch', 'art'], overridable: ['library', 'launch', 'art', 'storeData'],
        active: on ? { addon: act.id, addonName: act.name, capabilities: act.contributes.provider.capabilities } : null,
        candidates: cands.map((a) => ({ addon: a.id, addonName: a.name, capabilities: a.contributes.provider.capabilities, enabled: a.enabled, granted: a.permissions.some((p) => p.name === 'override:' + id && p.granted) })),
        fallback: fallbacks[id] || null };
    }),
    addons_set_override: ({ builtin, addon, acknowledged }) => {
      const a = need(addon);
      if (!acknowledged) throw 'the warning was not confirmed';
      if (!(a.overrides || []).includes(builtin)) throw 'the addon does not override this integration';
      if (!a.enabled) throw 'turn the addon on first';
      if (!a.permissions.some((p) => p.name === 'override:' + builtin && p.granted)) throw 'permission override:' + builtin + ' is not granted';
      overrides[builtin] = addon; delete fallbacks[builtin];
    },
    addons_clear_override: ({ builtin }) => { delete overrides[builtin]; delete fallbacks[builtin]; },
    addons_route: ({ builtin }) => (overrides[builtin] ? { source: 'addon', addon: overrides[builtin] } : { source: 'builtin', addon: null }),
    addons_provider_failed: ({ builtin, reason }) => { delete overrides[builtin]; fallbacks[builtin] = 'the addon failed repeatedly (' + clip(reason, 80) + '): back to the built-in integration'; return true; },
    addons_provider_ok: () => {},
    addons_provider_sanitize: ({ cap, value }) => {
      if (cap === 'launch') return value && value.launch && value.launch.url ? { kind: 'url', url: value.launch.url } : (() => { throw { code: 'bad_params', message: 'launch target not allowed' }; })();
      const list = Array.isArray(value) ? value : (value && value.items) || [];
      return list.filter((x) => x && typeof x.id === 'string' && x.title).map((x) => ({ id: clip(x.id, 64), title: clip(x.title, 80), installed: !!x.installed, subtitle: x.subtitle ? clip(x.subtitle, 120) : null, art: { cover: null, square: null, hero: null, logo: null, icon: null }, launch: null }));
    },
    addons_sanitize_rich: ({ kind, value }) => (kind === 'action' || kind === 'command' ? { toast: (value && value.toast) || null, ...mockLink(value && value.launch), play: (value && value.play) || null } : value),
    addons_tasks_due: () => [],
    addons_warnings: () => [],
    addons_wallpaper_apply: () => { throw 'no wallpapers in the preview'; },
    addons_add_exe_root: ({ id, path }) => { const a = need(id); if (!/^([A-Za-z]:\\|\/)[^\\/]/.test(path) || /windows/i.test(path)) throw 'this folder cannot be used'; a.exeRoots = [...(a.exeRoots || []), path]; },
    addons_remove_exe_root: ({ id, path }) => { const a = need(id); a.exeRoots = (a.exeRoots || []).filter((r) => r !== path); },
  };
}

// the pretend store: a game downloads at 180 MB/s, "Broken Courier" always fails
const shop = [
  { id: 'lantern', title: 'Lantern Road', sizeBytes: 6 * 1024 ** 3, installed: false },
  { id: 'tidal', title: 'Tidal Courier', sizeBytes: 11 * 1024 ** 3, installed: true, updateAvailable: true },
  { id: 'orbit', title: 'Quiet Orbit', sizeBytes: 3 * 1024 ** 3, installed: true },
  { id: 'broken', title: 'Broken Courier', sizeBytes: 2 * 1024 ** 3, installed: false },
];
const jobs = new Map();   // game -> { kind, state, bytesDone, at }
const SPEED = 180 * 1024 ** 2;
function mockShop(method, { game }) {
  const g = shop.find((x) => x.id === game), j = jobs.get(game);
  if (method === 'store.library') return shop;
  if (method === 'store.downloads') {
    for (const [id, x] of jobs) {
      const s = shop.find((y) => y.id === id), now = Date.now();
      if (x.state === 'downloading') x.bytesDone = Math.min(s.sizeBytes, x.bytesDone + (SPEED * (now - x.at)) / 1000);
      x.at = now;
      if (id === 'broken' && x.bytesDone > 4e8) { x.state = 'failed'; x.issue = 'storeError'; x.error = 'the server closed the connection'; }
      if (x.state === 'downloading' && x.bytesDone >= s.sizeBytes) { x.state = 'done'; s.installed = true; s.updateAvailable = false; }
    }
    return [...jobs].map(([id, x]) => { const s = shop.find((y) => y.id === id); return { game: id, title: s.title, kind: x.kind, state: x.state, issue: x.issue || null, error: x.error || null, bytesDone: Math.round(x.bytesDone), bytesTotal: s.sizeBytes, speedBps: x.state === 'downloading' ? SPEED : null, etaSecs: x.state === 'downloading' ? Math.round((s.sizeBytes - x.bytesDone) / SPEED) : null }; });
  }
  if (['store.install', 'store.update', 'store.move'].includes(method)) jobs.set(game, { kind: method.slice(6), state: 'downloading', bytesDone: 0, at: Date.now() });
  if (method === 'store.pause') j.state = 'paused';
  if (method === 'store.resume') { j.state = 'downloading'; j.at = Date.now(); }
  if (method === 'store.cancel') jobs.delete(game);
  if (method === 'store.uninstall') g.installed = false;
  return method === 'store.launch' ? { toast: g.title } : {};
}

/** A link of an addon as the real host sees it, roughly: pages open, everything else of a store is refused. */
const mockLink = (l) => {
  const url = (l && l.url) || '', ok = /^(https?:\/\/|steam:\/\/store\/\d+$)/.test(url);
  return { launch: ok ? { kind: 'url', url } : null, refused: !!url && !ok };
};

/** What the sample addons answer when the host asks them (the real ones run in the sandbox: examples/addons/*). */
export async function mockHandle(id, method, params) {
  if (flag('addonslow') && id === 'dev.hex.random-game') await new Promise(() => {});
  if (id === 'dev.hex.random-game' && method === 'home.section') {
    const { api } = await import('./js/ipc.js');
    const lib = await api.getLibrary();
    const count = 5;
    const pool = lib.games.filter((g) => !g.hidden && !g.addon);
    const picks = [...pool].sort((a, b) => ((a.id.length * 7919 + a.id.charCodeAt(a.id.length - 1)) % 13) - ((b.id.length * 7919 + b.id.charCodeAt(b.id.length - 1)) % 13)).slice(0, count);
    return { items: picks.map((g) => ({ id: g.id, title: g.title, game: g.id })) };
  }
  if (id === 'dev.hex.ea-fix') {
    if (method === 'provider.library') return { items: [{ id: 'mock-1', title: 'Mock Tactics', installed: true, subtitle: 'Установлена (тестовые данные)' }, { id: 'mock-2', title: 'Mock Racing 2', installed: false }] };
    if (method === 'provider.launch') return { launch: { url: 'https://example.com/ea-fix/launch?game=' + encodeURIComponent(params.game) } };
    return {};
  }
  if (id === 'dev.hex.mock-store') return mockShop(method, params);
  if (id === 'dev.example.my-addon' && method === 'home.section') return [{ id: 'one', title: 'Hello from your add-on' }, { id: 'two', title: 'Open a page', subtitle: 'example.com', launch: { url: 'https://example.com' } }, { id: 'old', title: 'A link that starts a game', launch: { url: 'uplay://launch/635/0' } }];
  if (id === 'dev.example.shortcuts' && method === 'library.games') {
    return [{ id: 'docs', title: 'Hex Launcher: docs', subtitle: 'Ссылка', launch: { url: 'https://example.com/docs' } }];
  }
  return null;
}
