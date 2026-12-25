// PINs and child profiles: what the page does about them. Every rule is kept by the backend (src/family/mod.rs); here is only what to ask and to hide.
import { api, onBackendEvent } from './ipc.js';
import { state, set, subscribe, setLibrary, isChild, feature } from './state.js';
import { t, lang } from './i18n.js';
import { toast } from './parts/toast.js';
import { askPin, askNewPin, pinInfo, pinBehind, isPinOpen } from './parts/pinpad.js';
import { openMenu, closeMenu } from './parts/menu.js';
import { askChoice } from './parts/ask.js';
import { fmtDur, clockText } from './util.js';

const why = (e) => (/family:(\w+)/.exec(String((e && e.message) || e)) || [])[1] || '';
export const profileName = (p) => (p && p.name) || t('prof.main');

export async function loadFamily() {
  try { set({ family: await api.familyState() }); return true; } catch (e) { console.error(e); return false; }
}

/** How to go on without the PIN, under the pads of a grown-up's own profile. A child reads it only on the lock screen, as everybody does. */
export const forgotLink = () => (isChild() ? [] : [{ label: t('pin.forgot'), run: forgot }]);
const howToReset = () => t('pin.forgotText', { dir: state.family.folder });
const forgot = () => pinInfo(t('pin.forgotTitle'), howToReset());

/** Runs what only a parent may do; asks for the PIN when the backend wants it. Answers null when the user left. */
export async function asParent(run) {
  try { return await run(); } catch (e) { if (why(e) !== 'pin') throw e; }
  const ok = await askPin({ title: t('pin.parent'), hint: t('pin.parentHint'), links: forgotLink(), run: (pin) => api.familyParent(pin) });
  if (!ok) return null;
  set({ family: ok });
  return run();
}

/** A parent's rights before the first child profile: the PIN is chosen on the way. */
export async function becomeParent() {
  const f = state.family;
  if (f.parent) return true;
  const kids = Object.keys(f.children);
  if (!f.pins.some((id) => !kids.includes(id))) {
    const pin = await askNewPin({ title: t('fam.first'), hint: t('fam.firstHint') });
    if (!pin) return false;
    await api.familyPinSet(f.profile, null, pin);
    set({ family: await api.familyParent(pin) });
    return true;
  }
  const ok = await askPin({ title: t('pin.parent'), hint: t('pin.parentHint'), links: forgotLink(), run: (pin) => api.familyParent(pin) });
  if (ok) set({ family: ok });
  return !!ok;
}

/** Opens another profile; Hex restarts. `ask` shows the question for a profile without a PIN. */
export function switchProfile(p, ask) {
  const go = (pin) => api.profileSwitch(p.id, pin);
  if (!state.family || !state.family.asks.includes(p.id)) { ask(() => go(null).catch((e) => { console.error(e); toast(t('toast.saveFail')); })); return; }
  const own = state.family.pins.includes(p.id);
  askPin({ title: own ? t('pin.enter', { name: profileName(p) }) : t('pin.parent'), hint: t('pin.switchHint'), run: go });
}

/** No games are chosen for this child: the same words and the one way on wherever the games would stand. Choosing them needs a grown-up's profile. */
export const childEmpty = () => ({ title: t('fam.empty'), hint: t('fam.emptyHint'), acts: [{ label: t('fam.emptyGo'), run: toGrownUp }] });
export const childHasNone = () => isChild() && !state.games.length;
async function toGrownUp() {
  const pressedAt = performance.now(), kids = Object.keys(state.family.children), at = document.activeElement && document.activeElement.closest('.empty-btn');
  const list = (await api.profilesList().catch((e) => { console.error(e); return []; })).filter((p) => !kids.includes(p.id));
  const go = (p) => switchProfile(p, (restart) => restart());
  if (list.length === 1) go(list[0]);
  else openMenu(at, list.map((p) => ({ label: profileName(p), run: () => go(p) })), { title: at ? '' : t('fam.emptyGo'), pressedAt });   // the button above it says what the names are for
}

/** Runs `run(pin)` for a backup; one of a profile with a PIN asks for it first. Null: the user left. */
export async function withBackupPin(run) {
  let id;
  try { return await run(null); } catch (e) { id = (/family:pin:(\w+)/.exec(String((e && e.message) || e)) || [])[1]; if (!id) throw e; }
  const p = (await api.profilesList().catch(() => [])).find((x) => x.id === id);
  const r = await askPin({ title: t('pin.enter', { name: profileName(p) }), hint: t('bk.pinHint'),
    run: async (pin) => { try { return { ok: await run(pin) }; } catch (e) { if (why(e)) throw e; return { e }; } } });
  if (r && r.e) throw r.e;
  return r ? r.ok : null;
}

// ---- one game for a child, from the game itself ("Manage game", "More...")

/** Without a child profile there is nothing of it. What is allowed is known only after the PIN. */
export const canAllowKid = (g) => { const f = state.family; return !!f && !isChild() && !f.broken && Object.keys(f.children).length > 0 && !!g.installed && !g.hidden && !g.addon; };

/** The children by name, ticked where the game is allowed; a press allows it or takes it back. `anchor()`: the row it hangs on. */
export async function allowForChild(g, anchor) {
  const failed = (e) => { console.error(e); toast(t('toast.saveFail')); };
  const ids = [...new Set([g.id, ...(g.copies || []).map((c) => c.id)])];
  const has = (p) => ids.some((id) => state.family.children[p.id].rules.games.includes(id));
  async function allow(p, on) {
    try {
      const f = await asParent(async () => {
        const r = (state.family.children[p.id] || {}).rules;
        if (!r) throw new Error('family:pin');   // the parent's time ran out while the menu stood open: the PIN brings the rules back
        const rest = r.games.filter((id) => !ids.includes(id));   // the backend takes any one copy for all of them
        return api.familyChildSet(p.id, { ...r, games: on ? [...rest, ...ids] : rest });
      });
      if (f) { set({ family: f }); toast(t(on ? 'fam.kidYes' : 'fam.kidNo', { name: profileName(p) })); }
    } catch (e) { failed(e); }
  }
  try {
    if (!await loadFamily()) { toast(t('toast.saveFail')); return; }
    const byItself = !state.family.parent;   // after the PIN the last press was meant for its keys
    if (!await becomeParent()) return;
    const kids = state.family.children, list = (await api.profilesList()).filter((p) => kids[p.id] && kids[p.id].rules);
    if (list.length) openMenu(anchor(), list.map((p) => { const on = has(p); return { label: profileName(p), check: on, run: () => allow(p, !on) }; }), { title: t('fam.allowWho'), align: 'right', index: 0, byItself });
  } catch (e) { failed(e); }
}

// ---- hidden games

export const hiddenLocked = () => !!state.family && state.family.hiddenLocked;
/** Some games are hidden and wait for the PIN. */
export const hiddenWaiting = () => hiddenLocked() && state.family.hasHidden;

export async function openHidden() {
  if (!hiddenLocked()) return true;
  const ok = await askPin({ title: t('pin.hidden'), links: forgotLink(), run: (pin) => api.familyHidden(true, pin) });
  if (!ok) return false;
  setLibrary(await api.getLibrary());
  set({ family: ok });
  return true;
}

// ---- a child's time

/** May a game start? Says why not, with the way to more time. The backend checks again. */
export async function timeLeft(again, pressedAt = null) {
  await loadFamily();
  const f = state.family, me = f && f.children[f.profile];
  if (!me || me.left !== 0) return true;
  refused('family:' + me.why, again, null, pressedAt);
  return false;
}

/** A refused start in words, with the way to a parent. True when the error was one of these. `game`: the id that was to start. `pressedAt`: see openMenu; none: nobody pressed here (a shortcut). */
export function refused(e, again = null, game = null, pressedAt = null) {
  const k = why(e);
  if (k === 'day' || k === 'evening' || (k === 'game' && game)) {
    closeMenu();
    askChoice({ title: t('fam.no.' + k), buttons: [[t('fam.ask'), true]], byItself: pressedAt == null, pressedAt, hint: k === 'evening' ? morning() : '' }).then((yes) => { if (yes) askParent(null, again, k === 'game' ? game : null); });
    return true;
  }
  if (!['game', 'child', 'locked'].includes(k)) return false;
  toast(t(k === 'game' ? 'fam.no.game' : 'fam.no.child'));
  return true;
}

/** An evening that is over lasts until six (MORNING in src/family/clock.rs). */
export const morning = () => t('fam.morning', { h: clockText(new Date(2000, 0, 1, 6)) });

let asked = null;   // the question that waits on a parent's phone

/** A child asks for more time, or for a game: on a parent's phone if one may answer, else with the PIN here. */
export async function askParent(anchor, again = null, game = null) {
  const here = () => (game ? allowHere(game, again) : moreTime(anchor && anchor.isConnected ? anchor : null, again));
  const pressedAt = performance.now();
  let waits;
  try { waits = await api.familyAsk(game, lang()); } catch (e) { console.error(e); toast(t(game ? 'fam.no.game' : 'toast.saveFail')); return; }
  if (!waits) { here(); return; }
  const mine = asked = { again, game };
  openMenu(null, [{ label: t('ask.cancel'), run: () => {} }, { label: t('fam.pinHere'), run: here }], { title: t('fam.asked'), full: true, index: 1, pressedAt,
    onclose: () => { if (asked === mine) { asked = null; api.familyAskEnd().catch((e) => console.error(e)); } } });
}

async function answered({ a }) {
  const q = asked;
  asked = null;
  if (q) closeMenu();
  if (a === null || a === 'no') { if (q) toast(t(a ? 'fam.saidNo' : 'fam.noAnswer')); return; }
  await loadFamily();
  toast(a === 'game' ? t('fam.allowed') : t('fam.given', { m: a }));
  if (a === 'game') await reload();
  if (q && q.again) q.again();
}
const reload = async () => setLibrary(await api.getLibrary());

async function allowHere(game, again) {
  try {
    const ok = await askPin({ title: t('pin.parent'), hint: t('fam.allowHint'), run: (pin) => api.familyAllow(game, pin) });
    if (!ok) return;
    set({ family: ok });
    toast(t('fam.allowed'));
    await reload();
    if (again) again();
  } catch (e) { console.error(e); toast(t('toast.saveFail')); }
}

/** 15 or 30 minutes more. `profile`: from a parent's page; null: in the child's own profile, with the PIN. */
export function moreTime(anchor, again = null, profile = null) {
  const give = async (m) => {
    try {
      const ok = profile ? await asParent(() => api.familyMore(m, profile, null)) : await askPin({ title: t('pin.parent'), hint: t('fam.more.' + m), run: (pin) => api.familyMore(m, null, pin) });
      if (!ok) return;
      set({ family: ok });
      toast(t('fam.given', { m }));
      if (again) again();
    } catch (e) { console.error(e); toast(t('toast.saveFail')); }
  };
  openMenu(anchor, [15, 30].map((m) => ({ label: fmtDur(m * 60), run: () => give(m) })), { title: t('fam.more'), align: 'right' });
}

// ---- the lock screen, before anything of the profile is read

export async function showLock() {
  const f = state.family, list = await api.profilesList().catch(() => []);
  const me = list.find((p) => p.id === f.profile), others = list.filter((p) => p.id !== f.profile);
  const over = (list, o) => { openMenu(null, list, { ...o, onclose: () => pinBehind(false) }); pinBehind(true); };
  const pick = (from = others) => over(from.map((p) => ({ label: profileName(p), run: () => leave(p) })), { title: t('pin.other') });
  const exit = () => over([{ label: t('ask.cancel'), run: () => {} }, ...(feature('windowed') ? [{ label: t('exit.minimize'), run: () => api.windowMinimize().catch(() => {}) }] : []), { label: t('exit.close'), run: () => api.quitApp().catch(() => {}) }], { title: t('exit.title'), index: 1 });
  const other = (from) => ({ label: t('pin.other') + '…', run: () => pick(from) });
  const show = () => askPin({ lock: true, back: exit, wait: f.wait, note: f.broken ? t('pin.broken') : '',
    title: f.pins.includes(f.profile) ? t('pin.enter', { name: profileName(me) }) : t('pin.parent'), run: (pin) => api.familyUnlock(pin),
    links: [...(others.length ? [other()] : []), { label: t('pin.forgot'), run: forgot }] }).then((ok) => { if (ok) location.reload(); });
  /** The other profile may ask as well: its pad takes the place of this one, and Back returns here. */
  const leave = (p) => {
    if (!f.asks.includes(p.id)) { api.profileSwitch(p.id, null).catch((e) => { console.error(e); toast(t('toast.saveFail')); }); return; }
    const own = f.pins.includes(p.id);
    askPin({ title: own ? t('pin.enter', { name: profileName(p) }) : t('pin.parent'), hint: t('pin.switchHint'), run: (pin) => api.profileSwitch(p.id, pin) }).then((ok) => { if (ok == null) show(); });
  };
  // the file with the PINs itself is damaged: no PIN is right. A profile that does not ask is a way on, else the first step of the text
  if (f.broken && !f.pins.length) {
    const free = others.filter((p) => !f.asks.includes(p.id));
    askPin({ lock: true, back: exit, title: t('pin.broken'), info: { text: howToReset(), btn: free.length ? other(free) : { label: t('exit.quit'), run: () => api.quitApp().catch(() => {}) } } });
    return;
  }
  show();
}

// ---- wiring

export function bindFamily() {
  onBackendEvent('family-lock', () => location.reload());
  onBackendEvent('family-changed', loadFamily);
  onBackendEvent('family-answer', answered);
  subscribe((keys) => {
    // hidden games are put away when the library is left
    if (keys.has('screen') && ['home', 'store'].includes(state.screen) && !Object.keys(state.running).length && state.family && state.family.hidden && !state.family.hiddenLocked) api.familyHidden(false, null).then((f) => set({ family: f })).catch((e) => console.error(e));
    // a parent's page closes with the settings
    if (keys.has('overlay') && !state.overlay && state.family && state.family.parent) { api.familyParentEnd().catch(() => {}); set({ family: { ...state.family, parent: false } }); }
  });
  // put away with the window: the page is blank until the backend has said whether the PIN is needed again
  document.addEventListener('visibilitychange', async () => {
    const app = document.getElementById('app');
    if (!state.family || !state.family.canLock) return;
    if (document.hidden) { if (!Object.keys(state.running).length) app.classList.add('shut'); return; }
    if (!app.classList.contains('shut')) return;
    await loadFamily();
    if (state.family.mode === 'locked') location.reload(); else app.classList.remove('shut');
  });
}

export { isChild, isPinOpen };
