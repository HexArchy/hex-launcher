// The pages behind a friend in the friends panel: the person, the game to invite to, the invitation. The same for every platform; what a
// platform does not allow is said, not hidden. views/friends.js owns the panel, the focus and the rows; a page only lists its content.
import { h, ico } from '../dom.js';
import { api, imgUrl } from '../ipc.js';
import { openMenu } from './menu.js';
import { translit, within } from '../fuzzy.js';
import { state, gameById, pageFromOverlay } from '../state.js';
import { t, locale } from '../i18n.js';
import { normalize } from '../util.js';
import { launcherMark } from './launchermark.js';
import { toast } from './toast.js';
import { askText, isAskOpen } from './ask.js';
import { ownedGameFor, platformName } from '../friends.js';
import { setSocial, joinFriend, playFromPanel, inviteText, copyText, storeName } from '../social.js';

const LIMIT = 60;

/** The other friends, most like `p` first: the same name, a similar one ("Артём" and "artem_92"), then all by the alphabet. */
export function likeliest(people, p) {
  const flat = (s) => { const all = translit(normalize(s)).replace(/[^\p{L}\p{N}]+/gu, ''), bare = all.replace(/\d+/g, ''); return bare.length > 2 ? bare : all; };
  const names = (x) => [...new Set([x.name, ...x.accounts.map((a) => a.name)].map(flat).filter(Boolean))], mine = names(p);
  const like = (a, b) => (a === b ? 0 : Math.min(a.length, b.length) > 2 && (a.includes(b) || b.includes(a) || within(a, b, Math.min(a.length, b.length) > 6 ? 2 : 1)) ? 1 : 2);
  const rank = (x) => Math.min(2, ...names(x).flatMap((a) => mine.map((b) => like(a, b))));
  return people.filter((x) => x.key !== p.key).map((x) => ({ x, r: rank(x) }))
    .sort((a, b) => a.r - b.r || a.x.name.localeCompare(b.x.name, locale(), { sensitivity: 'base' })).map((o) => o.x);
}

/** The row of the game `g` (a friend plays it now), whichever store the row stands for. */
export const nowPlayed = (rows, g) => (g && rows.find((r) => r.id === g.id || (g.copies || []).some((c) => c.id === r.id))) || null;

/** The small picture in front of a game; the mark of its store when there is none. */
function cover(g, id) {
  const all = g ? [g.square, g.cover, g.hero].filter(Boolean) : [], el = h('span', { class: 'fr-pic', 'aria-hidden': 'true' });
  const next = (i) => {
    if (i >= all.length) { el.append(launcherMark(g ? g.addon ? 'addon' : g.source : String(id).split(':')[0])); return; }
    const img = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy' });
    img.addEventListener('error', () => { img.remove(); next(i + 1); }, { once: true });
    img.src = imgUrl(all[i], 128);
    el.append(img);
  };
  next(0);
  return el;
}

/** `ui`: { row, field, note, head, sec, empty, go, back, menu, redraw, reload, open, friend, people, straight, social, muted }. Every page answers { title, sub, kids, start }: the key of the row the focus starts on, when it is not the first. */
export function makeFriendPages(ui) {
  let games = null, gamesFor = null, gamesFail = false, query = '';
  let check0 = null;   // the row being checked
  let check = null, checkFail = false, text = '', session = false, ticket = 0;

  // ---- the person
  function person(p) {
    const kids = [], g = p.game;
    if (p.join) kids.push(ui.row(t('soc.join'), '', () => joinFriend(p.join, g && g.appid ? 'steam:' + g.appid : ''), { main: true, key: 'join' }));
    kids.push(ui.row(t('soc.invite'), '', () => (ui.social() ? invite(p) : ui.go('ask')), { key: 'invite', chev: true }));
    const chats = p.accounts.filter((a) => a.canChat), ways = chats.length ? chats : p.accounts.filter((a) => a.canClient);
    for (const a of ways) {
      const n = platformName(a.platform), key = 'w-' + a.platform + a.id;
      kids.push(a.canChat ? ui.row(t('soc.writeIn', { p: n }), other(p, a), () => ui.open(a, 'chat'), { key }) : ui.row(t('soc.appOf', { p: n }), t('soc.appChat'), () => ui.open(a, 'client'), { key }));
    }
    const mine = g ? ownedGameFor(g) : null;
    if (mine) kids.push(ui.row(t('fr.openGame'), '', () => pageFromOverlay(mine.id, { friend: p.key, straight: ui.straight() }), { key: 'game', chev: true }));
    if (!ways.length) kids.push(ui.note(t('soc.noWrite', { p: p.accounts.map((a) => platformName(a.platform)).join(', ') })));
    return { title: p.name, sub: g ? t('soc.plays', { g: g.title }) : p.state ? t('fr.st.' + p.state) : '', kids };
  }
  const other = (p, a) => (a.name !== p.name ? a.name : '');   // the account has a name of its own

  /** What is rarely needed, behind "...". */
  function personMenu(p) {
    const out = p.accounts.filter((a) => a.canProfile).map((a) => ({ label: t('soc.profileIn', { p: platformName(a.platform) }), desc: other(p, a), run: () => ui.open(a, 'profile') }));
    const off = ui.muted().includes(p.key), cards = !!(state.friendsCfg && state.friendsCfg.announce);   // without cards there is nothing to be silent about
    if (ui.social() && (cards || off) && p.accounts.some((a) => a.platform === 'steam')) {
      out.push({ label: t('soc.mute'), check: off, run: async () => { try { await api.socialMute(p.key, !off); await ui.reload(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } } });
    }
    if (ui.people().length > 1) out.push({ label: t('fr.same'), sep: out.length > 0, run: () => ui.go('same') });
    if (p.accounts.length > 1) out.push({ label: t('fr.apart'), run: () => apart(p) });
    return out;
  }

  // ---- one person or two
  const change = async (what, said) => { try { await what(); toast(said); } catch (e) { console.error(e); toast(t('toast.saveFail')); return false; } await ui.reload(); return true; };
  /** A wrong merge cannot be undone cleanly (the accounts are kept apart for good then), so both ways ask first. */
  function apart(p) {
    ui.menu([
      { label: t('ask.cancel'), run: () => {} },
      { label: t('fr.apartDo'), run: () => change(() => api.friendsUnlink(p.key), t('fr.parted', { n: p.name })) },
    ], t('fr.apartAsk', { n: p.name }));
  }
  function same(p) {
    const merge = (x, el) => openMenu(el, [
      { label: t('ask.cancel'), run: () => {} },
      { label: t('fr.sameDo'), run: async () => { if (await change(() => api.friendsLink(p.key, x.key), t('fr.linked', { a: p.name, b: x.name }))) ui.back('same'); } },
    ], { title: t('fr.sameAsk', { a: p.name, b: x.name }) });
    return { title: t('fr.same.who'), sub: t('soc.for', { n: p.name }), kids: likeliest(ui.people(), p).map((x) => ui.friend(x, (el) => merge(x, el))) };
  }

  function invite(p) {
    query = '';
    ui.go('games');
    if (gamesFor !== p.key || gamesFail) loadGames(p);
  }

  function ask(p) {
    return { title: t('soc.ask'), sub: '', kids: [
      ui.note(t('soc.askText'), true), ui.note(t('soc.askData')),
      ui.row(t('soc.askOn'), '', async () => { if (await setSocial({ on: true })) { await ui.reload(); if (ui.back('ask')) invite(p); } }, { main: true, key: 'on' }),
      ui.row(t('gl.later'), '', () => ui.back(), { key: 'later' }),
    ] };
  }

  // ---- the game
  async function loadGames(p) {
    const my = ++ticket;
    games = null; gamesFail = false; gamesFor = p.key;
    ui.redraw();
    try { const g = await api.socialGames(p.key); if (my !== ticket) return; games = g; }
    catch (e) { console.error(e); if (my !== ticket) return; gamesFail = true; }
    ui.redraw();
  }

  async function find() {
    const v = await askText({ title: t('soc.find'), value: query, okLabel: t('cp.find'), maxLength: 60, empty: true });
    if (v === null) return;
    query = v; ui.redraw();
  }

  function gamesPage(p) {
    const page = (kids) => ({ title: t('soc.games'), sub: t('soc.for', { n: p.name }), kids });
    if (gamesFail) return page([ui.empty(t('soc.checkFail'), t('store.offlineHint'), t('cat.retry'), () => loadGames(p))]);
    if (!games) return page([ui.empty(t('soc.loading'))]);
    if (!games.rows.length) return page([ui.empty(t('soc.none'), t('soc.noneHint'))]);
    const q = normalize(query);
    const hit = q ? games.rows.filter((r) => normalize(r.title).includes(q)) : games.rows;
    const playing = nowPlayed(hit, ownedGameFor(p.game)), here = state.screen === 'page' ? nowPlayed(hit, gameById(state.pageId)) : null;   // `here`: the page the panel was opened over
    const now = playing === here ? null : playing, rest = hit.filter((r) => r !== here && r !== now), both = rest.filter((r) => r.both), mine = rest.filter((r) => !r.both);
    const row = (r) => ui.row(r.title, '', () => { ui.go('invite'); loadCheck(p, r); }, { key: 'g-' + r.id, chev: true, lead: cover(gameById(r.id), r.id) });
    const sign = (i) => h('span', { class: 'fr-pic sign' }, ico(i));
    const kids = [ui.row(query ? t('soc.findNow', { q: query }) : t('soc.find'), '', find, { key: 'find', lead: sign('search') })];
    if (query) kids.push(ui.row(t('soc.findAll'), '', () => { query = ''; ui.redraw(); }, { key: 'all', lead: sign('close') }));
    if (games.theirs === 'private' && !query) kids.push(ui.note(t('soc.private')));
    if (!hit.length) kids.push(ui.head(t('soc.none'), ''));
    if (here) kids.push(ui.sec(t(here === playing ? 'soc.now' : 'soc.here')), row(here));
    if (now) kids.push(ui.sec(t('soc.now')), row(now));
    if (both.length) kids.push(ui.sec(t('soc.both')), ...both.slice(0, LIMIT).map(row));
    const left = mine.slice(0, Math.max(10, LIMIT - both.length));
    if (left.length) kids.push(ui.sec(t('soc.mine')), ...left.map(row));
    if (left.length < mine.length) kids.push(ui.note(t('soc.moreGames', { n: left.length })));
    const top = here || now || both[0] || left[0];
    return { ...page(kids), start: top ? 'g-' + top.id : 'find' };
  }

  // ---- the invitation
  async function loadCheck(p, r) {
    const my = ++ticket;
    check = null; checkFail = false; session = false; text = ''; check0 = r;
    ui.redraw();
    try { const c = await api.socialCheck(p.key, r.id); if (my !== ticket) return; check = c; text = inviteText(c); }
    catch (e) { console.error(e); if (my !== ticket) return; checkFail = true; }
    ui.redraw();
    if (check) linkIn(check, my);
  }
  /** The game runs: the link to it goes into the text by itself, once per invitation, unless the text was changed meanwhile or is being written: the row that adds the link stays then. */
  function linkIn(c, my) {
    const tile = c.mine === 'steam' && c.friend === 'steam' ? gameById(c.copy) : null, run = tile && state.running[tile.id], plain = text;
    if (!run || run === 'closing') return;
    api.socialSession(c.copy).then((l) => {
      if (!l || my !== ticket || check !== c || text !== plain || session || isAskOpen()) return;
      session = true; text = inviteText(c, l); ui.redraw();
    }).catch((e) => console.error(e));
  }
  function facts(c) {
    const v = c.verdict, out = [];
    if (v.kind === 'noConsole') out.push(t('soc.d.noConsole'));
    if (v.kind === 'unknown') out.push(c.url ? t('soc.d.unknown') : t('soc.d.noData'));
    if (v.kind === 'limited' && v.note) out.push(t('soc.d.note', { s: v.note }));
    if (v.kind === 'together' && v.note) out.push(t('soc.d.more', { s: v.note }));
    if (v.account != null) out.push(v.account ? t('soc.d.account', { a: v.account }) : t('soc.d.accountAny'));
    if (c.better) out.push(t('soc.d.better', { p: storeName(c.mine) }));
    if (c.has != null && !(c.has && v.kind === 'together')) out.push(t(c.has ? 'soc.d.has' : 'soc.d.hasNot'));
    return out.join(' ');
  }

  function invitePage(p) {
    const page = (kids) => ({ title: check ? check.title : check0 ? check0.title : '', sub: t('soc.for', { n: p.name }), kids });
    if (checkFail) return page([ui.empty(t('soc.checkFail'), t('store.offlineHint'), t('cat.retry'), () => loadCheck(p, check0))]);
    if (!check) return page([ui.empty(t('soc.checking'))]);
    const c = check, v = c.verdict, to = p.accounts.find((a) => a.platform === c.friend && a.id === c.friendId), n = to ? platformName(to.platform) : '';
    const kids = [
      ui.head(t('soc.v.' + v.kind, { p: storeName(v.store || c.mine) }), facts(c)),
      ui.field(text, t('soc.edit'), async () => { const x = await askText({ title: t('soc.editAsk'), value: text, lines: 4, maxLength: 500, okLabel: t('lo.save') }); if (x) { text = x; ui.redraw(); } }, { key: 'edit' }),
    ], sends = !!to && (to.canChat || to.canClient);
    const send = async (action) => { if (!(await copyText(text))) return; toast(t(action ? 'soc.copiedOpen' : 'soc.copied'), 6000); if (action) ui.open(to, action, true); };
    if (to && to.canChat) kids.push(ui.row(t('soc.copyOpen', { p: n }), t('soc.sendHint'), () => send('chat'), { main: true, key: 'send' }));
    else if (to && to.canClient) kids.push(ui.row(t('soc.copyApp', { p: n }), t('soc.sendHint'), () => send('client'), { main: true, key: 'send' }));
    if (!sends) kids.push(ui.row(t('soc.copyOnly'), '', () => send(null), { main: true, key: 'copy' }));
    if (c.mine === 'steam' && c.friend === 'steam' && !session) {
      kids.push(ui.row(t('soc.session'), t('soc.sessionHint'), async () => {
        let l = null;
        try { l = await api.socialSession(c.copy); } catch (e) { console.error(e); }
        if (!l) { toast(t('soc.noSession'), 6000); return; }
        session = true; text = inviteText(c, l); toast(t('soc.sessionOk')); ui.redraw();
      }, { key: 'session' }));
    }
    const tile = gameById(c.copy);
    if (tile && c.installed) kids.push(ui.row(t('soc.play'), t('soc.playHint', { p: storeName(c.mine) }), () => playFromPanel(tile, { ...tile, id: c.copy, source: c.mine, installed: true, away: false }, () => api.play(c.copy)), { key: 'play' }));
    if (c.url) kids.push(ui.note(t('soc.d.src')));
    return { ...page(kids), start: sends ? 'send' : 'copy' };
  }

  return {
    menu: personMenu,
    render: (kind, p) => ({ person, ask, same, games: gamesPage, invite: invitePage })[kind](p),
    forget: () => { ticket++; games = null; gamesFor = null; check = null; query = ''; },
  };
}
