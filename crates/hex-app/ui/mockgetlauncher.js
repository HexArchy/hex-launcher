// Mock of "install the launcher" (crates/hex-app/src/getlauncher.rs). Design-time: &nolauncher=<source>[,<source>] these launchers are
// missing although their games are in the library; &gl=<phase>[-<issue>] a setup of the first one in that state (downloading, checking,
// ready, open, done, failed-network, failed-signature, ready-denied, ready-notFinished, ...).
const H = typeof location === 'undefined' ? '' : location.hash;
const MB = 1024 ** 2;
const OFFERS = {
  steam: ['Steam', 2.3], epic: ['Epic Games Launcher', 252], gog: ['GOG GALAXY', 1], ea: ['EA app', 2], ubisoft: ['Ubisoft Connect', 251], battlenet: ['Battle.net', 4.5],
  itch: ['itch', 17], riot: ['Riot Client', null], xbox: ['Xbox', null],
};
export const MISSING = ((/[&#]nolauncher=([\w,]+)/.exec(H) || [])[1] || '').split(',').filter(Boolean);
export const noLauncher = (g) => { if (MISSING.includes(g.source)) throw 'launcher is not installed'; };

/** `came(source)`: the launcher is there now. */
export function makeGetLauncherCommands({ emit, NOW, came, isHere }) {
  const [, phase, issue] = /[&#]gl=(\w+)(?:-(\w+))?/.exec(H) || [];
  let run = 0;
  let view = phase ? { source: MISSING[0] || 'epic', app: OFFERS[MISSING[0] || 'epic'][0], phase, bytesDone: 96 * MB, bytesTotal: 252 * MB, issue: issue || null, startedAt: NOW - 30, finishedAt: ['done', 'failed'].includes(phase) ? NOW : null } : null;
  const say = (over) => { view = { ...view, ...over }; emit('launcher-setup-changed', { ...view }); };
  const later = (ms, fn) => { const mine = run; setTimeout(() => { if (mine === run) fn(); }, ms); };
  const load = (n) => later(300, () => { if (n < 10) { say({ bytesDone: Math.round(view.bytesTotal * n / 10) }); load(n + 1); } else { say({ phase: 'checking', bytesDone: view.bytesTotal }); later(700, () => say({ phase: 'ready' })); } });
  return {
    launcher_setup_info: async ({ source }) => { const o = OFFERS[source]; return o ? { app: o[0], via: null, here: isHere ? isHere(source) : !MISSING.includes(source), bytes: o[1] && Math.round(o[1] * MB) } : null; },
    launcher_setup_view: async () => view && { ...view },
    launcher_setup_start: async ({ source }) => {
      run++;
      view = { source, app: OFFERS[source][0], phase: 'downloading', bytesDone: 0, bytesTotal: Math.round(OFFERS[source][1] * MB), issue: null, startedAt: Math.floor(Date.now() / 1000), finishedAt: null };
      load(1);
      return { ...view };
    },
    launcher_setup_open: async () => {
      say({ phase: 'open', issue: null });
      later(2500, () => { if (MISSING.includes(view.source)) MISSING.splice(MISSING.indexOf(view.source), 1); came(view.source); say({ phase: 'done', finishedAt: Math.floor(Date.now() / 1000) }); });
      return { ...view };
    },
    launcher_setup_cancel: async () => { run++; view = null; emit('launcher-setup-changed', null); },
  };
}
