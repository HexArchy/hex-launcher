// "Экран и звук": what the screen, the sound and the power plan are while one game runs. Opened from "Управление игрой". The backend is
// src/display.rs; it refuses a resolution nobody has seen yet, which is then shown for a few seconds first.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, gameById } from '../state.js';
import { t } from '../i18n.js';
import { createRows } from '../parts/rows.js';
import { emptyPage } from '../parts/empty.js';
import { openMenu, closeMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';
import { choices, sentence, suggestion, takeFrom, targetOf, screenName, soundName, planName, modeText, sameMode, shortModes } from '../gamescreen.js';

export const openGameScreen = (id) => set({ manageId: id, overlay: 'gamescreen' });

const named = (x) => ({ id: x.id, name: x.name });

export function mountGameScreen(root) {
  const leave = () => set({ overlay: 'manage' });
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: leave }, ico('back'));
  const sub = h('p', { class: 'st-sub' });
  const list = h('div', { class: 'st-list', role: 'group' });
  root.append(back, h('h1', { class: 'st-title' }, t('gs.title')), sub, list);
  const rl = createRows(list), empty = emptyPage(root, list);

  let info = null, failed = false, seq = 0, busy = false;
  const shown = () => state.overlay === 'gamescreen';

  async function load() {
    const my = ++seq;
    let r = null;
    try { r = await api.displayInfo(state.manageId); } catch (e) { console.error(e); }
    if (my !== seq || !shown()) return;
    failed = !r; info = r;
    render();
  }

  /** `part`: what changes in the choice. False: the backend wants the new resolution to be seen first. */
  async function save(part, { id = state.manageId, i = info } = {}) {
    const next = { ...(i.pref || {}), ...part };
    const empty = !(next.hdr || next.mode || next.screen || next.sound || next.plan);
    try { await api.displaySetPref(id, empty ? null : next); }
    catch (e) {
      if (String(e) === 'untried') return false;
      console.error(e); toast(t('toast.saveFail')); return true;
    }
    toast(t(empty ? 'gs.off' : 'gs.saved'));
    if (shown() && state.manageId === id) await load();   // the backend adds which display a resolution is for
    return true;
  }

  async function chooseMode(m) {
    if (busy) return;
    busy = true;
    const of = { id: state.manageId, i: info };   // another game's screen may be open by the time the answer is there
    try { if (!(await save({ mode: m }, of))) await tryMode(m, of); } finally { busy = false; }
  }

  async function tryMode(m, of) {
    const s = targetOf(of.i, of.i.pref || {});
    if (!s) { toast(t('gs.e.gone')); return; }
    let secs;
    try { secs = await api.displayTry(s.id, m); }
    catch (e) { console.error(e); toast(t(['busy', 'streaming', 'gone'].includes(String(e)) ? 'gs.e.' + e : 'gs.e.failed')); return; }
    const kept = await ask(of.i, s, secs);
    let ok = false;
    try { ok = await api.displayTryEnd(kept); } catch (e) { console.error(e); }
    if (!ok) toast(t('gs.back'));
    else if (!(await save({ mode: m }, of))) toast(t('toast.saveFail'));
  }

  /** The focus is on "Go back", as in Windows: a press in the dark must not keep a picture nobody sees. */
  function ask(i, s, secs) {
    return new Promise((done) => {
      let yes = false;
      const late = setTimeout(closeMenu, secs * 1000);
      openMenu(null, [{ label: t('gs.revert'), run: () => {} }, { label: t('gs.keep'), run: () => { yes = true; } }], {
        title: i.screens.length > 1 ? t('gs.askOn', { d: screenName(i, s), n: secs }) : t('gs.ask', { n: secs }), full: true, byItself: true,
        onclose: () => { clearTimeout(late); setTimeout(() => done(yes)); },   // an item runs after the menu has closed
      });
    });
  }

  function modeMenu(all = false) {
    const p = info.pref || {}, s = targetOf(info, p), modes = s ? s.modes : [];
    const some = all ? modes : shortModes(modes, p.mode);
    const items = some.map((m, i) => ({ label: modeText(m), check: sameMode(p.mode, m), sep: i === 0 && !all, run: () => chooseMode(m) }));
    if (!all) items.unshift({ label: t('gs.asis'), check: !p.mode, run: () => save({ mode: null }) });
    if (some.length < modes.length) items.push({ label: t('gs.more'), check: false, sep: true, run: () => modeMenu(true) });
    openMenu(rl.el('mode'), items, { title: t('gs.mode'), align: 'right', index: Math.max(0, items.findIndex((x) => x.check)) });
  }

  /** A list of devices with "as it is" on top; one that is chosen and not connected stays in it. */
  function pick(key, title, none, all, cur, name, change) {
    const known = cur && !all.some((x) => x.id === cur.id) ? [...all, cur] : all;
    const items = [{ label: none, check: !cur, run: () => save(change(null)) },
      ...known.map((x, i) => ({ label: name(x), check: !!cur && x.id === cur.id, sep: i === 0, run: () => save(change(named(x))) }))];
    openMenu(rl.el(key), items, { title, align: 'right', index: Math.max(0, items.findIndex((x) => x.check)) });
  }

  function sameAs(from) {
    openMenu(rl.el('same'), from.map((x) => ({ label: x.title, desc: x.said, run: () => {
      const { hdr, mode, screen, sound, plan } = x.pref;
      rl.fi = 0;
      save({ hdr: !!hdr, mode: mode || null, screen: screen || null, sound: sound || null, plan: plan || null });
    } })), { title: t('gs.same'), align: 'right' });
  }

  /** Another display has other modes, and maybe no HDR. */
  function toScreen(to) {
    const p = info.pref || {}, s = targetOf(info, { screen: to });
    const same = (p.screen ? p.screen.id : null) === (to ? to.id : null);
    return same ? {} : { screen: to, mode: null, hdr: !!p.hdr && !!s && s.hdr != null };
  }

  function takeTip(tip) {
    rl.fi = 0;
    if (tip.kind === 'hdr') save({ hdr: true }); else chooseMode(tip.mode);
  }

  /** What the page says when there is nothing to list. */
  function nothing() {
    if (!info) return failed ? { title: t('gs.loadFail'), acts: [{ label: t('cat.retry'), run: () => { failed = false; render(); load(); } }] } : { title: t('store.loading'), wait: true };
    return sentence(info) || Object.values(choices(info)).some(Boolean) ? null : { title: t('gs.none'), hint: t('gs.noneHint'), acts: [{ label: t('md.rescan'), run: () => load().then(() => { if (shown() && !failed) toast(t('toast.upToDate')); }) }] };
  }

  function rows() {
    const p = info.pref || {}, has = choices(info), s = targetOf(info, p), said = sentence(info), tip = suggestion(info);
    const out = [{ key: 'now', kind: 'info', label: said ? t('gs.will', { s: said }) : t('gs.about') }];
    const away = [p.screen && !s && screenName(info, p.screen), p.sound && !info.outputs.some((o) => o.id === p.sound.id) && soundName(info, p.sound)].filter(Boolean);
    if (info.streaming) out.push({ key: 'stream', kind: 'info', quiet: true, label: t('gs.streaming') });
    if (away.length) out.push({ key: 'away', kind: 'info', quiet: true, label: t('gs.away', { n: [...new Set(away)].join(', ') }) });
    if (p.mode && p.modeOn && s && p.modeOn !== s.id) out.push({ key: 'other', kind: 'info', quiet: true, label: t('gs.otherScreen') });
    if (tip) {
      out.push({ key: 'tip', kind: 'action', label: tip.kind === 'hdr' ? t('gs.tip.hdr') : t('gs.tip.hz', { hz: tip.mode.hz }),
        desc: tip.kind === 'hdr' ? t('gs.tip.hdrHint') : t('gs.tip.hzHint', { hz: tip.mode.hz, now: tip.now }), run: () => takeTip(tip) });
    }
    if (has.screen) {
      out.push({ key: 'screen', kind: 'action', chev: true, label: t('gs.screen'), desc: t('gs.screenHint'), value: p.screen ? screenName(info, p.screen) : t('gs.screenMain'),
        run: () => pick('screen', t('gs.screen'), t('gs.screenMain'), info.screens, p.screen, (x) => screenName(info, x), toScreen) });
    }
    if (has.mode) {
      out.push({ key: 'mode', kind: 'action', chev: true, label: t('gs.mode'), desc: s ? t('gs.modeNow', { m: modeText(s.mode) }) : '', value: p.mode ? modeText(p.mode) : t('gs.asis'), run: () => modeMenu() });
    }
    if (has.hdr) out.push({ key: 'hdr', kind: 'toggle', label: t('gs.hdr'), desc: t(s && s.hdr ? 'gs.hdrOn' : 'gs.hdrHint'), on: !!p.hdr, run: () => save({ hdr: !p.hdr }) });
    if (has.sound) {
      out.push({ key: 'sound', kind: 'action', chev: true, label: t('gs.sound'), desc: t('gs.soundHint'), value: p.sound ? soundName(info, p.sound) : t('gs.asis'),
        run: () => pick('sound', t('gs.sound'), t('gs.asis'), info.outputs, p.sound, (x) => x.name, (x) => ({ sound: x })) });
    }
    if (has.plan) {
      out.push({ key: 'plan', kind: 'action', chev: true, label: t('gs.plan'), value: p.plan ? planName(p.plan) : t('gs.asis'),
        run: () => pick('plan', t('gs.plan'), t('gs.asis'), info.plans, p.plan, planName, (x) => ({ plan: x })) });
    }
    const from = takeFrom(info, (id) => (gameById(id) || {}).title);
    if (from.length) out.push({ key: 'same', kind: 'action', chev: true, label: t('gs.same'), desc: t('gs.sameHint'), run: () => sameAs(from) });
    if (said) out.push({ key: 'reset', kind: 'action', label: t('gs.reset'), run: () => { rl.fi = 0; save({ hdr: false, mode: null, screen: null, sound: null, plan: null }); } });
    return out;
  }

  function render(animate = false) {
    const g = gameById(state.manageId);
    if (!g) return;
    const cur = rl.current();
    sub.textContent = g.title;
    const none = nothing();
    empty.show(none);
    if (none) return;
    rl.render(rows(), { scope: g.id, animate });
    if (cur && rl.fi) rl.focusKey(cur.key);
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      root.hidden = !shown();
      if (shown() && gameById(state.manageId)) {
        info = null; failed = false; rl.fi = 0; rl.reset();
        render(true); load();
        requestAnimationFrame(() => root.classList.add('shown'));
      } else { root.classList.remove('shown'); seq++; }
    } else if (shown() && keys.has('libVer') && !gameById(state.manageId)) set({ overlay: null });
  });

  return {
    command(cmd) {
      if (empty.command(cmd) || rl.command(cmd)) return true;
      if (cmd === 'back' || cmd === 'settings') leave();
      return true;
    },
  };
}
