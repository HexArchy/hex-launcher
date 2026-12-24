// The last answer of a screen, for the first frame of its next opening. The screen asks again as before and draws anew only what differs.
import { state } from '../state.js';
import { lang } from '../i18n.js';

/** Whose answer it is: another profile, another language, another day or a game hidden meanwhile, and nothing of it is shown. */
const whose = () => { const f = state.family || {}, d = new Date(); return [f.profile, f.child, f.hiddenLocked, lang(), d.getFullYear(), d.getMonth(), d.getDate(), state.games.filter((g) => g.hidden).map((g) => g.id)]; };

/** `more()`: what else the answer hangs on. `mark()` is taken before the question and handed over with the answer: one that was asked for by somebody else is not kept. */
export function keeper(more = () => null) {
  let data = null, of = '';
  const mark = () => JSON.stringify([whose(), more()]);
  return {
    mark,
    put(asked, d) { data = d; of = asked; },
    take() { if (of !== mark()) data = null; return data; },
    clear() { data = null; },
  };
}

export const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
