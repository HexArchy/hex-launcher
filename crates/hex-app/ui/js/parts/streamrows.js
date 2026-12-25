// Settings > Playing from another PC: the PCs to play from, what this PC offers to other screens, and what it tells them.
// And its second page: single games for Moonlight's list.
import { t, locale } from '../i18n.js';
import { api } from '../ipc.js';
import { state } from '../state.js';
import { loadStream, setStreamView, setStreamHost } from '../stream.js';
import { lostRows } from './lost.js';
import { openMenu } from './menu.js';
import { askText } from './ask.js';
import { toast } from './toast.js';
import { gameThumb } from './art.js';

const MAX_GAMES = 40;   // hex-app/src/stream/host.rs
const GOOD_ID = /^[\w:.\-!+{}]{1,160}$/;

/** `rl` = the settings row list; `show(page)` opens a settings page, `jump(page)` one that hangs elsewhere; `rerender()` redraws it; `back()` leaves the second page. */
export function createStreamPages({ rl, show, jump, rerender, back }) {
  let busy = '', note = '', lost = false, reading = false;
  let picked = null, before = '';   // the games of the second page while they are being chosen, and what was ticked when it opened
  const ticks = () => [...picked].sort().join();

  async function load() {
    reading = true;
    lost = !(await loadStream());
    reading = false;
    rerender();
  }
  const fail = (e) => { console.error('stream', e); const k = String(e); toast(t(k === 'declined' ? 'set.vp.declined' : k === 'tooMany' ? 'sm.tooMany' : 'set.vp.fail', { n: MAX_GAMES }), 6000); };
  async function act(what, call) {
    if (busy) return false;
    busy = what; rerender();
    let ok = true;
    try { await call(); } catch (e) { ok = false; fail(e); }
    busy = ''; rerender();
    return ok;
  }

  // ---- this screen
  async function typeMac(pc) {
    const mac = await askText({ title: t('sm.macTitle', { pc: pc.name }), hint: t('sm.macHint'), placeholder: '1C:83:41:00:0E:FF', maxLength: 30, value: pc.mac || '', empty: true });
    if (mac == null) return;
    try { setStreamView(await api.streamSetMac(pc.id, mac)); rerender(); toast(t(mac ? 'sm.macSaved' : 'sm.macGone')); }
    catch (e) { console.error(e); toast(t(String(e) === 'badMac' ? 'sm.macBad' : 'toast.saveFail'), 6000); }
  }
  function pcMenu(pc) {
    const open = (how) => () => import('./streamplay.js').then((m) => m.openPc(pc, how));
    openMenu(rl.el('pc-' + pc.id), [
      ...(pc.hex ? [{ label: t('sm.openHex'), run: open('hex') }] : []),
      ...(pc.desktop ? [{ label: t('sm.openDesktop'), run: open('desktop') }] : []),
      { label: t('sm.mac'), run: () => typeMac(pc) },
    ], { title: pc.name });
  }
  const pcText = (pc) => [t(pc.hex ? 'sm.pc.hex' : pc.desktop ? 'sm.pc.desktop' : 'sm.pc.apps'), t(pc.wake ? 'sm.pc.wake' : 'sm.pc.noWake')].join('. ');
  const openMoonlight = () => api.streamOpen().then(() => toast(t('sm.openingApp'))).catch((e) => { console.error(e); toast(t('sm.e.noMoonlight')); });

  function clientRows(v) {
    const pcs = v.pcs.filter((p) => p.paired);
    const rows = [{ key: 'h-here', kind: 'head', label: t('sm.here') }];
    if (!v.client) return [...rows, { key: 'site', kind: 'action', label: t('sm.site'), desc: t('sm.siteHint'), run: () => api.streamSite().catch((e) => { console.error(e); toast(t('store.openFail')); }) }];
    for (const pc of pcs) rows.push({ key: 'pc-' + pc.id, kind: 'action', chev: true, label: pc.name, desc: pcText(pc), run: () => pcMenu(pc) });
    if (!pcs.length) rows.push({ key: 'pair', kind: 'info', quiet: true, label: t('sm.pair') });
    rows.push({ key: 'moon', kind: 'action', label: t('sm.openApp'), desc: pcs.length ? t('sm.openAppHint') : '', run: openMoonlight });
    return rows;
  }

  // ---- this PC on other screens
  const flipHex = (on) => act('hex', async () => {
    const r = await (on ? api.vibepolloAdd() : api.vibepolloRemove());
    setStreamHost(r.status);
    note = t(on ? 'sm.doneAdd' : 'sm.doneDel', { name: r.status.name });
  });
  function askRemove(host) {
    if (!host.games.length) { flipHex(false); return; }
    openMenu(rl.el('hex'), [{ label: t('ask.cancel'), run: () => {} }, { label: t('sm.removeDo'), run: () => flipHex(false) }], { title: t('sm.removeAsk') });
  }
  function hostRows(host) {
    if (!host || !host.found) return [];
    const rows = [{ key: 'h-host', kind: 'head', label: t('sm.host') }];
    if (host.ownList) return [...rows, { key: 'own', kind: 'info', quiet: true, label: t('sm.ownList', { name: host.name }) }];
    rows.push({ key: 'hex', kind: 'toggle', label: t('sm.hex'), desc: t(busy === 'hex' ? 'set.d.working' : 'sm.hexHint', { name: host.name }), on: host.installed, run: () => (host.installed ? askRemove(host) : flipHex(true)) });
    if (host.installed) rows.push({ key: 'games', kind: 'nav', label: t('set.cat.streamgames'), desc: t('sm.gamesHint'), value: host.games.length ? String(host.games.length) : '', run: () => { picked = null; show('streamgames'); } });
    if (note) rows.push({ key: 'note', kind: 'info', quiet: true, label: note });
    return rows;
  }

  const flipTell = (v) => act('tell', async () => {
    try { await api.streamTell(!v.tell); } catch (e) { console.error(e); }   // the choice is kept; a folder that is away now gets it later
    await loadStream();
  });

  function page() {
    const s = state.streaming;
    if (!s) return lost ? lostRows(t('set.loadFail'), load, reading) : [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
    const v = s.view, rows = [{ key: 'intro', kind: 'info', label: t('sm.intro') }];
    rows.push(...clientRows(v), ...hostRows(s.host));
    if (!v.client && !v.others && !(s.host && s.host.installed)) return rows;
    rows.push({ key: 'h-know', kind: 'head', label: t('sm.know') });
    if (v.sync) rows.push({ key: 'tell', kind: 'toggle', label: t('sm.tell'), desc: t(busy === 'tell' ? 'set.d.working' : 'sm.tellHint'), on: v.tell, run: () => flipTell(v) });
    else rows.push({ key: 'nosync', kind: 'info', quiet: true, label: t('sm.noSync') }, { key: 'nav-sync', kind: 'nav', label: t('set.cat.sync'), run: () => jump('sync') });
    return rows;
  }

  // ---- single games
  const games = () => state.games.filter((g) => g.installed && !g.addon && !g.hidden && GOOD_ID.test(g.id)).sort((a, b) => a.title.localeCompare(b.title, locale()));
  /** What the ticks change on the list of the host. */
  function changed() {
    const had = (state.streaming && state.streaming.host && state.streaming.host.games) || [];
    return picked ? { add: [...picked].filter((id) => !had.includes(id)).length, del: had.filter((id) => !picked.has(id)).length } : { add: 0, del: 0 };
  }
  async function save() {
    const { add, del } = changed();
    if (!add && !del) { back(); return; }
    const ok = await act('games', async () => { const r = await api.streamHostGames([...picked]); setStreamHost(r.status); note = t('sm.gamesDone', { name: r.status.name }); });
    if (ok) { picked = null; toast(note, 7000); back(); }
  }
  /** On the way out: true while the page stays. It asks and does not save by itself, because the system may want an administrator's yes for it. */
  function leave() {
    if (busy === 'games') return true;   // the save leads out by itself
    if (!picked || ticks() === before) return false;   // a game that is gone from this PC is a change of the list, but not of the player
    openMenu(null, [{ label: t('ask.cancel'), run: () => {} }, { label: t('kg.save'), run: save }, { label: t('kg.drop'), run: () => { picked = null; back(); } }], { title: t('sm.leaveAsk'), index: 1 });
    return true;
  }
  function gamesPage() {
    const host = state.streaming && state.streaming.host;
    if (!host || !host.found) return [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
    const list = games(), own = new Set(list.map((g) => g.id));
    if (!picked) { picked = new Set(host.games.filter((id) => own.has(id))); before = ticks(); }
    const { add, del } = changed();
    const flip = (id) => { if (picked.has(id)) picked.delete(id); else if (picked.size >= MAX_GAMES) { toast(t('sm.tooMany', { n: MAX_GAMES })); return; } else picked.add(id); rerender(); };
    if (!list.length && !host.games.length) return [{ key: 'none', kind: 'info', quiet: true, label: t('sm.gamesNone') }];
    return [
      { key: 'intro', kind: 'info', label: t('sm.gamesIntro') },
      { key: 'save', kind: 'action', icon: 'check', label: t('sm.save'), desc: add || del ? '' : t('sm.saveNone'), value: busy === 'games' ? t('set.d.working') : [add ? '+' + add : '', del ? '−' + del : ''].filter(Boolean).join('  '), run: save },
      ...list.map((g) => ({ key: 'g-' + g.id, kind: 'toggle', ...gameThumb(g), label: g.title, on: picked.has(g.id), run: () => flip(g.id) })),
    ];
  }

  return { load, page, gamesPage, leave };
}
