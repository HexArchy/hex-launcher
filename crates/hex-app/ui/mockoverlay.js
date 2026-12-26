// Mock of the overlays of others (src/overlay/others.rs). Design-time, with &ingame: &ovlopen (Steam runs), &ovlnone (nothing to switch),
// &ovlfail=<code> (game-running, shutdown-timeout, unreadable, busy, write-failed).
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);
const code = () => (/&ovlfail=([\w-]+)/.exec(location.hash) || [])[1];

export function makeOverlayCommands() {
  const now = { steam: 'on', bar: 'on' };
  const view = () => {
    const there = flag('ingame') && !flag('ovlnone'), win = there && !flag('macos');
    return { steam: there ? now.steam : null, bar: win ? now.bar : null, steamOpen: flag('ovlopen'), byHand: win ? ['Discord', 'AMD Software'] : [] };
  };
  return {
    overlay_info: async () => view(),
    overlay_set: async (to) => {
      if (!view().steam) throw 'not here';
      if (code()) throw code();
      for (const k of ['steam', 'bar']) if (to[k] != null) now[k] = to[k] ? 'off' : 'on';
      return view();
    },
  };
}
