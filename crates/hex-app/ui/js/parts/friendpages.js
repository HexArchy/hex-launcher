// The pages behind a friend in the friends panel: the person, the game to invite to, the invitation. The same for every platform; what a
// platform does not allow is said, not hidden. views/friends.js owns the panel, the focus and the rows; a page only lists its content.
import { h } from '../dom.js';
import { api } from '../ipc.js';
import { set, gameById, pageFromOverlay } from '../state.js';
import { t } from '../i18n.js';
import { normalize } from '../util.js';
import { toast } from './toast.js';
import { askText } from './ask.js';
import { playCopy } from '../actions.js';
import { ownedGameFor, platformName } from '../friends.js';
import { setSocial, joinFriend, inviteText, copyText, storeName } from '../social.js';

const LIMIT = 60;

/** `ui`: { row, action, note, head, go, back, redraw, reload, open, same, person, social, muted }. Every page answers { title, sub, kids }. */
export function makeFriendPages(ui) {
  let games = null, gamesFor = null, gamesFail = false, query = '';
  let check0 = null;   // the row being checked
  let check = null, checkFail = false, text = '', session = false, ticket = 0;

  // ---- the person
  function person(p) {
    const kids = [], many = (a) => (a.name !== p.name ? a.name : '');
    if (p.join) {
      const g = p.game;
      kids.push(ui.row(t('soc.join'), t('soc.joinSub', { g: g ? g.title : '', p: 'Steam' }), () => joinFriend(p.join, g && g.appid ? 'steam:' + g.appid : ''), { main: true, key: 'join' }));
    }
    if (ui.social()) kids.push(ui.row(t('soc.invite'), t('soc.inviteHint'), () => invite(p), { key: 'invite', chev: true }));
    for (const a of p.accounts) {
      const n = platformName(a.platform);
      if (a.canChat) kids.push(ui.row(t('soc.writeIn', { p: n }), many(a) || t('soc.writeHint', { p: n }), () => ui.open(a, 'chat'), { key: 'w-' + a.platform + a.id }));
      else if (a.canClient) kids.push(ui.row(t('soc.appOf', { p: n }), t('soc.appHint', { p: n }), () => ui.open(a, 'client'), { key: 'w-' + a.platform + a.id }));
    }
    for (const a of p.accounts.filter((x) => x.canProfile)) {
      kids.push(ui.row(t('soc.profileIn', { p: platformName(a.platform) }), many(a), () => ui.open(a, 'profile'), { key: 'p-' + a.platform + a.id }));
    }
    const g = p.game ? ownedGameFor(p.game) : null;
    if (g) kids.push(ui.row(t('fr.openGame'), p.game.title, () => pageFromOverlay(g.id, { friend: p.key }), { key: 'game' }));
    if (ui.social() && p.accounts.some((a) => a.platform === 'steam')) {
      const off = ui.muted().includes(p.key);
      kids.push(ui.row(t('soc.mute'), t('soc.muteHint'), async () => { try { await api.socialMute(p.key, !off); await ui.reload(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } }, { key: 'mute', check: off }));
    }
    kids.push(ui.row(t('fr.same'), '', () => ui.same(p), { key: 'same', chev: 'menu' }));
    if (p.accounts.length > 1) {
      kids.push(ui.row(t('fr.apart'), '', async () => { try { await api.friendsUnlink(p.key); ui.back(); await ui.reload(); } catch (e) { console.error(e); toast(t('toast.saveFail')); } }, { key: 'apart' }));
    }
    if (!ui.social()) kids.push(ui.row(t('soc.turnOn'), t('soc.inviteHint'), () => ui.go('ask'), { key: 'invites', chev: true }));
    if (ui.social()) for (const a of p.accounts.filter((x) => !x.canChat && !x.canClient)) kids.push(ui.note(t('soc.noWrite', { p: platformName(a.platform) })));
    return { title: p.name, sub: p.game ? p.game.title : t('fr.st.' + p.state), kids };
  }

  function invite(p) {
    query = '';
    ui.go('games');
    if (gamesFor !== p.key || gamesFail) loadGames(p);
  }

  function ask(p) {
    return { title: t('soc.ask'), sub: '', kids: [
      ui.note(t('soc.askText'), true), ui.note(t('soc.askData'), true),
      ui.row(t('soc.askOn'), '', async () => { if (await setSocial({ on: true })) { await ui.reload(); ui.back(); invite(p); } }, { main: true, key: 'on' }),
      ui.row(t('soc.askLater'), '', () => ui.back(), { key: 'later' }),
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
    const v = await askText({ title: t('soc.find'), value: query, okLabel: t('soc.find'), maxLength: 60, empty: true });
    if (v === null) return;
    query = v; ui.redraw();
  }

  function gamesPage(p) {
    const page = (kids) => ({ title: t('soc.games'), sub: t('soc.for', { n: p.name }), kids });
    if (gamesFail) return page([ui.head(t('soc.checkFail'), ''), ui.row(t('fr.retry'), '', () => loadGames(p), { key: 'retry' })]);
    if (!games) return page([ui.head(t('soc.loading'), '')]);
    if (!games.rows.length) return page([ui.head(t('soc.none'), t('soc.noneHint'))]);
    const q = normalize(query);
    const hit = q ? games.rows.filter((r) => normalize(r.title).includes(q)) : games.rows;
    const both = hit.filter((r) => r.both), mine = hit.filter((r) => !r.both);
    const row = (r) => ui.row(r.title, '', () => { ui.go('invite'); loadCheck(p, r); }, { key: 'g-' + r.id, chev: true });
    const kids = [ui.row(query ? t('soc.findNow', { q: query }) : t('soc.find'), '', find, { key: 'find' })];
    if (query) kids.push(ui.row(t('soc.findAll'), '', () => { query = ''; ui.redraw(); }, { key: 'all' }));
    if (games.theirs === 'private') kids.push(ui.note(t('soc.private')));
    if (!hit.length) kids.push(ui.head(t('soc.none'), ''));
    if (both.length) kids.push(ui.sec(t('soc.both')), ...both.slice(0, LIMIT).map(row));
    const left = mine.slice(0, Math.max(10, LIMIT - both.length));
    if (left.length) kids.push(ui.sec(t('soc.mine')), ...left.map(row));
    if (left.length < mine.length) kids.push(ui.note(t('soc.moreGames', { n: left.length })));
    return page(kids);
  }

  // ---- the invitation
  async function loadCheck(p, r) {
    const my = ++ticket;
    check = null; checkFail = false; session = false; text = ''; check0 = r;
    ui.redraw();
    try { const c = await api.socialCheck(p.key, r.id); if (my !== ticket) return; check = c; text = inviteText(c); }
    catch (e) { console.error(e); if (my !== ticket) return; checkFail = true; }
    ui.redraw();
  }
  function facts(c) {
    const v = c.verdict, out = [];
    if (v.kind === 'noConsole') out.push(t('soc.d.noConsole'));
    if (v.kind === 'unknown') out.push(c.url ? t('soc.d.unknown') : t('soc.d.noData'));
    if (v.kind === 'limited' && v.note) out.push(t('soc.d.note', { s: v.note }));
    if (v.kind === 'together' && v.note) out.push(t('soc.d.more', { s: v.note }));
    if (v.account != null) out.push(v.account ? t('soc.d.account', { a: v.account }) : t('soc.d.accountAny'));
    if (c.better) out.push(t('soc.d.better', { p: storeName(c.mine) }));
    out.push(t('soc.d.pair', { a: storeName(c.mine), b: storeName(c.friend) }));
    if (c.has != null) out.push(t(c.has ? 'soc.d.has' : 'soc.d.hasNot'));
    return out.join(' ');
  }

  function invitePage(p) {
    const page = (kids) => ({ title: check ? check.title : check0 ? check0.title : '', sub: t('soc.for', { n: p.name }), kids });
    if (checkFail) return page([ui.head(t('soc.checkFail'), ''), ui.row(t('fr.retry'), '', () => loadCheck(p, check0), { key: 'retry' })]);
    if (!check) return page([ui.head(t('soc.checking'), '')]);
    const c = check, v = c.verdict, to = p.accounts.find((a) => a.platform === c.friend && a.id === c.friendId), n = to ? platformName(to.platform) : '';
    const kids = [
      ui.head(t('soc.v.' + v.kind, { p: storeName(v.store || c.mine) }), facts(c)),
      h('p', { class: 'fr-inv', 'aria-label': t('soc.text') }, text),
    ];
    const send = async (action) => { if (!(await copyText(text))) return; toast(t(action ? 'soc.copiedOpen' : 'soc.copied'), 6000); if (action) ui.open(to, action); };
    if (to && to.canChat) kids.push(ui.row(t('soc.copyOpen', { p: n }), t('soc.sendHint'), () => send('chat'), { main: true, key: 'send' }));
    else if (to && to.canClient) kids.push(ui.row(t('soc.copyApp', { p: n }), t('soc.sendHint'), () => send('client'), { main: true, key: 'send' }));
    kids.push(ui.row(t('soc.copyOnly'), '', () => send(null), { main: !(to && (to.canChat || to.canClient)), key: 'copy' }));
    kids.push(ui.row(t('soc.edit'), '', async () => { const x = await askText({ title: t('soc.editAsk'), value: text, lines: 4, maxLength: 500, okLabel: t('lo.save') }); if (x) { text = x; ui.redraw(); } }, { key: 'edit' }));
    if (c.mine === 'steam' && c.friend === 'steam' && !session) {
      kids.push(ui.row(t('soc.session'), t('soc.sessionHint'), async () => {
        let l = null;
        try { l = await api.socialSession(c.copy); } catch (e) { console.error(e); }
        if (!l) { toast(t('soc.noSession'), 6000); return; }
        session = true; text = inviteText(c, l); toast(t('soc.sessionOk')); ui.redraw();
      }, { key: 'session' }));
    }
    const tile = gameById(c.copy);
    if (tile && c.installed) kids.push(ui.row(t('soc.play'), t('soc.playHint', { p: storeName(c.mine) }), () => { set({ friendsFrom: null, overlay: null }); playCopy(tile.id, { ...tile, id: c.copy, source: c.mine, installed: true, away: false }); }, { key: 'play' }));
    if (c.mine === 'steam' && c.friend === 'steam') kids.push(ui.note(t('soc.overlayHint')));
    if (c.url) kids.push(ui.note(t('soc.d.src')));
    return page(kids);
  }

  return {
    render: (kind, p) => ({ person, ask, games: gamesPage, invite: invitePage })[kind](p),
    forget: () => { ticket++; games = null; gamesFor = null; check = null; query = ''; },
  };
}
