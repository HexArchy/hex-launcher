// Settings > Accounts > Sign-in transfer: the switch, a code to show or to type, what is left to sign in to, and the linked computers.
// The backend (signins.rs) never hands out a key; the code of the open request is the only secret that reaches this page.
import { t } from '../i18n.js';
import { api, onSigninShareChanged } from '../ipc.js';
import { state, isChild } from '../state.js';
import { sourceName } from '../util.js';
import { accountSignIn } from '../actions.js';
import { xboxSignIn, loadFriendsCfg } from '../friends.js';
import { askText } from './ask.js';
import { openMenu } from './menu.js';
import { lostRows } from './lost.js';
import { toast } from './toast.js';
import { dateText } from './backuprows.js';
import { folderName, pickCloud } from './cloudpick.js';

const ERRORS = ['noFolder', 'noWrite', 'noVault', 'wrongCode', 'damaged', 'expired', 'clock', 'gone', 'newer', 'nothing', 'network', 'inHex', 'otherProfile', 'failed'];
const key = (e) => { const k = String((e && e.message) || e); return ERRORS.includes(k) ? k : 'failed'; };
export const signinError = (e) => t('sg.e.' + key(e));

const names = (l) => l.map((x) => sourceName(x.store || x)).join(', ');
const nameOf = (x) => x.label || 'PC';

/** `rl` = the settings row list; `show(page)` opens a settings page; `isPage(p)` says whether it is the open one; `rerender()` redraws it. */
export function createSigninPage({ rl, show, isPage, rerender }) {
  let s = null, busy = false, sending = false;
  let lost = false, reading = false, turn = 0;   // lost: the last look at the state failed
  const visible = () => state.overlay === 'settings' && isPage('signins');

  /** What happened since the last look, in one line: a request, or an answer that came in. */
  function tell(old, now) {
    if (!old) return;
    const req = now.asks.find((a) => !old.asks.some((b) => b.id === a.id));
    if (req && !visible()) toast(t('sg.toastReq', { name: nameOf(req) }), 8000);
    const link = now.links.find((l) => !l.gave && !old.links.some((m) => m.id === l.id));
    if (!link) return;
    toast(link.items.length ? t('sg.got', { list: names(link.items) }) : t('sg.gotNone'), 7000);
    if (link.items.some((i) => i.store === 'xbox')) loadFriendsCfg();
  }
  function take(n) { const old = s; s = n; tell(old, n); }

  async function load() {
    if (isChild()) return;
    const my = ++turn;
    reading = true;
    if (lost) rerender();   // tried again: the row says so
    let bad = false;
    try { const n = await api.signinShareStatus(); if (my === turn) take(n); } catch (e) { console.error(e); bad = true; }
    if (my !== turn) return;   // a newer answer is there or on its way
    reading = false; lost = bad;
    rerender();
  }
  onSigninShareChanged(() => { if (!busy) load(); });
  // the first look, so that a request that comes later is told apart from one that was there
  setTimeout(() => { if (!s) load(); }, 4000);

  async function act(call) {
    if (busy) return;
    busy = true; rerender();
    try { take(await call()); turn++; lost = reading = false; } catch (e) { console.error(e); toast(signinError(e), 7000); }
    busy = false; rerender();
  }

  const setFolder = (path, on) => act(async () => { if (on) await api.signinShareEnable(true); return api.signinShareFolder(path, t('sg.pick')); });
  const chooseFolder = (at, on = false) => pickCloud({ at: rl.el(at), offers: s.suggestions, folder: s.folder, title: t('sg.pick'), choose: (p) => setFolder(p, on) });
  const flip = () => (s.enabled || s.folder ? act(() => api.signinShareEnable(!s.enabled)) : chooseFolder('on', true));

  const auto = () => s.offer.filter((o) => o.byItself), hand = () => s.offer.filter((o) => !o.byItself);
  const offerText = () => (s.offer.length ? [auto().length && t('sg.auto', { list: names(auto()) }), hand().length && t('sg.hand', { list: names(hand()) })].filter(Boolean).join(' ') : t('sg.none'));

  async function answer(a) {
    const code = await askText({ title: t('sg.codeTitle', { name: nameOf(a) }), hint: offerText() + ' ' + t('sg.codeAsk'), placeholder: 'XXXX-XXXX-XXXX', okLabel: t('sg.send'), maxLength: 20 });
    if (!code) return;
    sending = true;
    await act(async () => {
      const r = await api.signinShareGive(a.id, code);
      toast([t('sg.sent'), r.byItself.length && t('sg.auto', { list: names(r.byItself) }), r.byHand.length && t('sg.hand', { list: names(r.byHand) })].filter(Boolean).join(' '), 9000);
      return r.status;
    });
    sending = false; rerender();
  }
  const answerMenu = (a) => openMenu(rl.el('ask-' + a.id), [{ label: t('sg.enter'), run: () => answer(a) }, { label: t('sg.ignore'), run: () => act(() => api.signinShareIgnore(a.id)) }], { title: t('sg.req', { name: nameOf(a) }) });

  function linkMenu(l) {
    const out = l.gave && !l.leaving && l.items.length > 0;
    openMenu(rl.el('link-' + l.id), [{ label: t('ask.cancel'), run: () => {} }, { label: t(out ? 'sg.unlink' : 'sg.forget'), run: () => act(() => api.signinShareUnlink(l.id)) }],
      { title: t(out ? 'sg.unlinkAsk' : 'sg.forgetAsk', { name: nameOf(l) }), full: true });
  }

  const signIn = async (store) => { await (store === 'xbox' ? xboxSignIn() : accountSignIn(store)); load(); };
  const linkText = (l) => (l.leaving ? t('sg.leaving') : t(l.gave ? 'sg.gave' : 'sg.took', { list: l.items.length ? names(l.items) : t('sg.nothing'), d: dateText(l.at) }));

  const accountRow = () => ({ key: 'signins', kind: 'nav', icon: 'friends', label: t('set.cat.signins'), desc: t('sg.rowHint'), value: s ? t(s.enabled && s.asks.length ? 'sg.asksN' : s.enabled ? 'sg.on' : 'sg.off') : lost ? t('set.partFail') : '', run: () => show('signins') });

  return {
    load,
    /** The Accounts page with the row of the transfer: last, or on top while another computer waits for an answer. */
    withRow: (rows) => { const row = accountRow(); return s && s.enabled && s.asks.length ? [rows[0], row, ...rows.slice(1)] : [...rows, row]; },
    page: () => {
      const bad = lost ? lostRows(t('sg.lost'), load, reading) : [];
      if (!s) return lost ? bad : [{ key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];
      const rows = [
        { key: 'intro', kind: 'info', label: t('sg.intro') },
        ...bad,
        { key: 'on', kind: 'toggle', label: t('sg.switch'), desc: t('sg.switchHint'), on: s.enabled, run: flip },
      ];
      if (s.enabled) {
        rows.push({ key: 'folder', kind: 'action', chev: true, label: t('sg.folder'), desc: s.folder ? folderName(s.suggestions, s.folder) : t('sg.folderNone'), run: () => chooseFolder('folder') });
        if (s.note) rows.push({ key: 'note-now', kind: 'info', label: signinError(s.note) });
        if (sending) rows.push({ key: 'sending', kind: 'info', label: t('sg.sending') });
        else s.asks.forEach((a) => rows.push({ key: 'ask-' + a.id, kind: 'action', chev: true, label: t('sg.req', { name: nameOf(a) }), desc: t('sg.reqHint'), run: () => answerMenu(a) }));
        if (s.pending) {
          rows.push({ key: 'code', kind: 'status', label: s.pending.code, desc: t('sg.codeHint', { d: dateText(s.pending.until) }) });
          rows.push({ key: 'cancel', kind: 'action', label: t('sg.cancel'), run: () => act(() => api.signinShareCancel()) });
        } else if (s.folder) rows.push({ key: 'bring', kind: 'action', label: t('sg.ask'), desc: t('sg.askHint'), value: busy && !sending ? t('set.d.working') : '', run: () => act(() => api.signinShareAsk()) });
        if (s.todo.length) {
          rows.push({ key: 'h-todo', kind: 'head', label: t('sg.todo') });
          s.todo.forEach((i) => rows.push({ key: 'todo-' + i.store, kind: 'action', lead: i.store, label: sourceName(i.store), desc: i.name || '', value: t('acc.signIn'), run: () => signIn(i.store) }));
          rows.push({ key: 'todo-all', kind: 'action', label: t('sg.todoAll'), run: () => act(() => api.signinShareSkip(null)) });
        }
        if (s.links.length) {
          rows.push({ key: 'h-links', kind: 'head', label: t('sg.links') });
          s.links.forEach((l) => rows.push({ key: 'link-' + l.id, kind: 'action', chev: true, label: nameOf(l), desc: linkText(l), run: () => linkMenu(l) }));
        }
        if (!s.pending) rows.push({ key: 'offer', kind: 'info', quiet: true, label: s.offer.length ? t('sg.offer', { text: offerText() }) : offerText() });
      }
      rows.push({ key: 'note', kind: 'info', quiet: true, label: t('sg.note') });
      return rows;
    },
  };
}
