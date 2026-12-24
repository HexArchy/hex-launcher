// The demo's phone page is the launcher's own (crates/hex-phone/web) with this file in the place of its link.js: no pairing and no network, the
// "PC" is the demo around this frame (site/demo/demo/phone.js).
export class LinkError extends Error {}

const pc = () => {
  try { return window.parent !== window && window.parent.__hexPhone; } catch { return null; }
};
export async function resume() { if (!pc()) throw new LinkError('off'); }
export async function pair() { await resume(); }
/** Sends one command. The answer: an object, or a Blob for a picture. A refusal is `{ e: reason }`. */
export async function send(cmd) {
  await resume();
  const r = await pc()(cmd);
  return typeof r.arrayBuffer === 'function' ? new Blob([await r.arrayBuffer()], { type: r.type }) : r;   // a picture made in the other window is no Blob of this one
}
/** The demo answers the open question itself. */
export function endWait() {}
export async function leave() { await pc()?.({ c: 'leave' }); }

// a press on the phone must not take the focus from the big screen: only a field for typing needs it
addEventListener('mousedown', (e) => { if (!e.target.closest('input, textarea')) e.preventDefault(); });
