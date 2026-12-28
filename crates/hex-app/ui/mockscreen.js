// Mock of "Screen and sound" of a game (crates/hex-app/src/display.rs, sysmod.rs).
// Design-time: #...&gamescreen opens the page; &gsset: everything is chosen, &gsaway: the chosen TV is not connected, &gsstream: somebody
// plays from this PC elsewhere, &gsfail: no answer, &gsone: one display and one output, &nodisplay: nothing to choose from,
// &linux / &macos: what those offer (&kde: a Wayland desktop, with HDR), &gsothers: two other games have settings.
const flag = (f) => location.hash.includes(f);

const list = (w, h, ...hz) => hz.map((x) => ({ w, h, hz: x }));
const TV = [...list(3840, 2160, 120, 100, 60, 50), ...list(2560, 1440, 120, 60), ...list(1920, 1080, 120, 60), ...list(1280, 720, 60)];
const DESK = [...list(2560, 1440, 165, 144, 120, 60), ...list(1920, 1080, 165, 144, 120), ...list(1600, 900, 60), ...list(1280, 1024, 75, 60), ...list(1280, 720, 60), ...list(1024, 768, 75, 60)];
const same = (a, b) => a.w === b.w && a.h === b.h && a.hz === b.hz;

export function makeScreenCommands(games = () => []) {
  const linux = flag('linux') && !flag('kde'), mac = flag('macos'), one = flag('gsone');
  const desk = { id: 'desk', name: 'DELL U2723QE', main: true, mode: DESK[flag('gshz') ? 3 : 0], hdr: linux ? null : false, modes: DESK };
  const tv = { id: 'tv', name: 'LG TV', main: false, mode: TV[2], hdr: linux ? null : false, modes: TV };
  const away = flag('gsaway');
  const screens = mac || flag('deck') ? [] : one || away ? [desk] : [desk, tv];
  const outputs = [{ id: 'phones', name: 'Headphones (USB Audio)', current: true }, ...(one || away ? [] : [{ id: 'tv', name: 'LG TV (NVIDIA High Definition Audio)', current: false }])];
  const plans = mac ? [] : linux ? ['performance', 'balanced', 'power-saver'].map((id) => ({ id, name: '', current: id === 'balanced' }))
    : [{ id: 'b', name: 'Balanced', current: true }, { id: 'p', name: 'High performance', current: false }, { id: 's', name: 'Power saver', current: false }];
  const chosen = { hdr: true, mode: TV[0], modeOn: 'tv', screen: { id: 'tv', name: 'LG TV' }, sound: { id: 'tv', name: 'LG TV (NVIDIA High Definition Audio)' } };
  const prefs = {}, seen = [];
  let trial = null;
  // what the other games of the library have
  const others = (id) => {
    const list = Object.entries(prefs).filter(([g, p]) => g !== id && p);
    if (flag('gsothers')) {
      const free = games().filter((g) => g.id !== id && !(g.id in prefs)).slice(1, 3);
      [chosen, { hdr: false, mode: null, sound: { id: 'phones', name: 'Headphones (USB Audio)' }, plan: plans[1] && { id: plans[1].id, name: plans[1].name } }].forEach((p, i) => free[i] && list.push([free[i].id, p]));
    }
    return Object.fromEntries(list);
  };
  const here = flag('gshere') && screens.length > 1 ? screens.find((s) => !s.main).id : null;   // Hex is on the other display
  const target = (p) => screens.find((s) => (p.screen || here ? s.id === (p.screen ? p.screen.id : here) : s.main));
  return {
    display_info: async ({ id }) => {
      if (flag('gsfail')) throw 'mock: failed';
      const base = { streaming: flag('gsstream'), followed: true, hdrGame: true, here, others: others(id), pref: prefs[id] || (id in prefs ? null : flag('gsset') || away ? chosen : null) };
      return flag('nodisplay') ? { ...base, screens: [], outputs: [], plans: [] } : { ...base, screens, outputs, plans };
    },
    display_set_pref: async ({ id, pref }) => {
      if (pref && pref.mode) {
        const s = target(pref), was = prefs[id];
        if (s && (same(s.mode, pref.mode) || seen.some((x) => x.screen === s.id && same(x.mode, pref.mode)))) pref = { ...pref, modeOn: s.id };
        else if (!was || !was.mode || !same(was.mode, pref.mode)) { if (!(flag('gsset') || flag('gsothers') || away) || !same(chosen.mode, pref.mode)) throw 'untried'; }
      }
      prefs[id] = pref;
    },
    display_try: async ({ screen, mode }) => { if (flag('gsstream')) throw 'streaming'; trial = { screen, mode }; return 15; },
    display_try_end: async ({ keep }) => { const x = trial; trial = null; if (keep && x) seen.push(x); return !!(keep && x); },
  };
}
