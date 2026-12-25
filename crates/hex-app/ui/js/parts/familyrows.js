// Settings > Profiles: the list, and one calm page for each profile (its PIN; for a child's: games, time, more time today).
import { t, locale, midSentence } from '../i18n.js';
import { api } from '../ipc.js';
import { state, set, isChild } from '../state.js';
import { clockText, fmtDur } from '../util.js';
import { openMenu } from './menu.js';
import { awayRows } from './rows.js';
import { askText } from './ask.js';
import { askPin, askNewPin } from './pinpad.js';
import { toast } from './toast.js';
import { asParent, askParent, becomeParent, forgotLink, loadFamily, moreTime, morning, profileName, switchProfile } from '../family.js';
import { openKidGames } from '../open.js';

const DAY = [null, 30, 60, 90, 120, 180, 240], EVENING = [null, 18, 19, 20, 21, 22, 23].map((x) => x && x * 60);
const RECENT = 14 * 86400;
const mins = (m) => fmtDur(m * 60);
const hour = (m) => clockText(new Date(2000, 0, 1, Math.floor(m / 60), m % 60));
/** Which days can be the free ones; bit 0 is Monday. */
const FREE = [0b1100000, 0b1110000, 0b0110000, 0b1000000];
const freeDays = (bits, weekday = 'long') => new Intl.ListFormat(locale(), { type: 'conjunction' }).format([0, 1, 2, 3, 4, 5, 6].filter((i) => bits >> i & 1).map((i) => new Date(2024, 0, 1 + i).toLocaleDateString(locale(), { weekday })));
/** The two limits: their choices, their words, and the field for free days. */
const LIMIT = { minutes: { values: DAY, text: mins, name: 'fam.day', hint: () => t('fam.dayEnd'), free: 'freeMinutes' }, until: { values: EVENING, text: hour, name: 'fam.until', hint: (set) => (set ? morning() : ''), free: 'freeUntil' } };
const day = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'long' });
const failed = (e) => { console.error(e); toast(/family:last/.test(String(e)) ? t('fam.last') : t('toast.saveFail'), 6000); };

/** `rl` = the settings row list; `show(page)` opens a settings page; `rerender()` redraws the open one; `confirm` = the yes / no menu of Settings. */
export function createFamilyPages({ rl, show, back, rerender, confirm }) {
  let list = [], cur = null, week = null;   // `week`: { id, got } of the child whose page is open

  async function load() {
    const [ps] = await Promise.all([api.profilesList(), loadFamily()]).catch((e) => { console.error(e); return [null]; });
    if (!ps) return false;
    list = ps;
    rerender();
    return true;
  }
  const at = () => list.find((p) => p.id === cur) || null;
  const fam = () => state.family || { pins: [], asks: [], children: {}, parent: false, mode: 'open' };
  const isKid = (id) => id in fam().children;
  const act = async (run, said = '') => {
    try { const f = await run(); if (!f) return false; set({ family: f }); if (said) toast(said); rerender(); return true; } catch (e) { failed(e); return false; }
  };
  const openPage = (id) => { cur = id; week = null; show('profile'); };
  /** Asked once for each visit of a child's page, as soon as the parent is known. */
  function askWeek(id) {
    if (week && week.id === id) return;
    const mine = week = { id, got: null };
    api.familyWeek(id).then((w) => { mine.got = w; if (week === mine) rerender(); }, (e) => { console.error(e); });
  }

  // ---- the PIN of this profile, or of a child's

  const setPin = async (p) => {
    const f = fam(), mine = p.id === f.profile, has = f.pins.includes(p.id);
    let old = null;
    if (mine && has) { old = await askPin({ title: t('pin.old'), links: forgotLink(), run: async (pin) => { await api.familyPinSet(p.id, pin, pin); return pin; } }); if (!old) return; }   // the same PIN again: only a right one is taken
    const next = await askNewPin();
    if (next) act(() => (mine ? api.familyPinSet(p.id, old, next) : asParent(() => api.familyPinSet(p.id, null, next))), t('fam.saved'));
  };
  const dropPin = (p) => (p.id === fam().profile
    ? askPin({ title: t('pin.old'), links: forgotLink(), run: (pin) => api.familyPinSet(p.id, pin, null) }).then((f) => { if (f) { set({ family: f }); toast(t('fam.removed')); rerender(); } })
    : act(() => asParent(() => api.familyPinSet(p.id, null, null)), t('fam.removed')));
  const pinRow = (p, label, desc) => {
    const has = fam().pins.includes(p.id);
    return { key: 'pin', kind: 'action', chev: true, label, desc, value: t(has ? 'fam.on' : 'fam.off'),
      run: () => (has ? openMenu(rl.el('pin'), [{ label: t('fam.change'), run: () => setPin(p) }, { label: t('fam.remove'), run: () => dropPin(p) }], { title: label, align: 'right' }) : setPin(p)) };
  };
  /** Turning a question off needs the PIN, turning it on does not. */
  const flip = (patch) => {
    const f = fam(), next = { enter: f.enter, hidden: f.hidden, ...patch };
    const call = (pin) => api.familyPinAsks(next.enter, next.hidden, pin);
    if ((f.enter && !next.enter) || (f.hidden && !next.hidden)) askPin({ title: t('pin.old'), links: forgotLink(), run: call }).then((x) => { if (x) { set({ family: x }); rerender(); } });
    else act(() => call(null));
  };

  // ---- profiles

  /** The row says itself that Hex restarts, so nothing is asked again. In a child's list of profiles nothing says it: there `switchTo` asks. */
  const switchRow = (p) => ({ key: 'switch', kind: 'action', label: t('prof.switch'), desc: t('pin.switchHint'), run: () => switchProfile(p, (go) => go()) });
  const switchTo = (p, key) => switchProfile(p, (go) => confirm(rl.el(key), t('prof.switchAsk', { name: profileName(p) }), t('prof.switchDo'), go));
  const deleteRow = (p) => ({ key: 'delete', label: t('prof.deleteIt', { name: profileName(p) }), run: () => confirm(rl.el('delete'), t('prof.deleteAsk', { name: profileName(p) }), t('prof.deleteDo'), async () => {
    try {
      const l = await asOwner(p, (pin) => api.profileDelete(p.id, pin));
      if (!l) return;
      list = l; await loadFamily(); back();
    } catch (e) { failed(e); }
  }) });

  const taken = (name, but = null) => list.some((p) => p.id !== but && profileName(p).toLowerCase() === name.toLowerCase());
  /** What only the grown-up owner of this profile, or a parent for a child's, may do: the PIN is asked when there is one. */
  const asOwner = (p, call) => (!p.active && !isKid(p.id) && fam().pins.includes(p.id) ? askPin({ title: t('pin.enter', { name: profileName(p) }), run: call }) : asParent(() => call(null)));
  const nameRow = (p) => ({ key: 'name', kind: 'action', chev: true, label: t('prof.placeholder'), value: profileName(p), run: async () => {
    const main = p.id === 'default';   // without a name of its own it is "Main" again
    const name = await askText({ title: t('prof.placeholder'), placeholder: main ? t('prof.main') : t('prof.placeholder'), okLabel: t('lo.save'), maxLength: 30, value: p.name, empty: main });
    if (name == null || name === p.name) return;
    if (name && taken(name, p.id)) { toast(t('prof.exists')); return; }
    try { const l = await asOwner(p, (pin) => api.profileRename(p.id, name, pin)); if (l) { list = l; rerender(); } } catch (e) { failed(e); }
  } });

  async function add(child) {
    const name = await askText({ title: t(child ? 'fam.nameTitle' : 'prof.addTitle'), hint: t('prof.addHint'), placeholder: t('prof.placeholder'), okLabel: t('prof.create'), maxLength: 30 });
    if (!name) return;
    if (taken(name)) { toast(t('prof.exists')); return; }
    try { if (child && !(await becomeParent())) return; } catch (e) { failed(e); return; }   // the PIN last: whoever leaves before the end leaves nothing behind
    const before = new Set(list.map((p) => p.id));
    try {
      if (child) { const f = await asParent(() => api.familyChildNew(name)); if (!f) return; set({ family: f }); list = await api.profilesList(); } else { list = await api.profileCreate(name); await loadFamily(); }
    } catch (e) { console.error(e); toast(/exists/.test(String(e)) ? t('prof.exists') : t('toast.saveFail')); return; }
    toast(t(child ? 'fam.created' : 'prof.created'));
    const made = list.find((p) => !before.has(p.id));
    if (child && made) { openPage(made.id); rl.focusKey('games'); } else rerender();
  }

  // ---- a child's page

  const setRules = (p, patch) => act(() => asParent(() => api.familyChildSet(p.id, { ...fam().children[p.id].rules, ...patch })));
  /** One limit. The last choice of its menu leads to the same limit on free days, and that one's last to which days these are. */
  function limitRow(p, key) {
    const { values, text, name, hint, free } = LIMIT[key], r = fam().children[p.id].rules, now = r[key];
    const own = r[free] == null || (r[free] || null) === now ? null : r[free];   // the same on free days is no difference
    const say = (v) => (v ? text(v) : t('fam.noLimit'));
    const menu = (title, list, index) => openMenu(rl.el(key), list, { title, align: 'right', index: Math.max(0, index) });
    const pickDays = () => menu(t('fam.freeDays'), FREE.map((b) => ({ label: freeDays(b), check: b === r.freeDays, run: () => setRules(p, { freeDays: b }) })), FREE.indexOf(r.freeDays));
    const pickFree = () => menu(t(name + 'Free'), [{ label: t('fam.freeSame'), check: own == null, run: () => setRules(p, { [free]: null }) },
      ...values.map((v) => ({ label: say(v), check: own === (v || 0), run: () => setRules(p, { [free]: v || 0 }) })),
      { label: t('fam.freeWhich', { d: freeDays(r.freeDays, 'short') }) + '…', sep: true, run: pickDays }], own == null ? 0 : 1 + values.indexOf(own || null));
    return { key, kind: 'action', chev: true, label: t(name), desc: hint(!!(now || own)), value: own == null ? say(now) : t('fam.freeBoth', { a: say(now), b: midSentence(say(own)) }),
      run: () => menu(t(name), [...values.map((v) => ({ label: say(v), check: v === now, run: () => setRules(p, { [key]: v }) })),
        { label: (own == null ? t('fam.freeOther') : t('fam.freeIs', { v: midSentence(say(own)) })) + '…', sep: true, run: pickFree }], values.indexOf(now)) };
  }
  const usedText = (k) => (k.left == null ? t('fam.played', { u: mins(k.used) }) : k.left ? t('fam.playedLeft', { u: mins(k.used), l: mins(k.left) }) : t('fam.over', { u: mins(k.used) }));
  /** How many tiles of this library the rules allow (every copy is listed in them), and the ones this library does not know. */
  const gamesCount = (r) => { const own = new Set(r.games), mine = state.games.filter((g) => own.has(g.id) || (g.copies || []).some((c) => own.has(c.id))); return mine.length; };

  function kidRows(p) {
    const f = fam(), k = f.children[p.id], r = k && k.rules, now = Date.now() / 1000;
    if (!k) return [{ key: 'rules', kind: 'action', locked: true, label: t('fam.rules'), desc: t('fam.rulesHint'), run: async () => { try { if (await becomeParent()) { rerender(); rl.focusKey('games'); } } catch (e) { failed(e); } } }, switchRow(p), { key: 'intro', kind: 'info', quiet: true, label: t('fam.intro') }];
    const n = gamesCount(r);
    askWeek(p.id);
    // what happened with the clock or without Hex: the latest of it, one line, while it is news
    const fresh = (at) => (at && now - at < RECENT ? at : 0);
    const news = k.ahead ? t('fam.ahead', { d: day(k.ahead) }) : ([[fresh(k.backAt), 'fam.back'], [fresh(k.cutAt), 'fam.cut'], [fresh(k.lateAt), 'fam.late'], [fresh(k.zoneAt), 'fam.zone']]
      .filter(([at]) => at).sort((a, b) => b[0] - a[0]).map(([at, key]) => t(key, { d: day(at), n: k.late }))[0] || '');
    const w = week.got, played = [k.left == null && k.used ? usedText(k) : '', !w ? '' : w.minutes ? t('fam.week', { w: mins(w.minutes) }) : t('fam.weekNone'), w ? w.games.join(', ') + (w.more ? ', …' : '') : ''].filter(Boolean).join('  ·  ');
    return [
      { key: 'games', kind: 'nav', label: t('fam.games'), value: n ? String(n) : t('fam.gamesNone'), run: () => openKidGames({ profile: p.id, name: profileName(p), rules: r }) },
      limitRow(p, 'minutes'),
      limitRow(p, 'until'),
      ...(k.left != null ? [{ key: 'today', kind: 'action', chev: true, label: t('fam.today'), desc: usedText(k), run: () => moreTime(rl.el('today'), rerender, p.id) }] : []),
      pinRow(p, t('fam.childPin'), t('fam.childPinHint')),
      nameRow(p),
      switchRow(p),
      ...(played || news ? [{ key: 'h-report', kind: 'head', label: t('fam.report') }] : []),
      ...(played ? [{ key: 'week', kind: 'info', label: played }] : []),
      ...(news ? [{ key: 'news', kind: 'info', quiet: true, label: news }] : []),
      ...awayRows([{ key: 'end', label: t('fam.endIt', { name: profileName(p) }), desc: t('fam.endHint'), run: () => confirm(rl.el('end'), t('fam.endAsk', { name: profileName(p) }), t('fam.endDo'), async () => { if (await act(() => asParent(() => api.familyChildEnd(p.id)), t('fam.ended'))) rl.focusKey('switch'); }) },   // the page is an ordinary profile's now, and its last row deletes
        deleteRow(p)]),
    ];
  }

  /** The profile that is open now. */
  function ownRows(p) {
    const f = fam(), has = f.pins.includes(p.id);
    const lock = f.canLock ? [{ key: 'lock', kind: 'action', label: t('fam.lock'), run: () => api.familyLock().catch(failed) }] : [];
    if (isChild()) {
      const k = f.children[p.id], limited = !!k && k.left != null;
      return [{ key: 'used', kind: 'info', label: k ? usedText(k) : '' }, ...(limited ? [{ key: 'today', kind: 'action', chev: true, label: t('fam.moreAsk'), desc: t('fam.moreHint'), run: () => askParent(rl.el('today'), rerender) }] : []), ...lock,
        ...(limited ? [{ key: 'calm', kind: 'info', quiet: true, label: t('fam.calm') }] : [])];
    }
    return [
      pinRow(p, t('fam.pin'), t('fam.pinHint')),
      ...(has ? [{ key: 'enter', kind: 'toggle', label: t('fam.enter'), desc: t('fam.enterHint'), on: f.enter, run: () => flip({ enter: !f.enter }) },
        { key: 'hidden', kind: 'toggle', label: t('fam.hidden'), desc: t('fam.hiddenHint'), on: f.hidden, run: () => flip({ hidden: !f.hidden }) }] : []),
      nameRow(p),
      ...lock,
      { key: 'honest', kind: 'info', quiet: true, label: t('pin.honest') },
    ];
  }

  const plainRows = (p) => [
    switchRow(p),
    nameRow(p),
    ...(p.id === 'default' ? [] : [{ key: 'make', kind: 'action', label: t('fam.make'), desc: t('fam.makeHint'), run: () => confirm(rl.el('make'), t('fam.makeAsk', { name: profileName(p) }), t('fam.makeDo'), async () => {
      try { if (await becomeParent()) { if (await act(() => asParent(() => api.familyChildSet(p.id, { games: [] })))) { await load(); rl.focusKey('games'); } } } catch (e) { failed(e); }
    }) }, ...awayRows([deleteRow(p)])]),
  ];

  return {
    load,
    loaded: () => list.length > 0,
    name: () => { const p = list.find((x) => x.active); return p && list.length > 1 ? profileName(p) : ''; },
    title: () => profileName(at()),
    gone: () => !at(),
    pages: {
      profiles: () => {
        const f = fam(), notes = [], child = isChild();
        if (f.broken) notes.push({ key: 'broken', kind: 'info', label: t('fam.broken', { dir: f.folder }) });
        if (f.resetAt && !child) notes.push({ key: 'reset', kind: 'info', label: t('fam.reset', { d: day(f.resetAt) }) });
        const rows = [...(child ? [] : [{ key: 'intro', kind: 'info', label: t('prof.intro') }]), ...notes];
        const me = f.children[f.profile], bare = child && !f.canLock && !(me && me.left != null);   // no limit and no lock: a page of its own would hold nothing to press
        for (const p of child ? [...list].sort((a, b) => b.active - a.active) : list) {   // a child begins at its own page
          const only = bare && p.active, facts = [p.active && t('prof.current'), only && me ? usedText(me) : isKid(p.id) && t('fam.d.child'), !child && f.children[p.id] && usedText(f.children[p.id]), !child && !isKid(p.id) && f.pins.includes(p.id) && t('fam.d.pin')].filter(Boolean).join('  ·  ');
          const other = child && !p.active;   // no page of theirs opens here, only the way over
          rows.push({ key: 'pf-' + p.id, kind: only ? 'item' : other ? 'action' : 'nav', locked: other && f.asks.includes(p.id), label: profileName(p), desc: facts, run: only ? null : () => (other ? switchTo(p, 'pf-' + p.id) : openPage(p.id)) });
        }
        if (list.length < 8 && !child) rows.push({ key: 'add', kind: 'action', chev: true, label: t('prof.add'), run: () => add(false) }, { key: 'addchild', kind: 'action', chev: true, label: t('fam.add.kid'), desc: t('fam.add.kidHint'), run: () => add(true) });
        return rows;
      },
      profile: () => { const p = at(); return !p ? [] : p.active ? ownRows(p) : isKid(p.id) ? kidRows(p) : plainRows(p); },
    },
  };
}
