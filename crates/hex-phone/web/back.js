// The phone's own Back: closes what is open (a sheet, the "Play next" list) before it leaves the page. For every open layer there is one entry in
// the history of the browser; it is taken away again when the layer is closed in another way.

let count = () => 0; // how many layers are open
let close = () => {}; // closes the one on top
let ours = 0; // our entries before this place
let busy = true; // a step through the history is on its way, or this is not started
// the demo on the site draws this page in a frame: there the history is that of the page around it (Hex itself never lets itself be framed)
const framed = window.parent !== window;

export function startBack(parts) {
  ({ count, close } = parts);
  if (framed) return;
  history.scrollRestoration = 'manual';
  ours = history.state?.layer || 0; // loaded anew with something open
  busy = false;
  settle();
}

/** To be called when something was opened or closed. */
export function settle() {
  if (busy) return;
  const want = count();
  if (want < ours) {
    busy = true;
    history.go(want - ours);
  }
  while (ours < want) history.pushState({ layer: ++ours }, '');
}

addEventListener('popstate', (e) => {
  if (framed) return;
  const to = e.state?.layer || 0;
  if (!busy) {
    busy = true;
    for (let n = Math.min(ours, count()); n > to; n--) close();
  }
  ours = to;
  busy = false;
  settle(); // something opened meanwhile, or this was Forward to a layer that is long closed
});
