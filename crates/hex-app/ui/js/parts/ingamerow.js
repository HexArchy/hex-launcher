// Hex's own overlay over a running game (src/overlay/ingame.rs): the page in Settings (its rows, those about the overlays of others, and between them the switch of "How games run", which the counter needs) and the one row in the menu of a game.
// Neither is there without feature('ingame'), and a grown-up sets both, for a child as well.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { state, subscribe, feature, isChild } from '../state.js';
import { toast } from './toast.js';
import { openMenu, openSub } from './menu.js';
import { askChoice, askReview, askText } from './ask.js';
import { middleNames } from './glyphs.js';

/** What holds on this PC, once somebody has asked; the search and the page go by it. */
let view = null, discord = null, others = null;
export const ingameView = () => view;
export const othersView = () => others;
export const askIngame = async () => {
  if (!feature('ingame') || isChild()) return;
  // each is a part of the page: without its answer the rest stands all the same
  const part = (asked) => asked.catch((e) => { console.error(e); return null; });
  const call = part(api.discordView()), theirs = part(api.overlayInfo());
  view = await api.ingameView();
  [discord, others] = await Promise.all([call, theirs]);
};

/** How it is opened, said while a game starts: the first two times, and never where it would stay closed. */
export async function tellHow(id) {
  if (!feature('ingame') || isChild()) return;
  let told = 2;
  try { told = Number(localStorage.getItem('hex.ingameTold')) || 0; } catch { /* no storage: say nothing rather than each time */ }
  if (told >= 2) return;
  const [v, g] = await Promise.all([view || api.ingameView(), api.ingameGame(id)]);
  // the button in the middle is a choice of one's own: who made it knows
  if (v.call !== 'both') return;
  if (!g.offered || g.guarded || !(g.choice ?? g.all) || !state.running[id]) return;
  localStorage.setItem('hex.ingameTold', String(told + 1));
  toast(t('ing.tip', { call: t('ing.call.' + v.call, middleNames()) }), 7000);
}

const OTHERS_ERR = { 'game-running': 'sw.err.game', 'shutdown-timeout': 'sw.err.timeout', 'shutdown-failed': 'sw.err.timeout', 'start-failed': 'sw.err.start', busy: 'se.err.busy' };
const CALLS = ['both', 'middle'], CORNERS = ['topLeft', 'topRight', 'bottomLeft', 'bottomRight'];

/** `el(key)`: the row a menu hangs on; `frames()`: the rows of "How games run"; `rerender` draws the page again. */
export function ingamePage(el, rerender, frames = () => []) {
  let busy = false, asking = false, switching = false;
  async function save(change) {
    if (busy) return;
    busy = true;
    try { view = await api.ingameSet(change); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    busy = false; rerender();
  }
  const lost = ['number', 'closed', 'declined', 'application', 'network'];
  /** Discord's own question in its window. `app` is empty for Hex's own application. The error, or null. */
  async function connect(app) {
    let lostBy = null;
    asking = true; rerender();
    try { discord = await api.discordLink(app); toast(t('ing.dc.done')); } catch (e) {
      console.warn('discord', e);
      // stopped by the person: nothing to say
      if (asking) lostBy = String(e);
    }
    asking = false; rerender();
    return lostBy;
  }
  const sayLost = (e) => { if (e) toast(t('ing.dc.e.' + (lost.includes(e) ? e : 'other')), 7000); };
  /** One press with Hex's own application. Whom Discord does not let in there can make one of their own. */
  async function link() {
    if (!discord.shared || discord.app) return linkOwn();
    const e = await connect('');
    if (e !== 'application') return sayLost(e);
    // most people are done here: the way for those who make applications comes second
    if (await askChoice({ title: t('ing.dc'), hint: t('ing.dc.notYet'), buttons: [[t('launch.close'), false], [t('ing.dc.own'), true]], backLabel: null })) return linkOwn();
  }
  /** The steps to read, then the number. */
  async function linkOwn() {
    let app = discord.app;
    for (;;) {
      const go = await askReview({ title: t('ing.dc.how'), text: t('ing.dc.steps'), ready: true, buttons: [[t('ing.dc.number'), 'number'], [t('ing.dc.page'), 'page']] });
      if (!go) return;
      if (go === 'page') { api.discordPage().catch((e) => console.error(e)); continue; }
      app = await askText({ title: t('ing.dc.numberAsk'), hint: t('ing.dc.numberHint'), kind: 'number', maxLength: 20, value: app });
      if (app) break;
    }
    sayLost(await connect(app));
  }
  async function pressDiscord() {
    if (asking) { asking = false; rerender(); await api.discordCancel(); return; }
    if (!discord.linked || discord.stale) return link();
    if (!await askChoice({ title: t('ing.dc.offAsk'), hint: t('ing.dc.offHint'), buttons: [[t('ing.dc.off'), true]], backLabel: t('ask.cancel') })) return;
    try { discord = await api.discordUnlink(); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    rerender();
  }
  async function switchOther(change) {
    switching = true; rerender();
    try { others = await api.overlaySet(change); toast(t('ov.done')); } catch (e) {
      console.warn('overlays', e);
      toast(t(OTHERS_ERR[String(e)] || 'ov.err.other'), 7000);
      others = await api.overlayInfo().catch(() => others);
    }
    switching = false; rerender();
  }
  /** Only Steam's asks: purchases go with it, and a running Steam is closed for it and comes back. */
  async function pressSteam() {
    if (switching) return;
    others = await api.overlayInfo().catch(() => others);   // Steam may have been opened or closed since
    const off = others.steam === 'on', hint = [off && t('ov.lose'), others.steamOpen && t('ov.restart')].filter(Boolean).join(' ');
    if (hint && !await askChoice({ title: t(off ? 'ov.ask' : 'ov.askBack'), hint, buttons: [[t(off ? 'ov.go' : 'ov.goBack'), true]], backLabel: t('ask.cancel') })) return;
    return switchOther({ steam: off });
  }
  const choice = (key, list, now, name) => ({ key, kind: 'action', chev: true, value: t(name + now, middleNames()),
    run: () => openMenu(el(key), list.map((x) => ({ check: x === now, label: t(name + x, middleNames()), run: () => save({ [key]: x }) })), { title: t('ing.' + key) }) });
  return {
    load: async () => { await askIngame(); rerender(); },
    ready: () => !!view || !feature('ingame'),
    rows() {
      const v = view;
      if (!v) return [];
      const rows = [{ key: 'on', kind: 'toggle', on: v.on, desc: t('ing.onHint'), run: () => save({ on: !v.on }) }];
      if (v.on) rows.push({ ...choice('call', v.middle ? CALLS : ['both'], v.call, 'ing.call.'), desc: t(v.call === 'middle' ? 'ing.callMiddle' : 'ing.callHint') });
      rows.push(...frames());
      // numbers only while frames are read
      if (v.on && v.counter != null) rows.push({ key: 'counter', kind: 'toggle', on: v.counter, desc: t('ing.counterHint'), run: () => save({ counter: !v.counter }) });
      if (v.on && v.counter) rows.push(choice('corner', CORNERS, v.corner, 'ing.corner.'));
      if (v.on && discord) {
        const now = asking ? 'wait' : discord.stale ? 'stale' : discord.linked ? 'yes' : 'no';
        rows.push({ key: 'discord', kind: 'action', chev: true, value: t('ing.dc.' + now), desc: t(asking ? 'ing.dc.waitHint' : 'ing.dc.hint'), run: () => pressDiscord() });
      }
      const waits = (hint) => (switching ? t('set.d.working') : hint);
      if (others?.bar) rows.push({ key: 'bar', kind: 'toggle', on: others.bar === 'off', desc: waits(t('ov.loseBar')), run: () => { if (!switching) switchOther({ bar: others.bar === 'on' }); } });
      if (others?.steam) rows.push({ key: 'steam', kind: 'toggle', on: others.steam === 'off', desc: waits(t(others.steam === 'on' && others.bar ? 'ov.steamHint' : 'ov.steamPlain')), run: () => pressSteam() });
      if (others && others.byHand.length) rows.push({ key: 'byhand', kind: 'action', chev: true, desc: others.byHand.join(', '), run: () => askReview({ title: t('ing.byhand'), text: t('ov.steps', { list: others.byHand.join(', ') }), ready: true, buttons: [], backLabel: t('launch.close') }) });
      if (v.rest != null) rows.push({ key: 'rest', kind: 'toggle', on: v.rest, desc: t('ing.restHint'), run: () => save({ rest: !v.rest }) });
      return rows;
    },
  };
}

let known = { id: null, v: null };
async function learn() {
  const id = state.screen === 'page' ? state.pageId : null;
  if (!id || !feature('ingame') || isChild()) return;
  if (known.id !== id) known = { id, v: null };
  try { const v = await api.ingameGame(id); if (known.id === id) known.v = v; } catch (e) { console.error(e); }
}
subscribe((keys) => { if (keys.has('screen') || keys.has('pageId')) learn(); });

async function choose(id, choice) {
  try {
    const v = await api.ingameGameSet(id, choice);
    if (known.id === id) known.v = v;
  } catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

/** The menu's item for this game, or null. */
export function ingameItem(id) {
  const v = known.id === id && !isChild() ? known.v : null;
  if (!v || !v.offered) return null;
  if (v.guarded) return { label: t('ing.game'), desc: t('ing.guarded'), run: () => toast(t('ing.guardedWhy')) };
  const now = v.choice == null ? v.all : v.choice, name = (c) => t(c ? 'ing.yes' : 'ing.no');
  // the same as for all games is no choice of its own: it goes on with them
  return { label: t('ing.game'), desc: name(now), run: () => openSub([true, false].map((c) => ({ label: name(c), check: now === c, run: () => choose(id, c === v.all ? null : c) })), t('ing.game')) };
}
