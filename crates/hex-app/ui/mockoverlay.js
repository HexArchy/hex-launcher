// Mock of Steam's overlay for one game (src/overlay/others.rs). Design-time: #page/<n>&ovl (it may be switched off; without the flag nothing is
// offered, as in the app), &ovlopen (Steam runs), &ovlfail=<code> (unreadable, busy, write-failed, gone).
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);
const code = () => (/&ovlfail=([\w-]+)/.exec(location.hash) || [])[1];

export function makeOverlayCommands({ find }) {
  const off = new Set();
  const view = (id) => ({ offered: flag('ovl'), game: flag('ovl') && (find(id) || {}).source === 'steam' ? { off: off.has(id), steamOpen: flag('ovlopen') } : null });
  return {
    overlay_info: async ({ id }) => view(id),
    overlay_set: async ({ id, off: to }) => {
      if (!view(id).game) throw 'gone';
      if (flag('ovlopen')) throw 'steam-open';
      if (code()) throw code();
      if (to) off.add(id); else off.delete(id);
      return view(id);
    },
  };
}
