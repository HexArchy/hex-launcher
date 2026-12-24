// Mock of the stores' own questions (crates/hex-app/src/prompts) and of the itch.io licence. Design-time flags:
// &prompt=<kind>[:<source>[:<game id>]] a question is open (kinds: see "prompts" in js/i18n.js), &refused its window cannot be raised, &died the client closes 2 s later,
// &licence itch.io games have a licence that was not accepted yet (#library/installed ... &licence, or &play=itch:1001).
const H = typeof location === 'undefined' ? '' : decodeURIComponent(location.hash);

export function makePromptCommands({ find, emit }) {
  const m = /&prompt=(\w+)(?::(\w+)(?::([^&]+))?)?/.exec(H);
  const source = (m && m[2]) || 'steam', id = m && (m[3] ? source + ':' + m[3] : source === 'steam' ? 'steam:1091500' : null);
  let items = m ? [{ source, id, title: (find(id) || {}).title || null, kind: m[1], canShow: !(m[1] === 'admin' && H.includes('&macos')) }] : [];
  const push = (died = null) => emit('prompts-changed', { items, died });
  if (items.length && H.includes('&died')) setTimeout(() => { items = []; push(source); }, 2000);
  let accepted = false;
  const LICENCE = 'END USER LICENCE AGREEMENT\n\n' + Array.from({ length: 14 }, (_, i) => `${i + 1}. Moss Garden is provided as it is. You may install it on your own computers and make recordings of it. You may not sell copies of it or present it as your own work. This is paragraph ${i + 1} of the text the author has put into the game's folder.`).join('\n\n') + '\n\nEnd of the licence.';
  return {
    prompts_view: async () => items,
    prompt_show: async () => !H.includes('&refused'),
    prompt_dismiss: async ({ source: s }) => { items = items.filter((p) => p.source !== s); push(); },
    stage_show: async () => {},
    itch_licence: async ({ id: g }) => (H.includes('&licence') && g.startsWith('itch:') && !accepted ? LICENCE : null),
    itch_licence_answer: async ({ accept }) => { accepted = accept; return accept; },
  };
}
