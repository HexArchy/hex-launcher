// A picture or a clip somebody sent from the PC. It comes through the encrypted channel in pieces, is shown as an ordinary picture that the
// phone itself can save (a long press), and is dropped on the PC once this page has it.
import { send } from './link.js';
import { t } from './texts.js';

const known = new Set(); // shown, or being shown
const queue = [];
let ui = null;
let now = 0;

export const watchGifts = (parts) => (ui = parts);

/** The list of the PC's answer. New things are shown one after the other, and never in the place of what is open: a note is being written there. */
export function gifts(list) {
  for (const g of list) {
    if (known.has(g.n)) continue;
    known.add(g.n);
    queue.push(g);
  }
  if (!now) next();
}

function next() {
  const sheet = document.getElementById('sheet');
  if (queue.length && !sheet.hidden) {
    if (now >= 0) ui.toast(t('gift'));
    now = -1;
    const shut = new MutationObserver(() => {
      if (!sheet.hidden) return;
      shut.disconnect();
      setTimeout(next, 250);
    });
    shut.observe(sheet, { attributes: true });
    return;
  }
  const g = queue.shift();
  now = g ? g.n : 0;
  if (g) open(g);
}

async function load(g, tell) {
  const parts = [];
  let have = 0;
  while (have < g.size) {
    let r;
    // one lost answer is Wi-Fi
    for (let i = 0; i < 3 && !(r instanceof Uint8Array); i++) {
      r = await send({ c: 'sent', n: g.n, part: parts.length }, 25000).catch(() => null);
      if (r?.e === 'gone') return null;
      if (r?.e) await new Promise((ok) => setTimeout(ok, 500));
    }
    if (!(r instanceof Uint8Array) || !r.length) return null;
    parts.push(r);
    have += r.length;
    tell(Math.min(100, Math.floor((have / g.size) * 100)));
  }
  return new Blob(parts, { type: g.type });
}

async function open(g) {
  const { openSheet, closeSheet, button, el } = ui;
  const clip = g.type.startsWith('video/');
  const title = g.title || t(clip ? 'giftClip' : 'giftPicture');
  const text = el('p', '', t('loading', { p: 0 }));
  let url = '';
  let live = true;
  const over = () => {
    if (!live) return;
    live = false;
    if (url) setTimeout(() => URL.revokeObjectURL(url), 60000); // the phone may still be saving it
    if (done.isConnected) closeSheet();
    setTimeout(next, 250);
  };
  const done = button('plain', 'close', over);
  openSheet([el('small', '', t('gift')), el('h1', '', title), text, done], title);
  // closed by a tap beside it or with Escape
  const gone = new MutationObserver(() => {
    if (!done.isConnected || document.getElementById('sheet').hidden) {
      gone.disconnect();
      over();
    }
  });
  gone.observe(document.getElementById('sheet'), { attributes: true, childList: true, subtree: true });

  const blob = await load(g, (p) => live && (text.textContent = t('loading', { p })));
  send({ c: 'got', n: g.n }).catch(() => {});
  if (!live) return;
  if (!blob) {
    text.textContent = t('giftFailed');
    return;
  }
  url = URL.createObjectURL(blob);
  const pic = el(clip ? 'video' : 'img', 'gift');
  if (clip) Object.assign(pic, { controls: true, playsInline: true, preload: 'metadata' });
  else pic.alt = title;
  pic.src = url;
  text.before(pic);
  text.textContent = t(clip ? 'holdClip' : 'holdPicture');
  done.textContent = t('done');
  const save = el('a', 'main', t('save'));
  save.href = url;
  save.download = g.name;
  done.before(save);
}
