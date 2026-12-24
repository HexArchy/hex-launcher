// Before Play: are there newer saves on another PC of the user? The backend (src/saves/travel.rs) puts them in place by itself when that is
// safe; what is left for this file is the question when both PCs were played, and the card for saves that are still on their way.
import { h } from './dom.js';
import { api } from './ipc.js';
import { t } from './i18n.js';
import { fmtDur } from './util.js';
import { toast } from './parts/toast.js';
import { holdCard } from './parts/prompt.js';
import { saveSize, saveWhen } from './parts/savetext.js';

const POLL = 5000;
/** A second press of the Play button must not answer a card that has just come up. */
const CALM = 600;
const PENDING = ['notYet', 'unread', 'busy'];
const FOREIGN = ['place', 'program', 'names', 'toobig'];
const CODES = ['link', 'locked', 'full', 'changed', 'damaged', 'unfinished'];
let asking = false;

/** True: go on with the start. */
export async function savesGate(g) {
  if (asking) return false;
  asking = true;
  const slow = setTimeout(() => toast(t('svt.look')), 1200);
  try {
    let r = await api.savesReady(g.id);
    for (;;) {
      clearTimeout(slow);
      if (r.state === 'go') {
        if (r.label) toast(t('svt.took', { pc: r.label }), 4000);
        else if (r.why) toast(t(r.why === 'password' ? 'svt.e.password' : 'svt.away'), 5000);
        return true;
      }
      const a = await (r.state === 'ask' ? choose(g, r) : wait(g, r));
      if (typeof a === 'boolean') return a;
      r = a || await api.savesReady(g.id);
    }
  } catch (e) {
    console.error(e);   // nothing was replaced: the game starts with what is here
    return true;
  } finally { clearTimeout(slow); asking = false; }
}

function card(opts, run) {
  return new Promise((res) => {
    const since = performance.now();
    let c = null, over = false;
    const end = (v) => { if (over) return; over = true; c.close(); res(v); };
    c = holdCard({ ...opts, back: () => end(false), buttons: opts.buttons.map(([label, v]) => [label, () => performance.now() - since > CALM && end(v)]) });
    if (run) run(end, () => over);
  });
}

/** `newer`: the later one of the two. */
function side(c, newer) {
  const lines = c.bytes
    ? [(c.at ? saveWhen(c.at) : t('svt.noTime')) + (newer ? ' · ' + t('svt.newer') : ''), c.secs >= 60 ? t('svt.played', { d: fmtDur(c.secs) }) : '', saveSize(c.bytes)]
    : [t('svt.none')];
  return h('span', { class: 'sv-side' }, h('b', null, c.here ? t('svt.here') : c.label || t('svt.other')), lines.filter(Boolean).map((l) => h('span', null, l)));
}

async function choose(g, r) {
  const [a, b] = r.cards.map((c) => (c.bytes && c.at) || 0), last = a && b && a !== b ? (b > a ? 1 : 0) : -1;
  const v = await card({ title: t('svt.askTitle'), text: t('svt.askText'), pair: true, focus: Math.max(0, last), buttons: r.cards.slice(0, 2).map((c, i) => [side(c, i === last), i + 1]) });
  if (!v) return false;
  const slow = setTimeout(() => toast(t('svt.putting')), 700);
  try { await api.savesChoose(g.id, r.token, v === 2); } catch (e) { console.error(e); clearTimeout(slow); return { state: 'wait', why: String(e), label: '' }; }
  clearTimeout(slow);
  return null;
}

async function wait(g, r) {
  const pc = r.label || t('svt.other'), coming = PENDING.includes(r.why);
  const text = r.why === 'busy' ? t('svt.busyText') : coming ? t('svt.comingText') : r.why === 'newer' ? t('svt.newerText') : FOREIGN.includes(r.why) ? t('svt.foreignText') : t('sv.e.' + (CODES.includes(r.why) ? r.why : 'io'));
  const v = await card({ title: r.why === 'busy' ? t('sv.e.busy') : coming ? t('svt.coming', { pc }) : t('svt.cannot', { pc }), text, buttons: [[t('ask.cancel'), false], [t('svt.anyway'), true]] }, coming && (async (end, over) => {
    while (!over()) {
      await new Promise((res) => setTimeout(res, POLL));
      if (over()) return;
      const n = await api.savesReady(g.id).catch(() => null);
      if (n && (n.state !== 'wait' || n.why !== r.why)) end(n);
    }
  }));
  if (v === true) await api.savesSkip(g.id).catch((e) => console.error(e));
  return v;
}
