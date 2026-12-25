// Demo backend of what belongs to the visitor's own computer: sound and power (the system menu), the gallery, save backups,
// files and folders. A web page has none of it, so these are plain examples, and a button that would touch the computer says so.
import { makeSavesCommands } from '../mocksaves.js';
import { OS, savesFolder } from './os.js';
import { say } from './say.js';
import { setFloor } from '../js/scale.js';

// a phone on its side: the smaller size of demo.css, told to what counts tiles in a row
const phone = matchMedia('(max-height: 600px) and (orientation: landscape)'), fitPhone = () => setFloor(phone.matches ? 0.36 : 0.46);
fitPhone();
phone.addEventListener('change', fitPhone);

export function makePc({ find, emit, NOW, ru, abs, playables, log, setHero }) {
  // ---- system menu
  const outs = [{ id: 'speakers', en: 'Speakers (demo)', ru: 'Колонки (демо)', volume: 45 }, { id: 'phones', en: 'Headphones (demo)', ru: 'Наушники (демо)', volume: 60 }];
  let cur = outs[0], muted = false;
  const audio = () => ({ volume: cur.volume, muted, outputs: outs.map((o) => ({ id: o.id, name: ru() ? o.ru : o.en, current: o === cur })) });

  // ---- saves: the launcher's own mock, with a folder that fits this system and nothing said about where it was learnt
  const base = makeSavesCommands({ find, NOW, emit });
  const WIN = 'C:\\Users\\Player\\Saved Games\\';
  const saves = {
    ...base,
    saves_info: async (a) => {
      const r = await base.saves_info(a);
      return { ...r, places: r.places.filter((p) => p.key.startsWith(WIN)).map((p) => ({ ...p, key: savesFolder(p.key.slice(WIN.length)), by: 'user' })) };
    },
    saves_place: async (a) => {
      if (a.what === 'open') { say('folder'); return; }
      await base.saves_place({ ...a, key: WIN + a.key.slice(savesFolder('').length) });
    },
    saves_open_backups: async () => { say('folder'); },
    saves_pick_folder: async () => { say('files'); return false; },
  };

  // ---- the temporary files of the launcher, on the page Disk space
  const temp = { storeBytes: 38 << 20, artBytes: 412 << 20 };

  // ---- gallery: the demo games' own screenshots, dated by the demo's play log
  const favs = new Set();
  const shots = () => {
    const dirs = playables.map((g) => abs(`../games/${g.meta.key}/art`)), items = [];
    playables.forEach((g, i) => {
      const mine = log().filter((r) => r.id === g.id).sort((a, b) => b.start - a.start);
      for (const n of [1, 2, 3]) { const s = mine[Math.min(n - 1, mine.length - 1)]; if (s) items.push([i, `shot${n}.jpg`, s.start + Math.round(s.secs * n / 4), 240000 + n * 31000, i]); }
    });
    return { dirs, sep: '/', games: playables.map((g) => g.id), items: items.sort((a, b) => b[2] - a[2]), scanning: false, truncated: false, canCopy: !!(navigator.clipboard && navigator.clipboard.write) };
  };

  /** The browser's own clipboard: it takes PNG only. */
  async function copyPicture({ path }) {
    const pic = await createImageBitmap(await (await fetch(path)).blob());
    const c = new OffscreenCanvas(pic.width, pic.height);
    c.getContext('2d').drawImage(pic, 0, 0);
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': await c.convertToBlob({ type: 'image/png' }) })]);
  }

  return {
    couch_status: async () => ({ audio: audio(), battery: null, network: { kind: 'other', internet: navigator.onLine !== false }, pads: [], power: { sleep: true, restart: true, shutdown: true }, later: { available: false, action: null } }),
    couch_volume: async ({ volume, muted: m }) => { if (volume != null) cur.volume = volume; if (m != null) muted = m; },
    couch_output: async ({ id }) => { cur = outs.find((o) => o.id === id) || cur; return audio(); },
    couch_power: async () => { say('power'); },
    couch_later: async () => { say('power'); },
    couch_timer: async () => { say('power'); },
    quit_app: async () => { say('quit'); },
    ...saves,
    media_list: async () => { const r = shots(); return { ...r, favourites: r.items.flatMap((it, i) => (favs.has(r.dirs[it[0]] + r.sep + it[1]) ? [i] : [])) }; },
    media_favourite: async ({ path, on }) => { if (on) favs.add(path); else favs.delete(path); },
    media_seen: async () => {},
    phone_here: async () => [],
    media_game: async () => ({ items: [], total: 0, fresh: 0 }),   // the page already shows these pictures as the game's screenshots
    media_reveal: async () => { say('folder'); },
    media_copy: copyPicture,
    media_set_wallpaper: async ({ path }) => path,
    media_set_backdrop: async ({ id, path }) => setHero(id, path),
    open_folder: async () => { say('folder'); },
    open_wallpapers_folder: async () => { say('folder'); },
    open_launcher: async () => { say('launcher'); },
    install: async () => { say('install'); return 'installer'; },
    game_verify: async () => { say('verify'); },
    pick_game_file: async () => { say('files'); return null; },
    folder_pick: async () => { say('files'); return null; },
    folder_list: async () => [],
    folder_scan_state: async () => ({ phase: 'idle', root: '', done: 0, total: 0, rows: [], skipped: {}, capped: null, error: null, added: 0 }),
    folder_scan_cancel: async () => {},
    cache_info: async () => ({ ...temp }),
    clear_cache: async ({ kind }) => { temp[kind === 'store' ? 'storeBytes' : 'artBytes'] = 0; return { ...temp }; },
    bluetooth_open: async () => { say('bluetooth'); },
    screen_reader: async () => false, speak_aloud: async () => false,
    platform_capabilities: async () => ({
      os: OS, capabilities: [],
      features: { display: OS !== 'macos', frames: false, ingame: false, haptics: false, notifications: false, tray: false, streaming: false, phone: true, mcp: false, playnite: false, webviewRepair: false, windowsGames: OS === 'windows', accounts: false, steamSwitch: false, trophies: false, padWatch: false, bluetooth: true, dialogs: true, windowed: true, shortcuts: false },
    }),
  };
}

/** Rows of Settings and "Manage game" that need the installed launcher. A section title left without rows goes with them. */
const GONE = new Set(['add', 'friends', 'part-net-friends', 'ach', 'steam-key', 'nav-friends-list', 'nav-trophies', 'nav-addons', 'nav-backups', 'nav-start', 'notices', 'updates', 'bug', 'master', 'social', 'art', 'outside', 'nav-stream', 'nav-sync', 'nav-signins', 'start', 'update', 'quit', 'report', 'autostart', 'tray', 'mini', 'big', 'steam', 'ai', 'comp', 'verify', 'app', 'exe', 'fire']);
const GONE_CUSTOM = new Set(['disp', 'cfile', 'set', 'cremove', 'args', 'folder', 'reset', 'saves']);   // of a game that plays in the page
export const GONE_KEYS = [...GONE, ...GONE_CUSTOM];   // for tools/site/check-demo.mjs
export function visibleRows(rows) {
  const custom = rows.some((r) => r.key === 'cfile' || r.key === 'set');
  const left = rows.filter((r) => !GONE.has(r.key) && !/^(vp-|vib-|h-vib|test$|light$|sandbox$)/.test(r.key) && !(custom && GONE_CUSTOM.has(r.key)) && !(r.key === 'auto' && rows.some((x) => x.key === 'fs')));
  return left.filter((r, i) => r.kind !== 'head' || (left[i + 1] && left[i + 1].kind !== 'head'));
}
