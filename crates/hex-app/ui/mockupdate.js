// Mock of the program's own update (crates/hex-app/src/updater.rs). Design-time flags:
// `upd` with &bare: the release has no news blocks, so only English has something to show.
// &updcheck=<idle|checking|newest|offline|failed|found|later|none>: what the last look for a new version found; pressing the row ends there again.
// &upd[=ask|download|wait|install|refused|failed] the update screens (bare: the question, "Update" plays the download), &upd=done / &upd=undone the start after an update, &upd=first the first start after Hex 0.4.9.
const H = typeof location === 'undefined' ? '' : decodeURIComponent(location.hash);

const NEWS = `### In short
- A new setup program: one screen, one button
- Updates have their own quiet screen
- Prices from GOG and Epic, each store with its own switch
- Installed Epic games are found on every PC

### Коротко
- Новая программа установки: один экран, одна кнопка
- У обновлений теперь свой спокойный экран
- Цены из GOG и Epic, каждый магазин можно выключить
- Установленные игры Epic находятся на любом компьютере

`;
const NOTES = (/&bare\b/.test(H) ? '' : NEWS) + `A calmer first start, updates that stay out of the way, and prices from more stores.

### Added
- **A new setup program.** One screen, one button, and it says what it is doing.
- **Price sources in Settings.** Each store can be switched on or off.
- **Copy the game detection report.** A short text that says what was checked.

### Changed
- **Updates have their own quiet screen.** The question, the download and the return look the same.

### Fixed
- **Installed Epic games were not found on some PCs.** Every known install layout is covered now.
- **A game started from its own launcher could open minimised.**
`;

export function makeUpdateCommands({ emit }) {
  const m = /&upd(?:=(\w+))?(?=&|$)/.exec(H);
  const kind = m ? m[1] || 'ask' : null;
  const base = { version: '0.5.0', current: '0.4.9', notes: NOTES, progress: null, error: null };
  const over = ['done', 'undone', 'first'].includes(kind);
  let state = kind && !over ? { ...base, phase: kind, progress: kind === 'download' ? 0.42 : kind === 'install' ? 1 : null, error: kind === 'failed' ? 'the server closed the connection' : null } : null;
  let outcome = over ? { ok: kind !== 'undone', version: '0.5.0', notes: NOTES, place: kind === 'first' ? null : { screen: 'home' }, moved: kind === 'first' } : null;
  const got = (/&updcheck=(\w+)/.exec(H) || [])[1] || 'idle';
  const look = (phase) => ({ phase, version: ['found', 'later'].includes(phase) ? base.version : '' });
  let check = look(got);
  const checked = (phase) => { check = look(phase); emit('update-checked', check); };
  const push = (s) => { state = s; emit('update-changed', s); };
  return {
    update_view: async () => { const o = outcome; outcome = null; return { state, outcome: o, check }; },
    update_answer: async ({ answer }) => {
      if (answer === 'no' || answer === 'seen') push(null);
      else if (answer === 'again') {
        checked('checking');
        const to = got === 'idle' ? 'found' : got;
        setTimeout(() => { checked(to); if (to === 'found') push({ ...base, phase: 'ask' }); }, 700);
      }
      else if (answer === 'yes') {
        let p = 0;
        const step = () => { p += 0.04; if (p < 1) { push({ ...base, phase: 'download', progress: p }); setTimeout(step, 120); } else push({ ...base, phase: 'install', progress: 1 }); };
        step();
      }
      return true;
    },
  };
}
