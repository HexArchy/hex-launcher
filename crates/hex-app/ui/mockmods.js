// Mock of the mods of a game (see crates/hex-app/src/mods.rs). Without a flag no game has any, so "Manage game" looks as before.
// Design-time: #home/<n>&mods opens the page, #home/<n>&manage&hasmods shows its row. &mods=<what>: mo2 (profiles), warn (anti-cheat),
// older (the loader is older than the game), gone (the chosen setup is missing), modsnone, modsfail, modswait (a game runs), long.
const MB = 1024 ** 2;

export function makeModsCommands({ find, NOW }) {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const kind = () => (/[&#]mods=(\w+)/.exec(location.hash) || [])[1] || '';
  const any = () => /[&#](mods|hasmods)(=|&|$)/.test(location.hash);
  let chosen = null, seen = false;
  const mod = (name, version, off = false) => ({ name, version, off });
  const group = (id, k, name, detail, mods, more = {}) => ({ id, kind: k, name, detail, mods, on: mods.filter((m) => !m.off).length, total: mods.length, always: false, manager: false, folder: true, ...more });
  const NAMES = { 2009463077: 'Harmony', 818773962: 'HugsLib', 1279012058: 'Better Workbench Management', 2023507013: null };

  const loader = () => group('bepinex', 'bepinex', 'BepInEx', '5.4.22', [mod('Better Map', '1.4.0'), mod('Bigger Backpack', '2.0.1'), mod('Quiet Rain', '0.9.3')]);
  const shop = () => group('workshop', 'workshop', 'Steam Workshop', undefined, Object.keys(NAMES).map((item) => ({ name: item, item, off: false })), { bytes: 412 * MB, always: true });
  const plain = { id: '', mods: false, name: '' };
  const MO2 = 'Mod Organizer 2';

  function report() {
    const k = kind();
    const base = { waiting: false, groups: [], ways: [], chosen: chosen ?? '', gone: false, warning: null };
    if (!any() || k === 'modsnone') return base;
    if (k === 'modswait') return { ...base, waiting: true };
    if (k === 'mo2' || k === 'gone') {
      const profile = (chosen || '').split('|')[2] || 'Main';
      const mods = [mod('SkyUI', '5.2SE'), mod('Unofficial Skyrim Special Edition Patch', '4.3.2'), mod('Static Mesh Improvement Mod', '4.0.4'), mod('A Quality World Map', '9.0.1', true)];
      const ways = [plain, { id: 'mo2|Skyrim|Main', mods: true, name: MO2, detail: 'Main' }, { id: 'mo2|Skyrim|Survival', mods: true, name: MO2, detail: 'Survival' }];
      const gone = k === 'gone' && chosen === null;
      return { ...base, groups: [group('mo2|Skyrim', 'mo2', MO2, profile, mods, { manager: true })], ways, chosen: gone ? 'mo2|Skyrim|Old' : base.chosen, gone };
    }
    if (k === 'long') {
      const many = Array.from({ length: 300 }, (_, i) => mod(i ? `Mod number ${i + 1}` : 'A mod with a very long name that its author did not want to make any shorter than this', `1.${i}.0`, i % 7 === 3));
      return { ...base, groups: [group('r2|r2modman', 'r2', 'r2modman', 'Default', many, { manager: true, total: 842, on: 799 })] };
    }
    const w = seen ? null : k === 'warn' ? { key: 'anticheat:BepInEx', kind: 'anticheat', loader: 'BepInEx', anticheat: 'Easy Anti-Cheat' }
      : k === 'older' ? { key: 'older:BepInEx:1', kind: 'older', loader: 'BepInEx', gameAt: NOW - 3 * 86400, loaderAt: NOW - 200 * 86400 } : null;
    return { ...base, groups: [loader(), shop()], ways: [{ ...plain, id: 'off', name: 'BepInEx' }, { id: '', mods: true, name: 'BepInEx' }], warning: w };
  }

  return {
    mods_info: async ({ id }) => {
      if (!find(id)) throw 'unknown game';
      await sleep(any() ? 250 : 0);
      if (kind() === 'modsfail') throw 'mock: failed';
      return report();
    },
    mods_names: async () => { await sleep(300); return { ...NAMES }; },
    mods_choose: async ({ way }) => { await sleep(80); chosen = way; },
    mods_open: async () => {},
    mods_seen: async () => { seen = true; },
  };
}
