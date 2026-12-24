// Friends panel (PS5 Game Base style): a right-side panel with one merged list (in game, online, offline collapsed).
// A friend opens a page (parts/friendpages.js): write, invite, join. A chat opens in the platform's own client.
// Refreshes on open and every 2.5 minutes while open.
import { h, ico, enter } from '../dom.js';
import { api, imgUrl, onFriendsChanged } from '../ipc.js';
import { state, set, settingsFrom, subscribe, takeOverlayAt } from '../state.js';
import { t, midSentence } from '../i18n.js';
import { fmtLastPlayed } from '../util.js';
import { toast } from '../parts/toast.js';
import { emptyState } from '../parts/empty.js';
import { openMenu } from '../parts/menu.js';
import { launcherMark } from '../parts/launchermark.js';
import { makeFriendPages } from '../parts/friendpages.js';
import { gameArtSources, platformName, loadFriendsCfg, setFriendsCfg } from '../friends.js';
import { setSocial } from '../social.js';
import { reveal } from '../nav.js';

const EVERY = 150000;
const LINE = { expired: 'fr.line.expired', network: 'fr.line.network', rate: 'fr.line.rate', error: 'fr.line.error', 'xbox-no-account': 'fr.line.noAccount', 'xbox-child': 'fr.line.child', 'xbox-denied': 'fr.line.denied', 'key-private': 'fr.line.keyPrivate' };

export function mountFriends(root) {
  const scrim = h('div', { class: 'fr-scrim', onclick: () => close() });
  const title = h('h1', { class: 'fr-title' }, t('fr.title'));
  const sub = h('p', { class: 'fr-sub' });
  const more = h('button', { class: 'fr-more fr-menu ringable', type: 'button', 'aria-label': t('hint.actions'), onclick: () => moreMenu() }, ico('dots'));
  const face = h('span', { class: 'fr-face', hidden: true });
  const head = h('div', { class: 'fr-head' }, face, h('div', { class: 'fr-ht' }, title, sub), more);
  const lines = h('div', { class: 'fr-lines' });
  const list = h('div', { class: 'fr-scroll', role: 'list' });
  const backBtn = h('button', { class: 'fr-more fr-back ringable', type: 'button', hidden: true, 'aria-label': t('hint.back'), onclick: () => back() }, ico('back'));
  head.prepend(backBtn);
  const panel = h('aside', { class: 'fr-panel', role: 'dialog', 'aria-label': t('fr.title') }, head, lines, list);
  root.append(scrim, panel);

  let data = null, loading = false, failed = false, offOpen = false, fi = -1, timer = 0, ticket = 0;
  let rows = [];   // focusable: [{ el, run, key, person }]; the "…" button comes first where there is one. Nothing while something loads: a second press must not hit what stood there before
  const MORE = () => ({ el: more, key: 'more', run: () => moreMenu() });

  let stack = [], who = null;   // the open pages of one friend: [{ kind, at, fi, top }], and the friend's key
  const pages = makeFriendPages({
    row: pageRow, field, note: (s, big) => h('p', { class: 'fr-note' + (big ? ' big' : '') }, s), empty, head: (a, b) => h('div', { class: 'fr-msg fr-verdict' }, h('p', { class: 'fr-mh' }, a), b ? h('p', { class: 'fr-mt' }, b) : null),
    sec: (s) => h('h2', { class: 'fr-h' }, s), go, back, redraw: () => { if (stack.length) render(); }, reload: () => load(false), open, friend, people: () => (data ? data.people : []),
    social: () => !!(data && data.social), muted: () => (data && data.muted) || [],
  });
  function go(kind) {
    const here = { at: rows[fi] && rows[fi].key, fi, top: list.scrollTop };
    if (stack.length) Object.assign(stack[stack.length - 1], here);
    else listAt = here;
    stack.push({ kind }); fi = -1; fresh = true;
    render();
  }
  /** One step back. `from`: only when that page is still open (something was waited for). */
  function back(from = null) {
    if (from && !(stack.length && stack[stack.length - 1].kind === from)) return;
    if (!stack.length) { close(); return; }
    stack.pop();
    const to = stack.length ? stack[stack.length - 1] : listAt;
    if (!stack.length) { who = null; pages.forget(); }
    render();
    const same = to.at ? rows.findIndex((r) => r.key === to.at) : -1;   // the page may have other rows by now
    fi = same >= 0 ? same : Math.max(first(), Math.min(to.fi || 0, rows.length - 1)); list.scrollTop = to.top || 0; paint();
  }
  let listAt = {}, fresh = false;
  /** Where the focus starts: on the first row that is not the menu above. */
  const first = () => (rows.length > 1 && rows[0].el === more ? 1 : rows.length ? 0 : -1);
  const person = () => (data ? data.people.find((x) => x.key === who) || data.people.find((x) => x.accounts.some((a) => a.platform + ':' + a.id === who)) : null);   // `who` is the key of one account: after a merge the person may have another
  function openPerson(p) { who = p.key; go('person'); }

  const close = () => { const back = state.friendsFrom; state.friendsFrom = null; set(back ? { overlay: back, settingsPage: 'friends-list', overlayAt: state.friendsAt } : { overlay: null, overlayAt: null }); };
  // pictures shown once already: a rebuilt row shows them at once, without the fade
  const seenAv = new Set();
  const artPick = new Map();   // game title -> the art source that loaded last time (the fallback chain is not walked again)
  let sig = '';

  async function load(refresh) {
    const my = ++ticket;
    loading = !data;
    if (loading) render();
    try {
      const v = await api.friendsGet(refresh);
      if (my !== ticket) return;
      const s = JSON.stringify(v, (k, x) => (k === 'updatedAt' ? undefined : x));   // every refresh stamps a new time: not a change
      const same = s === sig && !loading && !failed;
      data = v; failed = false; sig = s;
      if (same && stack.length) return;
      if (same) { sub.textContent = v.updatedAt ? t('fr.updated', { when: midSentence(fmtLastPlayed(v.updatedAt)) }) : ''; return; }   // nothing changed: no rebuild, no jump
    } catch (e) { console.error(e); if (my !== ticket) return; failed = true; }
    loading = false;
    render();
  }

  // ---- pieces
  const initials = (n) => (String(n).trim().match(/[\p{L}\p{N}]/u) || ['?'])[0].toUpperCase();
  function avatar(p) {
    const el = h('span', { class: 'fr-av' }, h('span', { class: 'fr-ini' }, initials(p.name)));
    if (p.avatar) {
      const src = p.avatar;
      const img = h('img', { alt: '', draggable: 'false', referrerpolicy: 'no-referrer', decoding: 'async', class: seenAv.has(src) ? 'seen' : '' });
      if (seenAv.has(src)) el.prepend(img);
      else img.addEventListener('load', () => { seenAv.add(src); el.prepend(img); }, { once: true });
      img.addEventListener('error', () => { seenAv.delete(src); img.remove(); }, { once: true });
      img.src = src;
    }
    el.append(h('i', { class: 'fr-dot ' + (p.game ? 'ing' : p.state) }));   // the dot says what the line under the name says: in game, online, away, offline
    return el;
  }
  const marks = (p) => h('span', { class: 'fr-marks', 'aria-label': p.accounts.map((a) => platformName(a.platform)).join(', ') }, p.accounts.map((a) => launcherMark(a.platform)));
  const stateText = (p) => t('fr.st.' + p.state);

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

  function pageRow(label, desc, run, { main = false, chev = false, check, key = '' } = {}) {
    const idx = rows.length;
    const el = h('button', { class: 'fr-row fr-do ringable' + (main ? ' main' : ''), type: 'button', role: check === undefined ? null : 'switch', 'aria-checked': check === undefined ? null : String(!!check) },
      h('span', { class: 'fr-tx' }, h('span', { class: 'fr-nm' }, label), desc ? h('span', { class: 'fr-s' }, desc) : null),
      check === undefined ? null : h('span', { class: 'sw' + (check ? ' on' : ''), 'aria-hidden': 'true' }, h('i')), chev ? h('span', { class: 'fr-chev side' }, ico('chevron')) : null);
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
    if (rows.length) fresh = false;   // still loading: the first row gets the focus when it comes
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
  const personRow = (p, inGame) => friend(p, () => openPerson(p), p.join ? t('soc.can', { g: p.game.title }) : inGame ? p.game.title : stateText(p), inGame ? artTile(p) : null);

  function section(label, n, children, { toggle = false } = {}) {
    const text = `${label} · ${n}`;
    if (!toggle) return h('section', { class: 'fr-sec' }, h('h2', { class: 'fr-h' }, text), children());
    const idx = rows.length;
    const hd = h('button', { class: 'fr-h fr-toggle ringable' + (offOpen ? ' open' : ''), type: 'button', 'aria-expanded': String(offOpen),
      onclick: () => { offOpen = !offOpen; fi = idx; render(); } }, h('span', null, text), h('span', { class: 'fr-chev' }, ico('chevron')));
    hd.addEventListener('pointerenter', () => { fi = idx; paint(); });
    rows.push({ el: hd, key: 'off', run: () => { offOpen = !offOpen; fi = idx; render(); } });
    return h('section', { class: 'fr-sec' }, hd, offOpen ? children() : null);   // the rows of a folded list are not built: Down must not walk into hidden rows
  }

  /** Nothing to show, not read, still loading: said the way every other page says it. */
  function empty(title, hint = '', label = '', run = null) {
    const e = emptyState({ title, hint, acts: label ? [{ label, run }] : [], wait: !hint && !label }), idx = rows.length;
    for (const el of e.btns) { el.addEventListener('pointerenter', () => { fi = idx; paint(); }); rows.push({ el, run, key: 'act' }); }
    return e.el;
  }

  function platformLines(v) {
    const out = [];
    const cut = state.offline && v.platforms.some((p) => p.state === 'network');
    if (cut) out.push(t('fr.line.offline'));   // once, not for every platform
    for (const p of v.platforms) {
      if (cut && p.state === 'network') continue;
      if (p.platform === 'ea') continue;   // beta: a failed read stays quiet, the list just keeps what it had
      const name = platformName(p.platform);
      if (LINE[p.state]) out.push(t(LINE[p.state], { p: name }));
      else if (p.note === 'noPresence') out.push(t('fr.line.noPresence', { p: name }));
      else if (p.note === 'local') out.push(t('fr.line.local', { p: name }));
    }
    return out;
  }

  let untouched = true;   // nobody has moved the focus since the panel was opened
  const connectedAny = () => { const c = state.friendsCfg; return !c || c.platforms.some((p) => p.connected && p.on); };

  function render() {
    const p = stack.length ? person() : null;
    if (stack.length && !p) { stack = []; who = null; pages.forget(); }   // the friend left the list
    panel.classList.toggle('sub', !!p);
    backBtn.hidden = !p;
    if (p) { renderPage(p); return; }
    more.hidden = false; face.hidden = true;
    title.textContent = t('fr.title');
    const was = rows[fi] && rows[fi].key;
    rows = loading ? [] : [MORE()];
    const v = data;
    sub.textContent = v && v.updatedAt ? t('fr.updated', { when: midSentence(fmtLastPlayed(v.updatedAt)) }) : '';
    lines.replaceChildren(...(v && v.enabled ? platformLines(v).map((s) => h('p', { class: 'fr-line' }, s)) : []));
    const kids = [];
    if (loading) kids.push(empty(t('fr.loading')));
    else if (failed && !v) kids.push(empty(t('fr.failed'), t('fr.failedHint'), t('cat.retry'), () => { untouched = true; load(true); }));
    else if (!v || !v.enabled) kids.push(h('div', { class: 'fr-off' }, empty(t('fr.off'), t('wz.f.local')), pageRow(t('wz.f.master'), t('wz.f.masterHint'), turnOn, { check: false })));
    else if (!connectedAny()) kids.push(empty(t('fr.noAcc'), t('fr.noAccHint'), t('fr.open.settings'), openSettings));
    else if (!v.people.length) kids.push(empty(t('fr.none'), t('fr.noneHint'), t('fr.refresh'), () => load(true)));
    else {
      const ing = v.people.filter((p) => p.game);
      const up = v.people.filter((p) => !p.game && (p.state === 'online' || p.state === 'away'));
      const down = v.people.filter((p) => !p.game && !(p.state === 'online' || p.state === 'away'));
      if (ing.length) kids.push(section(t('fr.inGame'), ing.length, () => h('div', { class: 'fr-items' }, ing.map((p) => personRow(p, true)))));
      if (up.length) kids.push(section(t('fr.online'), up.length, () => h('div', { class: 'fr-items' }, up.map((p) => personRow(p, false)))));
      if (down.length) kids.push(section(t('fr.offline'), down.length, () => h('div', { class: 'fr-items' }, down.map((p) => personRow(p, false))), { toggle: true }));
    }
    const top = list.scrollTop;
    list.replaceChildren(...kids);
    list.scrollTop = top;
    const at = was && !(untouched && was === 'more') ? rows.findIndex((r) => r.key === was) : -1;
    fi = at >= 0 ? at : untouched || fi < 0 ? first() : Math.min(fi, rows.length - 1);
    paint();
  }

  // `nav`: a key moved the focus, so bring it into view; a hover or a refresh must never scroll the list (it jumped under the mouse)
  function paint(nav = false) {
    rows.forEach((r, i) => { r.el.classList.toggle('on', i === fi); r.el.classList.toggle('is-focus', i === fi && document.documentElement.classList.contains('kbd')); });
    const el = rows[fi] && rows[fi].el;
    if (nav && el && el !== more) reveal(el);
  }

  /** The switch stands here, beside what is read and where it stays: no way through Settings for one press. */
  async function turnOn() { await setFriendsCfg({ enabled: true }); untouched = true; load(true); }

  // ---- menus
  const openSettings = () => settingsFrom('friends');

  function moreMenu() {
    const p = stack.length === 1 && person();
    if (p) { openMenu(more, pages.menu(p), { title: p.name }); return; }
    openMenu(more, [
      { label: t('fr.refresh'), run: () => load(true) },
      { label: t('fr.open.settings'), run: openSettings },
      { label: t('fr.open.accounts'), run: () => settingsFrom('stores') },
      ...(state.friendsCfg && state.friendsCfg.social && state.friendsCfg.muted ? [{ label: t('soc.mutedMenu', { n: state.friendsCfg.muted }), run: () => setSocial({ unmute: true }) }] : []),
    ], { title: t('fr.title') });
  }

  async function open(a, action) {
    try { await api.friendsOpen(a.platform, a.id, action); }
    catch (e) { console.error(e); toast(t('toast.launcherFail', { app: platformName(a.platform) })); }
  }

  // ---- life cycle
  function onOpen() {
    const at = takeOverlayAt();   // back from a game's page: the same friend, on the row that opened it
    stack = []; who = null; pages.forget();
    data = null; failed = false; offOpen = false; untouched = true; fi = -1; sig = ''; rows = [];
    loadFriendsCfg();
    render();
    load(false).then(() => {
      if (state.overlay !== 'friends') return;
      const p = at && at.friend && data && data.people.find((x) => x.key === at.friend);
      if (p) { fi = Math.max(first(), rows.findIndex((r) => r.key === 'f-' + p.key)); openPerson(p); fi = Math.max(first(), rows.findIndex((r) => r.key === 'game')); paint(true); }
      load(true);
    });
    clearInterval(timer);
    timer = setInterval(() => { if (state.overlay === 'friends' && !document.hidden) load(true); }, EVERY);
    requestAnimationFrame(() => root.classList.add('shown'));
    enter([panel]);
  }
  function onClose() { clearInterval(timer); timer = 0; ticket++; root.classList.remove('shown'); }

  onFriendsChanged(() => { if (state.overlay === 'friends') load(false); });
  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'friends';
      root.hidden = !on;
      if (on) onOpen(); else onClose();
    } else if (state.overlay === 'friends' && keys.has('offline')) {
      if (state.offline) render(); else load(true);
    } else if (state.overlay === 'friends' && keys.has('friendsCfg')) {
      render();   // not on libVer: a library scan bumps it many times and every rebuild reloaded all the rows
    }
  });

  return {
    command(cmd) {
      untouched = false;
      const by = { up: -1, down: 1, pageLeft: -5, pageRight: 5, first: -Infinity, last: Infinity }[cmd];
      if (by) { if (rows.length) { fi = Math.max(0, Math.min(rows.length - 1, fi + by)); paint(true); } }
      else if (cmd === 'accept') { const r = rows[fi]; r && r.run && r.run(); }
      else if (cmd === 'menu') { if (!more.hidden) moreMenu(); }
      else if (cmd === 'back') back();
      else if (cmd === 'settings') close();
      return true;
    },
  };
}
