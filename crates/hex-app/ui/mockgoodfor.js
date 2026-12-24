// Mock of "Good for" (src/goodfor.rs) and of the Proton version of a game (src/proton.rs).
// Design-time: #library/all&lfgood=pad|sofa|online|offline|lang; #page/<index>&manage&ptn (a Windows game of Steam's on Linux), with &ptnhost (Game Mode: Steam cannot be
// closed), &ptnnone (no saves found), &ptnfail (the saves cannot be copied), &ptngone (the chosen version is no longer installed).
const flag = (k) => typeof location !== 'undefined' && location.hash.includes('&' + k);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const TOOLS = [['proton_experimental', 'Proton Experimental'], ['proton_10', 'Proton 10.0-3'], ['proton_9', 'Proton 9.0-4'], ['GE-Proton10-25', 'GE-Proton10-25']].map(([name, label]) => ({ name, label }));

const NEEDS_NET = /^(VALORANT|League of Legends|PUBG|Apex|Fortnite|Rocket League|Counter-Strike)/;

export function makeGoodForCommands({ games, find }) {
  const chosen = {};   // game id -> version
  const info = (id) => {
    if (!(flag('ptn')) || (find(id) || {}).source !== 'steam') return null;
    const current = id in chosen ? chosen[id] : flag('ptngone') ? 'GE-Proton8-32' : null;
    return { tools: structuredClone(TOOLS), current, canSet: !flag('ptnhost'), running: !flag('steamoff') };
  };
  return {
    // as in the real app: games without a page of Steam are unknown, and one page says nothing about languages
    library_good_for: async () => Object.fromEntries(games.map((g, i) => [g, i]).filter(([g, i]) => !g.system && (g.source === 'steam' || i % 2 === 0 || NEEDS_NET.test(g.title)))
      .map(([g, i]) => [g.id, { pad: i % 3 !== 2, sofa: i % 5 === 1, online: i % 4 === 0, ...(NEEDS_NET.test(g.title) ? { offline: false } : i % 6 === 5 ? {} : { offline: true }), ...(i % 9 === 4 ? {} : { lang: i % 7 !== 3 }) }])),
    proton_info: async ({ id }) => { await sleep(120); return info(id); },
    proton_set: async ({ id, tool, anyway }) => {
      if (!info(id)) throw 'no-steam';
      if (flag('steamrun')) throw 'game-running';
      if (tool && !TOOLS.some((x) => x.name === tool)) throw 'gone';
      await sleep(700);
      if (flag('ptnfail') && !anyway) throw 'saves';
      if (flag('steamfail')) throw 'shutdown-timeout';
      chosen[id] = tool;
      return { info: info(id), saved: !flag('ptnnone') && !anyway };
    },
    proton_open: async ({ id }) => { if (!info(id)) throw 'no-steam'; console.info('[mock] steam://gameproperties', id); },
  };
}
