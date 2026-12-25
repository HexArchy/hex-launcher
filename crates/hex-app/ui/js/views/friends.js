// Friends panel (PS5 Game Base style): a right-side panel with one merged list (in game, online, offline collapsed).
// A friend opens a page (parts/friendpages.js): write, invite, join. A chat opens in the platform's own client.
// Refreshes on open and every 2.5 minutes while open.
import { h, ico, enter } from '../dom.js';
import { api, imgUrl, onFriendsChanged } from '../ipc.js';
import { state, set, settingsFrom, subscribe, takeOverlayAt } from '../state.js';
import { t, locale, midSentence } from '../i18n.js';
import { fmtLastPlayed, normalize } from '../util.js';
import { askText } from '../parts/ask.js';
import { toast } from '../parts/toast.js';
import { say } from '../parts/a11y.js';
import { emptyState } from '../parts/empty.js';
import { openMenu } from '../parts/menu.js';
import { launcherMark } from '../parts/launchermark.js';
import { makeFriendPages } from '../parts/friendpages.js';
import { gameArtSources, platformName, loadFriendsCfg, switchFriends } from '../friends.js';
import { setSocial } from '../social.js';
import { reveal } from '../nav.js';

const EVERY = 150000;
const MANY = 15;   // more people than this and the menu offers to find one
const LINE = { network: 'fr.line.network', rate: 'fr.line.rate', error: 'fr.line.error', 'xbox-no-account': 'fr.line.noAccount', 'xbox-child': 'fr.line.child', 'xbox-denied': 'fr.line.denied', 'key-private': 'fr.line.keyPrivate' };

export function mountFriends(root) {
  const scrim = h('div', { class: 'fr-scrim', onclick: () => close() });
  const title = h('h1', { class: 'fr-title' }, t('fr.title'));
  const sub = h('p', { class: 'fr-sub' });
  const more = h('button', { class: 'fr-more fr-menu ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => moreMenu() }, ico('dots'));
  const face = h('span', { class: 'fr-face', hidden: true });
  const head = h('div', { class: 'fr-head' }, face, h('div', { class: 'fr-ht' }, title, sub), more);
  const lines = h('div', { class: 'fr-lines' });
  const list = h('div', { class: 'fr-scroll', role: 'list' });
  list.addEventListener('scroll', () => list.classList.toggle('scrolled', list.scrollTop > 0), { passive: true });
  const backBtn = h('button', { class: 'fr-more fr-back ringable', type: 'button', hidden: true, 'aria-label': t('hint.back'), onclick: () => back() }, ico('back'));
  head.prepend(backBtn);
  const panel = h('aside', { class: 'fr-panel', role: 'dialog', 'aria-label': t('fr.title') }, head, lines, list);
  root.append(scrim, panel);

  let query = '';   // a name looked for: the list is flat and holds only who fits
  let data = null, loading = false, failed = false, offOpen = false, fi = -1, timer = 0, ticket = 0;
  let rows = [];   // focusable: [{ el, run, key, person }]; the "…" button comes first where there is one. Nothing while something loads: a second press must not hit what stood there before
  const MORE = () => ({ el: more, key: 'more', run: () => moreMenu() });

  let stack = [], who = null;   // the open pages of one friend: [{ kind, at, fi, top }], and the friend's key
  let straight = false;   // opened on this friend, not by way of the list: Back closes the panel
  const pages = makeFriendPages({
    row: pageRow, field, note: (s, big) => h('p', { class: 'fr-note' + (big ? ' big' : '') }, s), empty, head: (a, b) => h('div', { class: 'fr-msg fr-verdict' }, h('p', { class: 'fr-mh' }, a), b ? h('p', { class: 'fr-mt' }, b) : null),
    sec: (s) => h('h2', { class: 'fr-h' }, s), go, back, menu: (items, title) => openHere(items, title), redraw: () => { if (stack.length) render(); }, reload: () => load(false), open, friend, people: () => people(), straight: () => straight,
    social: () => !!(data && data.social), muted: () => (data && data.muted) || [],
  });
  function go(kind) {
    const here = { at: rows[fi] && rows[fi].key, fi, top: list.scrollTop };
    if (stack.length) Object.assign(stack[stack.length - 1], here);
    else listAt = here;
    stack.push({ kind }); fi = -1; fresh = true;
    render();
  }
  /** One step back. `from`: only when that page is still open (something was waited for); says whether it was. */
  function back(from = null) {
    if (from && !(stack.length && stack[stack.length - 1].kind === from)) return false;
    if (!stack.length) { if (query) look(''); else close(); return true; }
    if (straight && stack.length === 1) { close(); return true; }
    stack.pop();
    const to = stack.length ? stack[stack.length - 1] : listAt;
    if (!stack.length) { who = null; pages.forget(); }
    render();
    const same = to.at ? rows.findIndex((r) => r.key === to.at) : -1;   // the page may have other rows by now
    fi = same >= 0 ? same : Math.max(first(), Math.min(to.fi || 0, rows.length - 1)); list.scrollTop = to.top || 0; paint();
    return true;
  }
  let listAt = {}, fresh = false;
  /** Where the focus starts: on the first friend or the one button, not on the menu above or a sign-in that ran out. */
  const first = () => { const i = rows.findIndex((r) => r.key !== 'more' && r.key !== 'again'); return i >= 0 ? i : rows.length - 1; };
  /** Without a network nobody knows who is online or plays: only the names are left, in one list. */
  const people = () => (!data ? [] : !state.offline ? data.people : data.people.map((p) => ({ ...p, state: '', game: null, gamePlatform: null, join: null })).sort((a, b) => a.name.localeCompare(b.name, locale(), { sensitivity: 'base' })));
  const person = () => (data ? people().find((x) => x.key === who) || people().find((x) => x.accounts.some((a) => a.platform + ':' + a.id === who)) : null);   // `who` is the key of one account: after a merge the person may have another
  function openPerson(p, direct = false) { who = p.key; straight = direct; go('person'); }

  const close = () => { const back = state.friendsFrom; state.friendsFrom = null; set(back ? { overlay: back, settingsPage: 'friends-list', overlayAt: state.friendsAt } : { overlay: null, overlayAt: null }); };
  // pictures shown once already: a rebuilt row shows them at once, without the fade
  const seenAv = new Set();
  const artPick = new Map();   // game title -> the art source that loaded last time (the fallback chain is not walked again)
  let sig = '', note = '';   // `note`: how the refresh somebody asked for goes

  const saySub = (s) => { note = s; if (!stack.length) sub.textContent = topLine(); };
  /** Asked for by hand: says that it works, and whether it did. */
  async function refreshNow() {
    if (!data || !data.enabled) { untouched = true; return load(true); }
    if (note === t('fr.refreshing')) return;
    if (!data.people.length) { untouched = true; data = null; return load(true); }   // the word for loading takes the place of the button
    saySub(t('fr.refreshing')); say(note);
    const ok = await load(true);
    saySub(ok || state.offline ? '' : t('fr.refreshFail'));   // without a network the line says so already
    if (note) say(note);
  }

  /** False when the list could not be read. */
  async function load(refresh) {
    const my = ++ticket;
    loading = !data;
    if (loading) render();
    try {
      const v = await api.friendsGet(refresh);
      if (my !== ticket) return true;
      const s = JSON.stringify(v, (k, x) => (k === 'updatedAt' ? undefined : x));   // every refresh stamps a new time: not a change
      const same = s === sig && !loading && !failed;
      data = v; failed = false; sig = s;
      if (note === t('fr.refreshFail')) note = '';   // the timer had more luck
      if (same && stack.length) return true;
      if (same) { sub.textContent = topLine(); return true; }   // nothing changed: no rebuild, no jump
    } catch (e) { console.error(e); if (my !== ticket) return false; failed = true; }
    loading = false;
    render();
    return !failed;
  }

  // ---- pieces
  const initials = (n) => (String(n).trim().match(/[\p{L}\p{N}]/u) || ['?'])[0].toUpperCase();
  function avatar(p) {
    const el = h('span', { class: 'fr-av', 'aria-hidden': 'true' }, h('span', { class: 'fr-ini' }, initials(p.name)));
    if (p.avatar) {
      const src = p.avatar;
      const img = h('img', { alt: '', draggable: 'false', referrerpolicy: 'no-referrer', decoding: 'async', class: seenAv.has(src) ? 'seen' : '' });
      if (seenAv.has(src)) el.prepend(img);
      else img.addEventListener('load', () => { seenAv.add(src); el.prepend(img); }, { once: true });
      img.addEventListener('error', () => { seenAv.delete(src); img.remove(); }, { once: true });
      img.src = src;
    }
    if (p.state) el.append(h('i', { class: 'fr-dot ' + (p.game ? 'ing' : p.state) }));   // the dot says what the line under the name says: in game, online, away, offline
    return el;
  }
  const marks = (p) => h('span', { class: 'fr-marks', 'aria-label': p.accounts.map((a) => platformName(a.platform)).join(', ') }, p.accounts.map((a) => launcherMark(a.platform)));
  const stateText = (p) => (!p.state ? '' : t('fr.st.' + p.state) + (p.state === 'offline' && p.lastSeen ? ' · ' + midSentence(fmtLastPlayed(p.lastSeen)) : ''));

  /** Wide art that always fills its tile; the platform mark when nothing loads. */
  function artTile(p) {
    const all = gameArtSources(p.game, imgUrl), known = artPick.get(p.game.title);
    const srcs = known && all.includes(known) ? [known, ...all.filter((s) => s !== known)] : all;
    const el = h('span', { class: 'fr-art', 'aria-hidden': 'true' });
    const fallback = () => { el.replaceChildren(h('span', { class: 'fr-art-ph' }, launcherMark(p.gamePlatform || p.accounts[0].platform))); };
    const next = (i) => {
      if (i >= srcs.length) { fallback(); return; }
      const img = h('img', { alt: '', draggable: 'false', decoding: 'async' });
      img.addEventListener('error', () => next(i + 1), { once: true });
      img.addEventListener('load', () => {
        if (img.naturalWidth < 24) { next(i + 1); return; }
        el.replaceChildren(img);
        if (artPick.get(p.game.title) !== srcs[i]) img.classList.add('fade-in');
        artPick.set(p.game.title, srcs[i]);
      }, { once: true });
      img.src = srcs[i];
    };
    next(0);
    return el;
  }

  function pageRow(label, desc, run, { main = false, chev = false, lead = null, key = '' } = {}) {
    const idx = rows.length;
    const el = h('button', { class: 'fr-row fr-do ringable' + (main ? ' main' : ''), type: 'button' }, lead,
      h('span', { class: 'fr-tx' }, h('span', { class: 'fr-nm' }, label), desc ? h('span', { class: 'fr-s' }, desc) : null),
      chev ? h('span', { class: 'fr-chev side' }, ico('chevron')) : null);
    el.addEventListener('click', () => { fi = idx; paint(); run(); });
    el.addEventListener('pointerenter', () => { fi = idx; paint(); });
    rows.push({ el, run, key });
    return el;
  }

  /** A longer text that a press opens for writing. */
  function field(text, what, run, { key = '' } = {}) {
    const idx = rows.length, el = h('button', { class: 'fr-row fr-inv ringable', type: 'button', 'aria-description': what }, h('span', null, text), h('span', { class: 'fr-pen' }, ico('pen')));
    el.addEventListener('click', () => { fi = idx; paint(); run(); });
    el.addEventListener('pointerenter', () => { fi = idx; paint(); });
    rows.push({ el, run, key });
    return el;
  }

  function renderPage(p) {
    const was = rows[fi] && rows[fi].key, top = list.scrollTop, own = stack.length === 1;   // the friend's own page has a face and the "…" menu, the pages behind it have neither
    rows = own ? [MORE()] : [];
    more.hidden = face.hidden = !own;
    if (own) face.replaceChildren(avatar(p));
    const page = pages.render(stack[stack.length - 1].kind, p);
    title.textContent = page.title; sub.textContent = page.sub;
    lines.replaceChildren();
    list.replaceChildren(h('div', { class: 'fr-items fr-page' }, page.kids));
    const at = rows.findIndex((r) => r.key && r.key === (fresh ? page.start : was));
    fi = at >= 0 ? at : fresh || fi < 0 ? first() : Math.min(fi, rows.length - 1);
    list.scrollTop = fresh ? 0 : top;
    fresh = !rows.length;   // still loading: the row the page starts on gets the focus when it comes
    paint();
  }

  /** A friend as a row: the face, the name with the platforms, `line` under it. */
  function friend(p, run, line = '', art = null) {
    const idx = rows.length;
    const el = h('button', { class: 'fr-row ringable' + (art ? ' ing' : ''), type: 'button', role: 'listitem', dataset: { key: p.key } },
      avatar(p),
      h('span', { class: 'fr-tx' },
        h('span', { class: 'fr-n' }, h('span', { class: 'fr-nm' }, p.name), marks(p)),
        line ? h('span', { class: 'fr-s' + (art ? ' game' : '') }, line) : null),
      art);
    el.addEventListener('click', () => { fi = idx; paint(); run(el); });
    el.addEventListener('pointerenter', () => { fi = idx; paint(); });
    rows.push({ el, run: () => run(el), key: 'f-' + p.key });
    return el;
  }
  const personRow = (p, inGame) => friend(p, () => openPerson(p), p.join ? [p.game.title, ' ', h('br'), t('soc.can')] : inGame ? p.game.title : stateText(p), inGame ? artTile(p) : null);

  function section(label, n, children, { toggle = false } = {}) {
    const text = `${label} · ${n}`;
    if (!toggle) return h('section', { class: 'fr-sec' }, h('h2', { class: 'fr-h' }, text), children());
    const idx = rows.length;
    const hd = h('button', { class: 'fr-h fr-toggle ringable' + (offOpen ? ' open' : ''), type: 'button', 'aria-expanded': String(offOpen),
      onclick: () => flip() }, h('span', null, text), h('span', { class: 'fr-chev' }, ico('chevron')));
    const flip = () => {
      offOpen = !offOpen; untouched = false; fi = idx; render(); paint(true);
      if (offOpen) { reveal(rows[Math.min(idx + 2, rows.length - 1)].el); reveal(rows[idx].el); }   // the first of those who were asked for come into view, under the heading
    };
    hd.addEventListener('pointerenter', () => { fi = idx; paint(); });
    rows.push({ el: hd, key: 'off', run: flip });
    return h('section', { class: 'fr-sec' }, hd, offOpen ? children() : null);   // the rows of a folded list are not built: Down must not walk into hidden rows
  }

  /** Nothing to show, not read, still loading: said the way every other page says it. */
  function empty(title, hint = '', label = '', run = null) {
    const e = emptyState({ title, hint, acts: label ? [{ label, run }] : [], wait: !hint && !label }), idx = rows.length;
    for (const el of e.btns) { el.addEventListener('pointerenter', () => { fi = idx; paint(); }); rows.push({ el, run, key: 'act' }); }
    return e.el;
  }

  const sign = (i) => h('span', { class: 'fr-pic sign' }, ico(i));
  const fits = (p, q) => [p.name, ...p.accounts.map((a) => a.name)].some((n) => normalize(n).includes(q));
  /** Shows only the people called `q`; nothing: everyone again. The one who was marked stays marked while they are to be seen. */
  function look(q) {
    const was = rows[fi] && rows[fi].key;
    query = q; untouched = false;
    render();
    const same = q ? -1 : rows.findIndex((r) => r.key === was), hit = rows.findIndex((r) => r.key.startsWith('f-'));
    fi = same >= 0 && was.startsWith('f-') ? same : hit >= 0 ? hit : first();
    list.scrollTop = 0; paint(true);
  }
  async function find() {
    const v = await askText({ title: t('fr.find'), value: query, okLabel: t('cp.find'), maxLength: 60, empty: true });
    if (v !== null && state.overlay === 'friends' && !stack.length) look(v.trim());
  }

  /** The line under the title: nothing while all is well. */
  const topLine = () => (note || !data || !data.enabled ? note : state.offline ? t('fr.line.offlineAt', { when: midSentence(fmtLastPlayed(data.updatedAt || Date.now() / 1000)) }) : '');
  /** What is wrong with a platform: `say` to read, `again` the ones that need a sign-in. */
  function platformLines(v) {
    const say = [], again = [];
    for (const p of v.platforms) {
      if (p.platform === 'ea') continue;   // beta: a failed read stays quiet, the list just keeps what it had
      const name = platformName(p.platform);
      if (p.state === 'expired') again.push(name);
      else if (LINE[p.state]) say.push(t(LINE[p.state], { p: name }));
      else if (p.note === 'local') say.push(t('fr.line.local', { p: name }));
    }
    return { say, again };
  }

  let untouched = true;   // nobody has moved the focus since the panel was opened
  const connectedAny = () => { const c = state.friendsCfg; return !c || c.platforms.some((p) => p.connected && p.on); };

  function render() {
    const p = stack.length ? person() : null;
    if (stack.length && !p) { stack = []; who = null; pages.forget(); }   // the friend left the list
    panel.classList.toggle('sub', !!p); panel.classList.toggle('found', !p && !!query);   // Back does not close the panel then: parts/hints.js
    backBtn.hidden = !p;
    if (p) { renderPage(p); return; }
    more.hidden = false; face.hidden = true;
    title.textContent = t('fr.title');
    const was = rows[fi] && rows[fi].key;
    rows = loading ? [] : [MORE()];
    const v = data;
    sub.textContent = topLine();
    const facts = v && v.enabled && !loading && !state.offline ? platformLines(v) : { say: [], again: [] };
    lines.replaceChildren(...facts.say.map((s) => h('p', { class: 'fr-line' }, s)));
    const kids = [], all = people();
    if (facts.again.length) kids.push(h('div', { class: 'fr-items fr-page' }, pageRow(t('fr.line.expired', { p: facts.again.join(', ') }), '', openAccounts, { key: 'again', chev: true })));
    if (loading) kids.push(empty(t('fr.loading')));
    else if (failed && !v) kids.push(empty(t('fr.failed'), t('fr.failedHint'), t('cat.retry'), refreshNow));
    else if (!v || !v.enabled) kids.push(empty(t('fr.off'), t('fr.offHint'), t('soc.askOn'), turnOn));
    else if (!connectedAny()) kids.push(empty(t('fr.noAcc'), t('fr.noAccHint'), t('acc.signIn'), openAccounts));
    else if (!all.length) kids.push(empty(t('fr.none'), t('fr.noneHint'), t('fr.refresh'), refreshNow));
    else if (query) {
      const q = normalize(query), hit = all.filter((p) => fits(p, q));
      if (!hit.length) kids.push(empty(t('fr.findNone'), '', t('fr.findAll'), () => look('')));
      else kids.push(h('div', { class: 'fr-items fr-page' }, pageRow(t('soc.findNow', { q: query }), '', find, { key: 'find', lead: sign('search') }), pageRow(t('fr.findAll'), '', () => look(''), { key: 'all', lead: sign('close') }), hit.map((p) => personRow(p, !!p.game))));
    } else if (state.offline) kids.push(h('div', { class: 'fr-items fr-page' }, all.map((p) => personRow(p, false))));
    else {
      const ing = all.filter((p) => p.game);
      const up = all.filter((p) => !p.game && (p.state === 'online' || p.state === 'away'));
      const down = all.filter((p) => !p.game && !(p.state === 'online' || p.state === 'away'));
      if (ing.length) kids.push(section(t('fr.inGame'), ing.length, () => h('div', { class: 'fr-items' }, ing.map((p) => personRow(p, true)))));
      if (up.length) kids.push(section(t('fr.online'), up.length, () => h('div', { class: 'fr-items' }, up.map((p) => personRow(p, false)))));
      if (down.length) kids.push(section(t('fr.offline'), down.length, () => h('div', { class: 'fr-items' }, down.map((p) => personRow(p, false))), { toggle: true }));
    }
    const top = list.scrollTop;
    list.replaceChildren(...kids);
    list.scrollTop = top;
    const at = was && !(untouched && (was === 'more' || was === 'off')) ? rows.findIndex((r) => r.key === was) : -1;
    fi = at >= 0 ? at : untouched || fi < 0 ? first() : Math.min(fi, rows.length - 1);
    paint(at >= 0 && document.documentElement.classList.contains('kbd'));   // somebody came online above: the marked row was pushed out of the window
  }

  // `nav`: a key moved the focus, so bring it into view; a hover, or a refresh under the mouse, must never scroll the list
  function paint(nav = false) {
    rows.forEach((r, i) => { r.el.classList.toggle('on', i === fi); r.el.classList.toggle('is-focus', i === fi && document.documentElement.classList.contains('kbd')); });
    const el = rows[fi] && rows[fi].el;
    if (nav && el && el !== more) reveal(el);
  }
  // the list keeps its scroll in pixels when the window changes its size: the marked row went out of it
  addEventListener('resize', () => requestAnimationFrame(() => { if (state.overlay === 'friends' && document.documentElement.classList.contains('kbd')) paint(true); }));

  /** Here, beside the word where the list stays: no way through Settings for one press. */
  async function turnOn() { await switchFriends(true); untouched = true; data = null; load(true); }

  // ---- menus
  const openSettings = () => settingsFrom('net');
  const openAccounts = () => settingsFrom('stores');

  /** Opens from the "…" button, under the line below the title: it must not cut that line in half. */
  function openHere(items, title) {
    const right = (el) => el.getBoundingClientRect().right, slid = right(panel) - right(root);   // the panel may still be sliding in
    openMenu(more, items, { title, at: { x: right(more) - slid, y: head.getBoundingClientRect().bottom + 6, right: true } });
  }
  function moreMenu() {
    const p = stack.length === 1 && person();
    if (p) { openHere(pages.menu(p), p.name); return; }
    openHere([
      ...(query || people().length > MANY ? [{ label: t('fr.find'), run: find }] : []),
      { label: t('fr.refresh'), run: refreshNow },
      { label: t('fr.open.settings'), run: openSettings },
      { label: t('fr.open.accounts'), run: openAccounts },
      ...(state.friendsCfg && state.friendsCfg.social && state.friendsCfg.announce && state.friendsCfg.muted ? [{ label: t('soc.mutedMenu', { n: state.friendsCfg.muted }), run: () => setSocial({ unmute: true }) }] : []),
    ], t('fr.title'));
  }

  let sent = '', sentAt = 0;
  /** `said`: a message about it stands there already. The other program takes a moment to come: a second press in the meantime is the same one. */
  async function open(a, action, said = false) {
    const what = a.platform + a.id + action;
    if (what === sent && performance.now() - sentAt < 2000) return;
    sent = what; sentAt = performance.now();
    if (!said) toast(t('fr.opening', { p: platformName(a.platform) }));
    try { await api.friendsOpen(a.platform, a.id, action); }
    catch (e) { console.error(e); sent = ''; toast(t('toast.launcherFail', { app: platformName(a.platform) })); }
  }

  // ---- life cycle
  function onOpen() {
    const at = takeOverlayAt();   // back from a game's page: the same friend, on the row that opened it; `top`: from that page to the friend, on what one can do with them
    stack = []; who = null; note = query = ''; if (!at || !at.stack) pages.forget();
    // to a place in the list: what was shown last stands there until the backend has answered, or for that long nothing has the focus
    if (!at || !data || !data.enabled || !state.friends.enabled) { data = null; sig = ''; }
    failed = false; offOpen = !!at && !!at.off; untouched = true; fi = -1; rows = [];
    /** Goes to where the panel was asked to open; says whether that is there. */
    const place = () => {
      const p = at && at.friend && people().find((x) => x.key === at.friend);
      if (p && at.stack) {   // back from the menu: the same page of the friend, deeper ones too
        who = p.key; straight = !!at.straight; stack = at.stack; listAt = at.list; render();
        const i = rows.findIndex((r) => r.key === at.on); fi = i >= 0 ? i : first(); paint(true);
      } else if (p) { fi = Math.max(first(), rows.findIndex((r) => r.key === 'f-' + p.key)); openPerson(p, !!(at.top || at.straight)); fi = at.top ? first() : Math.max(first(), rows.findIndex((r) => r.key === 'game')); paint(true); } else if (at && at.on) { const i = rows.findIndex((r) => r.key === at.on); if (i >= 0) { fi = i; untouched = false; paint(true); } else return false; }
      return !at || !at.friend || !!p;
    };
    loadFriendsCfg();
    render();
    const there = !!data && place();
    load(false).then(() => {
      if (state.overlay !== 'friends') return;
      if (!there && !stack.length) place();   // whoever opened a friend in the meantime stays there
      load(true);
    });
    clearInterval(timer);
    timer = setInterval(() => { if (state.overlay === 'friends' && !document.hidden) load(true); }, EVERY);
    requestAnimationFrame(() => root.classList.add('shown'));
    enter([panel]);
  }
  function onClose() { clearInterval(timer); timer = 0; ticket++; root.classList.remove('shown'); }

  onFriendsChanged(() => { if (state.overlay === 'friends') load(false); });
  let was = false, gone = 0;   // the panel is open; its way out
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'friends', out = was && !on && !state.overlay;
      clearTimeout(gone);
      was = on;
      root.inert = out;
      scrim.hidden = out;   // parts/ground.js lets a copy of it go
      root.hidden = !on && !out;
      if (out) gone = setTimeout(() => { root.hidden = true; }, 200);   // it slides back, as the system menu does
      if (on) onOpen(); else onClose();
    } else if (state.overlay === 'friends' && (keys.has('offline') || keys.has('answersAt'))) {
      note = '';
      if (state.offline) render(); else load(true);
    } else if (state.overlay === 'friends' && keys.has('friendsCfg')) {
      render();   // not on libVer: a library scan bumps it many times and every rebuild reloaded all the rows
    }
  });

  return {
    here: () => ({ friend: who, off: offOpen, on: rows[fi] && rows[fi].key, ...(stack.length ? { stack: [...stack], list: listAt, straight } : {}) }),
    command(cmd) {
      untouched = false;
      const by = { up: -1, down: 1, pageLeft: -5, pageRight: 5, first: -Infinity, last: Infinity }[cmd];
      if (by) { if (rows.length) { fi = Math.max(0, Math.min(rows.length - 1, fi + by)); paint(true); } }
      else if (cmd === 'accept') { const r = rows[fi]; r && r.run && r.run(); }
      else if (cmd === 'menu') { if (!more.hidden) moreMenu(); }
      else if (cmd === 'back') back();
      return true;
    },
  };
}
