// Mock of the system commands (caches, diagnostics, backup, wallpapers, notes, profiles, display), see crates/hex-app/src/sysmod.rs.
// Design-time: #nonotes, #signinnote (a store wants a new sign-in), #oneprofile, #nobackups, #nowalls.

import { makeBackupCommands } from './mockbackup.js';
import { makeSyncCommands } from './mocksync.js';
import { makeSigninCommands } from './mocksignin.js';
import { makeFamilyCommands } from './mockfamily.js';
import { makeScreenCommands } from './mockscreen.js';

const H = location.hash;
const flag = (f) => H.includes(f);
const MB = 1024 * 1024;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// tiny gradient wallpaper as inline SVG
const wall = (a, b) => 'data:image/svg+xml;utf8,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="1920" height="1080" fill="url(#g)"/><circle cx="1500" cy="300" r="380" fill="#fff" opacity=".08"/></svg>`);
const WALLS = flag('nowalls') ? [] : [{ name: 'Dusk', path: wall('#3a4a66', '#10141c') }, { name: 'Forest', path: wall('#3f6a58', '#0e1a16') }, { name: 'Ember', path: wall('#7a4a3a', '#1a0e0b') }];

/** What the bug report looks like: titles, folders and names are replaced (crates/hex-app/src/bugreport.rs). */
const REPORT = ['Hex Launcher diagnostics', 'version: 0.4.9', 'created: 20261212-120000 (UTC)', 'os: Windows 11 Pro build 26300', 'webview2: 131.0.2903.70', 'portable: false', 'profiles: 2, main one active: true', '',
  'games: 41 installed of 108', '  epic: 2 (2 installed)', '  steam: 106 (39 installed)', '', 'launchers found:', '  steam: yes', '  epic: yes', '  gog: no', '', 'settings:', '{', '  "theme": "dark",', '  "language": "ru",', '  "homePins": "<3>",', '  "wallpaper": "<set>",', '  "tray": true', '}', '',
  'accounts (state only):', '  steam: SignedIn', '  epic: Expired', '', 'log (last 300 lines; titles, folders, names and keys are replaced):',
  ...Array.from({ length: 12 }, (_, i) => `[${String(1200 + i * 340).padStart(6)} ms] play steam:#${i + 1}: starting <game> -> ${i % 3 ? 'started' : 'failed: <path> (os error 5)'}`)].join('\n');

export function makeSysCommands({ emit, NOW, getSettings, setSettings, library, onFamily }) {
  const H1 = 3600, D = 86400;
  let nextId = 10;
  let notes = flag('nonotes') ? [] : [
    { id: 4, kind: 'price', key: 'steam:1145350', title: 'Hades II', body: '1 299 ₽', at: NOW - 40 * 60, read: false },
    { id: 3, kind: 'free', key: 'epic:abc', title: 'Dispatch', body: '', at: NOW - 5 * H1, read: false },
    { id: 2, kind: 'found', key: 'x', title: 'Hades', body: '2', at: NOW - 1 * D, read: true },
    { id: 1, kind: 'update', key: '0.3.0', title: '0.3.0', body: '', at: NOW - 3 * D, read: true },
  ];
  if (flag('signinnote')) notes.unshift({ id: 6, kind: 'signin', key: 'gog', title: 'GOG', body: '', at: NOW - 6 * 60, read: false });
  if (flag('damaged')) notes.unshift({ id: 9, kind: 'data', key: 'settings.json', title: 'reset', body: '', at: NOW, read: false }, { id: 8, kind: 'data', key: 'library.json', title: 'restored', body: '', at: NOW, read: false });
  if (flag('child')) notes = notes.length ? [{ id: 5, kind: 'time', key: 'day', title: '15', body: 'day', at: NOW - 300, read: false }, ...notes.filter((n) => n.kind === 'update')] : [];   // the backend keeps the rest from a child
  const unread = () => notes.filter((n) => !n.read).length;
  let cache = { storeBytes: 38 * MB + 400 * 1024, artBytes: 912 * MB };
  let profiles = [{ id: 'default', name: '', active: true }];
  if (!flag('oneprofile')) profiles.push({ id: 'p1', name: 'Аня', active: false });
  const create = (name) => {
    const n = String(name).split(/\s+/).filter(Boolean).join(' ').slice(0, 30);
    if (!n) throw 'empty profile name';
    if (profiles.length >= 8) throw 'too many profiles';
    if (profiles.some((p) => p.name.toLowerCase() === n.toLowerCase())) throw 'a profile with this name exists';
    profiles.push({ id: 'p' + nextId++, name: n, active: false });
    return profiles[profiles.length - 1].id;
  };
  const family = makeFamilyCommands({ emit, NOW, library, profiles: { create, list: () => profiles, add: (p) => profiles.push(p), open: (id) => { profiles = profiles.map((p) => ({ ...p, active: p.id === id })); } } });
  onFamily(family);
  const views = () => profiles.map((p) => ({ ...p, child: family.f.kids.has(p.id) }));

  // design-time: #...&notify delivers a new note 4 s after start
  if (flag('notify')) setTimeout(() => { notes.unshift({ id: nextId++, kind: 'free', key: 'epic:live', title: 'Hades II Demo', body: '', at: Math.floor(Date.now() / 1000), read: false }); emit('notes-changed', unread()); }, 4000);

  return {
    cache_info: async () => ({ ...cache }),
    clear_cache: async ({ kind }) => {
      await sleep(500);
      if (kind === 'store') cache = { ...cache, storeBytes: 0 };
      else if (kind === 'art') cache = { ...cache, artBytes: 0 };
      else throw 'unknown cache';
      return { ...cache };
    },
    export_diagnostics: async () => { await sleep(400); return 'C:\\Users\\you\\.hex-launcher\\backups\\hex-diagnostics-20261212-120000.txt'; },
    bug_report_preview: async () => { await sleep(200); return { version: '0.4.9', os: 'Windows 11 Pro build 26300', diagnostics: REPORT }; },
    send_bug_report: async ({ text }) => { await sleep(700); if (flag('offline')) throw 'report not sent: io'; return '20261214-021500-' + (String(text || '').length % 10) + 'a3f9c'; },
    ...makeBackupCommands({ NOW, getSettings, setSettings }),
    ...makeSyncCommands({ emit, NOW }),
    ...makeSigninCommands({ emit, NOW }),
    list_wallpapers: async () => WALLS.map((w) => ({ ...w })),
    open_wallpapers_folder: async () => {},
    notes_list: async () => ({ items: notes.map((n) => ({ ...n })), unread: unread() }),
    notes_read: async ({ id }) => { notes.forEach((n) => { if (id == null || n.id === id) n.read = true; }); emit('notes-changed', unread()); return unread(); },
    notes_clear: async () => { notes = []; emit('notes-changed', 0); },
    profiles_list: async () => views(),
    ...family.commands,
    profile_create: async ({ name }) => { create(name); return views(); },
    profile_rename: async ({ id, name, pin }) => { profiles = family.rename(profiles, id, name, pin); return views(); },
    profile_delete: async ({ id, pin }) => {
      const p = profiles.find((x) => x.id === id);
      if (!p) throw 'unknown profile';
      if (p.id === 'default') throw 'the main profile cannot be deleted';
      if (p.active) throw 'the active profile cannot be deleted';
      family.remove(id, pin);
      profiles = profiles.filter((x) => x.id !== id);
      return views();
    },
    profile_switch: async ({ id, pin }) => { if (!profiles.some((p) => p.id === id)) throw 'unknown profile'; family.allow(id, pin); profiles = profiles.map((p) => ({ ...p, active: p.id === id })); location.reload(); },
    ...makeScreenCommands(() => library().games),
    quit_app: async () => {},
    // design-time: #linux / #macos show what an OS without the Windows-only parts looks like
    platform_capabilities: async () => {
      const win = !flag('linux') && !flag('macos');
      return {
        os: win ? 'windows' : flag('macos') ? 'macos' : 'linux',
        capabilities: [],
        // #linux&deck: Game Mode of a Steam Deck
        features: { display: win || flag('kde'), haptics: true, notifications: !flag('deck'), tray: !flag('deck'), frames: win, ingame: (win || flag('macos')) && flag('ingame'), streaming: true, phone: true, mcp: win, playnite: win, webviewRepair: win, windowsGames: win, accounts: true, steamSwitch: !flag('deck'), padWatch: !flag('deck') && !flag('macos'), dialogs: !flag('deck'), bluetooth: !flag('deck'), windowed: !flag('deck'), shortcuts: !flag('deck') },
      };
    },
    // design-time: #screens = two displays, #screenaway = the chosen one is switched off, #oddscreens = displays without names
    full_screen_displays: async () => {
      const named = !flag('oddscreens'), one = { id: 'dell', name: named ? 'DELL U2723QE' : '', w: 2560, h: 1440 }, tv = { id: 'tv', name: named ? 'LG TV SSCR2' : '', w: 3840, h: 2160 };
      const screens = flag('screens') || !named ? [one, tv] : [one], offered = screens.length > 1 || !!getSettings().fullScreenOn;
      return { offered, screens: offered ? screens : [], together: !flag('linux') && !flag('macos') && screens.length > 1 };
    },
    // design-time: #reader = a screen reader runs, #voice = the system speaks instead of the page (window.__spoken)
    screen_reader: async () => flag('reader'),
    speak_aloud: async ({ text }) => { if (flag('voice')) (window.__spoken = window.__spoken || []).push(text); return flag('voice'); },
    // design-time: #bigscreen = started with --big-screen, &playasked=<id> = by the shortcut of a game
    get_launch_mode: async () => ({ bigScreen: flag('bigscreen'), noSound: false, play: (/&playasked=([^&]+)/.exec(location.hash) || [])[1] || null }),
    shortcut_make: async ({ id }) => { if (flag('cutfail')) throw 'no desktop folder'; const g = library().games.find((x) => x.id === id && x.installed); if (!g) throw 'unknown game'; return g.title; },
    enter_big_screen_cmd: async () => { if (getSettings().bigScreenOnPad) emit('big-screen', { launch: false, play: null }); },
    // design-time: #nopad = no pad Hex can drive itself, #xpad = an Xbox pad; the page falls back to the Gamepad API on false
    haptic: async ({ name }) => { (window.__haptics = window.__haptics || []).push(name); return false; },
    mac_pads: async () => (flag('macos') && !flag('nopad') ? [{ name: 'Xbox Wireless Controller', battery: 80, charging: false }, { name: 'DualSense Wireless Controller', battery: 35, charging: true }] : []),
    // design-time: #nopadmouse = not possible here (Wayland), #macos&noax = the permission is missing
    pad_mouse_view: async () => { const usable = !flag('nopadmouse') && !flag('deck'), allowed = usable && !flag('noax'); return { usable, allowed, ready: allowed && getSettings().padMouse }; },
    pad_mouse_ask: async () => {},
    pad_is_ours: async () => true,
    pad_touched: async () => { window.__padTouched = (window.__padTouched || 0) + 1; },
    haptic_status: async () => (flag('nopad') ? [] : flag('xpad') ? [{ kind: 'xbox', conn: '' }] : [{ kind: 'dualsense', conn: 'usb' }]),
  };
}
