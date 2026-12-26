// Mock of the overlays of others (src/overlay/others.rs). Design-time, with &ingame: &ovlopen (Steam runs), &ovlnone (nothing to switch),
// &ovlfail=<code> (game-running, shutdown-timeout, unreadable, busy, write-failed).
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);
const code = () => (/&ovlfail=([\w-]+)/.exec(location.hash) || [])[1];

export function makeOverlayCommands() {
  let off = false, kept = false;
  const view = () => {
    const there = flag('ingame') && !flag('ovlnone'), win = there && !flag('macos');
    return { off: there && off, steam: there, steamOn: there && (!off || kept), bar: win, steamOpen: flag('ovlopen'), byHand: win ? ['Discord', 'AMD Software'] : [] };
  };
  return {
    overlay_info: async () => view(),
    overlay_set: async ({ off: to, keep }) => {
      if (!view().steam) throw 'not here';
      if (code()) throw code();
      off = to; kept = !!keep;
      return view();
    },
  };
}
