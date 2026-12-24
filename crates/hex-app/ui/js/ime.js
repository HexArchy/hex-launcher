// Input methods (Chinese, Japanese, Korean). While a word is put together in a text field the keys belong to the input method: Enter takes the
// word, Esc drops it, the arrows go through the suggestions. No field and no screen may hear them, or Enter would send a form or open a game.
/** 229 is what WebKit says for the Enter that has just taken a word: isComposing is already false there. */
export const composing = (e) => e.isComposing || e.keyCode === 229;

const FIELD = /^(INPUT|TEXTAREA)$/;
/** Before every other listener of the window. The browser and the input method still get the key: only the page does not. */
export function mountIme() {
  window.addEventListener('keydown', (e) => { if (composing(e) && FIELD.test(e.target?.tagName)) e.stopImmediatePropagation(); }, true);
}

/** Half a word says nothing yet ("ni'hao", "ぜ"); a Korean syllable does. For work that leaves the PC with every letter. */
export const unfinished = (e) => !!e && e.isComposing && !/[\u3131-\u318e\uac00-\ud7a3]/.test(e.data || '');
