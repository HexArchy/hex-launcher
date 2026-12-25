// Setup wizard. One decision per screen; every step can be skipped. Three ways through the same steps:
// first start = only what the first game needs (language, launchers, preparing); "more" = accounts and friends, offered later by one row of the menu
// (parts/places.js) until both pages were seen; again from Settings = all of them.
import { h, ico, enter } from '../dom.js';
import { api } from '../ipc.js';
import { state, set, subscribe, isOnboarded, launcherGameCount } from '../state.js';
import { patchSettings, installComponent, cancelComponent, loadComponents, loadAccounts, copyDetectionReport } from '../actions.js';
import { loadFriendsCfg, setFriendsCfg, switchFriends, loadSteamKey, askSteamKey } from '../friends.js';
import { friendPlatforms } from '../parts/friendplats.js';
import { accountModel, runAccountAction, accountsSig, sortAccounts, usesStore } from '../parts/accounts.js';
import { openMenu } from '../parts/menu.js';
import { toast } from '../parts/toast.js';
import { setupRow } from '../getlauncher.js';
import { say } from '../parts/a11y.js';
import { facetMark } from '../parts/mark.js';
import { createBring } from '../parts/wizbring.js';
import { toggleFullscreen } from '../parts/topbar.js';
import { launcherMark } from '../parts/launchermark.js';
import { sourceName, plainError, LAUNCHER_ORDER, OPTIONAL_LAUNCHERS, NOT_A_STORE, byLauncherOrder, gamesCountText } from '../util.js';
import { t, loadLang, lang } from '../i18n.js';
import { LANGS, langInfo } from '../langs.js';

const AI = 'realesrgan';
const KNOWN = LAUNCHER_ORDER;
const NS = 'http://www.w3.org/2000/svg';

function svg(inner, view = '0 0 100 100', cls = '') {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', view); if (cls) s.setAttribute('class', cls);
  s.setAttribute('aria-hidden', 'true'); s.innerHTML = inner;
  return s;
}
const hexMark = () => facetMark('wz-mark');

export function mountWizard(root) {
  const bg = h('div', { class: 'wz-bg', 'aria-hidden': 'true' }, h('i', { class: 'a' }), h('i', { class: 'b' }));
  const body = h('div', { class: 'wz-body' });
  root.append(bg, body);

  let order = [], step = 'welcome', bootLang = lang(), nav = [], fr = 0, fc = 0;
  let playnite = null;                           // null = unknown, else PlayniteInfo
  let det = null, detBusy = false;               // LauncherDetection[] from detect_launchers (a real scan)
  let pn = { phase: 'idle', n: 0 };              // idle | busy | done | fail
  let prepStarted = false;
  let aiNote = null;                             // 'cancelled' after the user stopped a download
  const draft = { language: null, disabled: new Set(), downloadArt: true, ai: false, fullscreen: false, autostart: false };
  const fd = { init: false, enabled: true, off: new Set(), seen: false, before: null };   // `before`: were friends on when the setup was opened. The friends step: applied in commit() only when the step was visited
  let bySofa = false, sofaFull = true;           // a first start done with a gamepad ends with one switch: full screen
  let lastSig = '';

  let mode = 'all';                              // first | more | all, see the top of the file
  /** Stores one can sign in to; one few people use only when there is a sign of it. Settings > Launchers and accounts has all cards. */
  const signable = () => state.accounts.filter((a) => a.canSignIn && !draft.disabled.has(a.source) && (!OPTIONAL_LAUNCHERS.includes(a.source) || usesStore(a)));
  const accountsStep = () => (!state.accounts.length || signable().length ? ['accounts'] : []);   // nothing read yet: the step waits for it
  const optional = () => [...(KNOWN.some((s) => !draft.disabled.has(s)) ? [...accountsStep(), 'friends'] : []), ...(playnite && playnite.found ? ['playnite'] : []), 'quality', 'window'];
  const rebuildOrder = () => { const second = bring.shown() ? ['bring'] : []; order = mode === 'first' ? ['welcome', ...second, ...(onlyOne() && step !== 'launchers' ? [] : ['launchers']), 'prepare'] : mode === 'more' ? [...accountsStep(), 'friends'] : ['welcome', ...second, 'launchers', ...optional(), 'prepare']; };
  /** One launcher with games: there is nothing to choose, so its step is left out of the first start (it is a switch in Settings). */
  const onlyOne = () => { const l = (det || []).filter(isHere); return !detBusy && l.length === 1 && !l[0].error && l[0].gameCount > 0; };
  const idx = () => order.indexOf(step);
  const seen = new Set();                        // the pages of "more" that were shown
  const saw = () => {
    if (mode !== 'more' || seen.has(step)) return;
    seen.add(step);
    if (order.every((x) => seen.has(x))) patchSettings({ setupOffer: '' });   // all of them: the row in the menu has done its work
  };
  const go = (to, animate = true) => {
    step = to; render(animate); saw();
    if (mode === 'more' && to === 'friends') loadFriendsCfg();
    if (to === 'prepare') startPrepare();
  };
  const next = () => { if (mode === 'more' && idx() === order.length - 1) finishMore(); else go(order[Math.min(order.length - 1, idx() + 1)]); };
  let bySearch = false;                          // "more", opened by a result of the search: it comes back by itself once this closes
  const toMenu = () => set(bySearch ? { overlay: null } : { overlay: 'settings', settingsPage: 'offer' });   // the focus is on its row again
  const prev = () => { if (idx() > 0) go(order[idx() - 1]); else if (mode === 'more') toMenu(); else if (canBack()) set({ overlay: null }); };
  const canBack = () => step !== 'prepare' && (idx() > 0 || mode === 'more' || isOnboarded());   // the very first screen and the last one have nowhere to go back to
  const comp = () => state.components[AI] || null;

  // ---- building blocks: every focusable has .wz-f, data-r (row for arrow keys) and data-k (stable key)
  const btn = (label, { primary = false, on, r = 'foot', k, cls = '' } = {}) =>
    h('button', { class: `wz-btn wz-f ringable${primary ? ' primary' : ''}${cls ? ' ' + cls : ''}`, type: 'button', 'data-r': r, 'data-k': k || label, onclick: on }, label);
  const sw = (on) => h('span', { class: 'sw' + (on ? ' on' : '') }, h('i'));
  const switchRow = ({ k, label, hintText, on, onToggle, lead, r, disabled = false }) => {
    const row = h('button', { class: 'wz-sw wz-f ringable' + (disabled ? ' dis' : ''), type: 'button', role: 'switch', 'aria-disabled': disabled ? 'true' : null, 'aria-checked': String(!!on), 'data-r': r || k, 'data-k': k,
      onclick: () => { if (disabled) return; const v = row.getAttribute('aria-checked') !== 'true'; row.setAttribute('aria-checked', String(v)); row.querySelector('.sw').classList.toggle('on', v); onToggle(v); } },
    lead || null,
    h('span', { class: 'tx' }, h('span', { class: 'l' }, label), hintText ? h('span', { class: 'd' }, hintText) : null),
    sw(on));
    return row;
  };
  // like switchRow, but the right side is an action ("Войти") instead of a switch
  const goRow = ({ k, label, hintText, on, lead, r, action, busy = false }) =>
    h('button', { class: 'wz-sw wz-f ringable', type: 'button', 'data-r': r || k, 'data-k': k, onclick: on },
      lead || null,
      h('span', { class: 'tx' }, h('span', { class: 'l' }, label), hintText ? h('span', { class: 'd' }, hintText) : null),
      h('span', { class: 'wz-go' + (busy ? ' busy' : '') }, action));
  const note = (text, cls = '') => h('p', { class: 'wz-note ' + cls }, text);
  const bar = (key, p, ind = false) => h('div', { class: 'wz-bar' + (ind ? ' ind' : ''), 'data-bar': key }, h('i', { style: `transform: scaleX(${Math.max(0, Math.min(1, p))})` }));
  const backBtn = () => btn(t('wz.back'), { on: prev, k: 'back' });
  // Skip on the friends step is a "no": nothing is read. On a re-run it just leaves the saved choice alone.
  const skipFriends = () => { if (isOnboarded()) fd.seen = false; else { fd.enabled = false; fd.seen = true; } next(); };
  const nextBtn = (primary = true) => btn(t(mode === 'more' && idx() === order.length - 1 ? 'wz.finish' : 'wz.next'), { primary, on: next, k: 'next' });

  const bring = createBring({ btn, switchRow, note, backBtn, nextBtn, next: () => next(), render: () => { if (state.overlay === 'wizard') { rebuildOrder(); render(false); } } });

  // ---- steps: each returns { title, text?, mark?, body: [], foot: [] }
  const steps = {
    welcome() {
      const cur = draft.language || lang();
      // the language the wizard began with, then the picked one or English; all others wait in a menu, so the screen stays the same with any number
      const shown = [...new Set([bootLang, cur !== bootLang ? cur : 'en'])];
      const choose = (k) => { draft.language = k; loadLang(k).then(() => { if (draft.language !== k || state.overlay !== 'wizard') return; render(false); toKey('lang-' + k); }); };
      const others = (e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu(null, LANGS.map(({ id: k, name }) => ({ label: name, check: cur === k, run: () => choose(k) })), { title: t('wz.w.lang'), at: { x: r.right + 14, y: r.top }, index: LANGS.findIndex((l) => l.id === cur) }); };
      return {
        mark: true, title: t('wz.w.title'), text: t(mode === 'first' ? 'wz.w.short' : 'wz.w.text'),
        body: [h('div', { class: 'wz-sub' }, t('wz.w.lang')),
          h('div', { class: 'wz-langs', role: 'radiogroup' }, shown.map((k) => h('button', {
            class: 'wz-lang wz-f ringable' + (cur === k ? ' sel' : ''), type: 'button', role: 'radio', 'aria-checked': String(cur === k), 'data-r': 'lang', 'data-k': 'lang-' + k, onclick: () => choose(k),
          }, h('span', { lang: k }, langInfo(k).name), cur === k ? ico('check') : null)),
          h('button', { class: 'wz-lang other wz-f ringable', type: 'button', 'aria-haspopup': 'menu', 'data-r': 'lang', 'data-k': 'lang-other', onclick: others }, h('span', null, t('wz.w.other')), ico('chevron')))],
        foot: [mode === 'first' ? null : btn(t('wz.skipAll'), { on: () => go('prepare'), cls: 'quiet', k: 'skipall' }), nextBtn()],
      };
    },

    bring: () => bring.step(),

    launchers() {
      const list = byLauncherOrder((det || []).filter((l) => l.source !== 'custom'));
      const foundL = list.filter((l) => l.installed || l.gameCount > 0);
      const found = foundL.map((l) => l.source);
      const missing = list.filter((l) => !found.includes(l.source) && !OPTIONAL_LAUNCHERS.includes(l.source) && !NOT_A_STORE.includes(l.source)).map((l) => sourceName(l.source));
      const scanning = detBusy && !found.length;
      // games of a launcher: every copy the scan found (the library folds a game found in two launchers into one tile)
      const count = (l) => Math.max(l.gameCount || 0, launcherGameCount(l.source, l.gameCount));
      const none = !scanning && !found.length;
      const setup = none && setupRow();   // the launcher that is being installed from here
      const empty = !detBusy && foundL.length > 0 && foundL.every((l) => count(l) === 0);
      const cols = foundL.length > 8 ? 3 : 2;   // more rows would push the buttons below the screen
      const rows = foundL.map((l, i) => {
        const s = l.source;
        const sub = l.error ? plainError(l.error) : gamesCountText(count(l));
        return switchRow({ k: 'l-' + s, r: 'g' + Math.floor(i / cols), label: sourceName(s), hintText: sub, on: !draft.disabled.has(s), lead: launcherMark(s),
          onToggle: (v) => { if (v) draft.disabled.delete(s); else draft.disabled.add(s); } });
      });
      return {
        title: t('wz.l.title'), text: t(none ? 'wz.l.none' : mode === 'first' ? 'wz.l.short' : 'wz.l.text'),
        focus: none && !state.games.length ? 'nl-install' : null,
        body: [
          scanning ? note(t('wz.l.scanning')) : null,
          none ? h('div', { class: 'wz-foot' }, btn(t('nl.install'), { primary: !state.games.length, on: () => noLauncher('installLauncher'), k: 'nl-install', r: 'nl' }), btn(t('cg.add'), { on: () => noLauncher('addGame'), k: 'nl-add', r: 'nl' })) : null,
          setup ? h('p', { class: 'wz-note', role: 'status', 'data-setup': '' }, `${setup.title}: ${setup.own.text}`) : null,
          none && state.games.length ? note(t('nl.have', { n: gamesCountText(state.games.length) }), 'quiet') : null,
          rows.length ? h('div', { class: 'wz-rows' + (rows.length > 3 ? ' two' : '') + (cols === 3 ? ' three' : '') + (foundL.length > 9 ? ' dense' : '') }, rows) : null,
          mode !== 'first' && !scanning && missing.length && found.length ? note(t('wz.l.missing', { list: missing.join(', ') }), 'quiet') : null,
          // launchers, but not one game: the report says where they were looked for
          empty ? h('div', { class: 'wz-keyhow' }, btn(t('wz.l.report'), { on: copyDetectionReport, k: 'report', r: 'report', cls: 'quiet' })) : null,
        ],
        foot: [backBtn(), none ? btn(t('wz.l.rescan'), { on: detect, k: 'rescan', cls: 'quiet' }) : null, nextBtn(!none || state.games.length > 0)],
      };
    },

    accounts() {
      const list = sortAccounts(signable());
      const card = (a, i) => {
        const m = accountModel(a);
        const main = m.actions.find((x) => x.role === 'main');
        // one button per card; a signed-in account has nothing urgent, so its actions wait behind "Change"
        const signedIn = main && main.id === 'sync';
        const mk = (label, on) => btn(label, { on, r: 'a' + (i >> 1), k: `a-${a.source}-main`, cls: 'small tiny' });
        const more = (e) => { const el = e.currentTarget; openMenu(el, m.actions.map((x) => ({ label: x.label, run: () => runAccountAction(a, x.id, el) })), { title: m.name, align: 'right' }); };
        const line = m.sub && m.tone === 'warn' && a.state !== 'expired' ? m.sub : m.status;   // one line per card: the cards keep one height
        return h('div', { class: 'wz-acc' + (m.tone ? ' ' + m.tone : '') },
          launcherMark(a.source),
          h('span', { class: 'tx' },
            h('span', { class: 'n' }, h('span', { class: 'nm' }, m.name), m.beta ? h('em', { class: 'beta' }, t('acc.beta')) : null),
            h('span', { class: 's', title: line }, m.tone === 'ok' ? ico('check') : null, h('span', { class: 'st' }, line))),
          h('span', { class: 'acts' }, signedIn ? mk(t('hint.change'), more) : main ? mk(main.label, () => runAccountAction(a, main.id)) : null));
      };
      return {
        title: t('wz.a.title'), text: t('wz.a.text'), wide: true,
        body: [
          list.length ? h('div', { class: 'wz-accs' }, list.map(card)) : note(t(state.accLost === null ? 'store.loading' : 'acc.none'), 'quiet'),
          state.accLost ? h('div', { class: 'wz-keyhow' }, btn(t('cat.retry'), { on: loadAccounts, k: 'again', r: 'again', cls: 'quiet' })) : null,
          mode === 'more' && playnite && playnite.found ? h('div', { class: 'wz-rows' }, goRow({ k: 'pn', label: t('wz.p.title'), hintText: pnText(), action: pn.phase === 'fail' ? t('wz.p.retry') : pn.phase === 'idle' ? t('wz.p.do') : '', busy: pn.phase === 'busy', on: () => { if (pn.phase !== 'done') doImport(); } })) : null,
          h('p', { class: 'wz-priv' }, ico('lock'), t('acc.privacy') + (list.some((a) => a.source === 'itch') ? ' ' + t('acc.itchPlain') : ''))],
        foot: [backBtn(), nextBtn()],
      };
    },

    friends() {
      const c = state.friendsCfg;
      if (!c) loadFriendsCfg();
      if (!fd.keyAsked) { fd.keyAsked = true; loadSteamKey(); }
      const plats = c ? c.platforms : [];
      if (c && !fd.init) {   // first run: on by default when something is connected; a re-run shows what is really set
        fd.init = true;
        fd.enabled = isOnboarded() ? c.enabled : plats.some((p) => p.connected);
        fd.off = new Set(plats.filter((p) => !p.on).map((p) => p.platform));
      }
      if (mode === 'more') {   // one switch, as it is set now, and a press counts at once: Back is a way out like "Done"; platforms are rows of Settings > Friends, the Steam key of Settings > Accounts
        const can = plats.some((p) => p.connected);
        return {
          title: t('wz.f.title'), text: t('wz.f.text'), wide: true,
          body: [h('div', { class: 'wz-rows' }, switchRow({ k: 'f-master', label: t('wz.f.master'), hintText: t(can || !c ? 'wz.f.masterHint' : order.includes('accounts') ? 'wz.f.need' : 'fr.noAccHint'), on: can && c.enabled, disabled: !can, onToggle: (v) => switchFriends(v).then(() => { if (state.overlay === 'wizard') render(false); }) })), note(t('wz.f.short'), 'quiet')],
          foot: [backBtn(), nextBtn()],
        };
      }
      fd.seen = true;
      const list = c ? friendPlatforms(c) : [];
      // the same list as Settings > Друзья: the master switch, then one row per platform (icon, name, status, "Войти" or a switch)
      const rows = [
        switchRow({ k: 'f-master', r: 'fm', label: t('wz.f.master'), hintText: t('wz.f.masterHint'), on: fd.enabled, onToggle: (v) => { fd.enabled = v; } }),
        ...list.map((m, i) => (m.connected
          ? switchRow({ k: 'f-' + m.platform, r: 'fp' + (i >> 1), label: m.name, hintText: m.status, lead: launcherMark(m.platform),
            on: !fd.off.has(m.platform), onToggle: (v) => { if (v) fd.off.delete(m.platform); else fd.off.add(m.platform); } })
          : goRow({ k: 'f-' + m.platform, r: 'fp' + (i >> 1), label: m.name, hintText: m.status, lead: launcherMark(m.platform), action: m.actionLabel, busy: m.busy, on: async () => {
            const was = fd.enabled;
            await m.act();
            const now = state.friendsCfg && state.friendsCfg.platforms.find((p) => p.platform === m.platform);
            if (now && now.connected && !was) { fd.enabled = true; render(false); }   // signed in here: the friends are wanted
          } }))),
      ];
      // the optional Steam Web API key is for those who did not sign in to Steam; how to get one is said in Settings > Friends
      const needsKey = !plats.some((p) => p.platform === 'steam' && p.connected) || state.steamKeySet;
      const keyRow = goRow({ k: 'f-key', r: 'fkey', label: t('wz.f.key'), hintText: state.steamKeySet ? t('wz.f.keySet') : t('wz.f.keyHint'), lead: launcherMark('steam'), action: state.steamKeySet ? t('wz.f.keyChange') : t('wz.f.keyEnter'), on: async () => {
        await askSteamKey();
        if (state.steamKeySet) fd.enabled = true;   // a key was saved here: the friends are wanted
        render(false);
      } });
      return {
        title: t('wz.f.title'), text: t('wz.f.text'), wide: true,
        body: [
          h('div', { class: 'wz-rows fr' }, [...rows, ...(needsKey ? [keyRow] : [])]),
          note(t('wz.f.local'))],
        foot: [backBtn(), btn(t('wz.skip'), { on: skipFriends, k: 'skip', cls: 'quiet' }), nextBtn()],
      };
    },

    playnite() {
      const done = pn.phase === 'done', busy = pn.phase === 'busy', fail = pn.phase === 'fail';
      return {
        title: t('wz.p.title'), text: t('wz.p.text'),
        body: [
          h('ul', { class: 'wz-ul' }, ['wz.p.games', 'wz.p.time', 'wz.p.covers'].map((k) => h('li', null, ico('check'), t(k)))),
          note(pnText(), fail ? 'warn' : ''),
          busy ? bar('pn', 0, true) : null,
        ],
        foot: done ? [backBtn(), nextBtn()]
          : [backBtn(), btn(t('wz.p.skip'), { on: next, k: 'skip', cls: 'quiet' }), btn(fail ? t('wz.p.retry') : t('wz.p.do'), { primary: true, on: doImport, k: 'import' })],
      };
    },

    quality() {
      const c = comp();
      const busy = c && c.state === 'downloading', ready = c && c.state === 'ready', failed = c && c.state === 'failed';
      const mb = c && c.sizeBytes ? Math.round(c.sizeBytes / 1048576) : 45;
      const noVulkan = !!(state.env && state.env.vulkan === false);
      let status = null;
      if (draft.ai && !noVulkan) {
        if (busy) status = h('div', { class: 'wz-status' }, bar('ai', c.progress), h('div', { class: 'wz-line' }, h('span', { 'data-pct': 'ai' }, t('wz.q.busy', { p: Math.round(c.progress * 100) })),
          btn(t('wz.q.cancel'), { on: () => { draft.ai = false; aiNote = 'cancelled'; cancelComponent(AI); render(false); }, r: 'ai', k: 'cancel', cls: 'small' })));
        else if (ready) status = h('div', { class: 'wz-status ok' }, h('div', { class: 'wz-line' }, h('span', null, ico('check'), t('wz.q.ready'))));
        else if (failed) status = h('div', { class: 'wz-status bad' }, h('div', { class: 'wz-line' }, h('span', null, t('wz.q.failed') + ' ' + plainError(c.error)),
          btn(t('wz.q.retry'), { on: () => installComponent(AI), r: 'ai', k: 'retry', cls: 'small' })));
      } else if (aiNote === 'cancelled') status = h('div', { class: 'wz-status' }, h('div', { class: 'wz-line' }, h('span', null, t('wz.q.cancelled'))));
      return {
        title: t('wz.q.title'), text: t('wz.q.text'),
        body: [h('div', { class: 'wz-rows' },
          switchRow({ k: 'steam', label: t('wz.q.steam'), hintText: t('wz.q.steamHint'), on: draft.downloadArt, onToggle: (v) => { draft.downloadArt = v; } }),
          switchRow({ k: 'ai', label: t('wz.q.ai'), hintText: noVulkan ? t('set.p.noVulkan') : t('wz.q.aiHint', { mb }), on: draft.ai && !noVulkan, disabled: noVulkan,
            onToggle: (v) => {
              draft.ai = v; aiNote = null;
              const cc = comp();
              if (v && !(cc && cc.state === 'ready')) installComponent(AI);
              else if (!v && cc && cc.state === 'downloading') { aiNote = 'cancelled'; cancelComponent(AI); }
              render(false);
            } }),
          status)],
        foot: [backBtn(), nextBtn()],
      };
    },

    window() {
      const tile = (full) => h('button', { class: 'wz-tile wz-f ringable' + (draft.fullscreen === full ? ' sel' : ''), type: 'button', role: 'radio', 'aria-checked': String(draft.fullscreen === full),
        'data-r': 'mode', 'data-k': full ? 'full' : 'window', onclick: () => { draft.fullscreen = full; draft.winPicked = true; render(false); } },
      svg(full ? '<rect x="4" y="4" width="152" height="92" rx="8" fill="rgba(255,255,255,.9)"/><rect x="18" y="62" width="70" height="8" rx="4" fill="rgba(0,0,0,.35)"/><rect x="18" y="76" width="44" height="6" rx="3" fill="rgba(0,0,0,.2)"/>'
        : '<rect x="4" y="4" width="152" height="92" rx="8" fill="none" stroke="rgba(255,255,255,.35)" stroke-width="3"/><rect x="30" y="20" width="100" height="62" rx="7" fill="rgba(255,255,255,.9)"/><rect x="30" y="20" width="100" height="10" rx="5" fill="rgba(0,0,0,.28)"/>', '0 0 160 100', 'pic'),
      h('span', { class: 'n' }, t(full ? 'wz.win.full' : 'wz.win.window'), draft.fullscreen === full ? ico('check') : null),
      h('span', { class: 'd' }, t(full ? 'wz.win.fullHint' : 'wz.win.windowHint')));
      return {
        title: t('wz.win.title'), text: t('wz.win.text'),
        body: [h('div', { class: 'wz-tiles', role: 'radiogroup' }, tile(true), tile(false)),
          h('div', { class: 'wz-rows' }, switchRow({ k: 'auto', label: t('wz.win.auto'), hintText: t('wz.win.autoHint'), on: draft.autostart, onToggle: (v) => { draft.autostart = v; } }))],
        foot: [backBtn(), nextBtn()],
      };
    },

    prepare() {
      const p = state.prepare || { phase: 'idle', done: 0, total: 0, label: null, offline: false, error: null };
      const ready = p.phase === 'done';
      const games = state.games.filter((g) => !g.hidden).length;
      const scanning = p.phase === 'idle' || p.phase === 'scanning';
      const artOn = state.settings.downloadArt;
      const scanRow = h('div', { class: 'wz-prog' }, h('div', { class: 'l' }, t(scanning ? 'wz.r.scan' : 'wz.r.scanned')),
        bar('scan', scanning ? (p.phase === 'scanning' && p.total > 0 ? p.done / p.total : 0) : 1, scanning && !(p.phase === 'scanning' && p.total > 0)),
        h('div', { class: 'v', 'data-pct': 'scan' }, scanning ? (p.label || '') : t('wz.r.found', { n: games })));
      const artDet = p.phase === 'art' && p.total > 0;
      const artRow = h('div', { class: 'wz-prog' }, h('div', { class: 'l' }, t(artOn && p.phase === 'art' && !p.offline ? 'wz.r.art' : 'wz.r.arts')),
        bar('art', ready ? 1 : artDet ? p.done / p.total : 0, artOn && p.phase === 'art' && !artDet),
        h('div', { class: 'v', 'data-pct': 'art' }, !artOn ? t('wz.r.artOff') : (artDet || (ready && p.total > 0)) ? t('wz.r.artN', { done: p.done, total: p.total }) : ''));
      const none = ready && !games && !p.error;
      return {
        mark: true, title: t(none ? 'home.empty' : ready ? 'wz.r.doneTitle' : 'wz.r.title'), text: none ? null : t(ready ? (padHere() ? 'wz.r.donePad' : 'wz.r.doneText') : 'wz.r.text'),
        body: [ready ? foundSummary() : h('div', { class: 'wz-progs' }, scanRow, artRow),   // what was counted there stands in the summary
          sofa() ? h('div', { class: 'wz-rows' }, switchRow({ k: 'sofa', label: t('wz.win.full'), hintText: t('wz.win.fullHint'), on: sofaFull, onToggle: (v) => { sofaFull = v; } })) : null,
          ready && !none && mode === 'first' ? note(t('wz.r.later'), 'quiet') : null,
          ready && !none && mode === 'first' ? note(t('wz.r.kids'), 'quiet') : null,
          p.offline ? note(t('wz.r.offline'), 'quiet') : null,
          p.error ? note(t('wz.r.error', { e: plainError(p.error) }), 'warn') : null],
        foot: [btn(t('wz.r.open'), { primary: true, on: finish, k: 'finish' })],
      };
    },
  };

  /** Asked once, only of a person with a gamepad in hand whose Hex is still a window. It stays when a mouse is touched afterwards. */
  function sofa() {
    if (step !== 'prepare' || mode !== 'first' || state.fullscreen || draft.fullscreen) return false;
    if (state.input === 'pad') bySofa = true;
    return bySofa;
  }
  const padHere = () => [...(navigator.getGamepads ? navigator.getGamepads() : [])].some((g) => g && g.connected);

  /** What the first run found, at a glance: launchers with their game counts, signed-in accounts. */
  function foundSummary() {
    const ls = byLauncherOrder(state.launchers.filter((l) => l.source !== 'custom' && l.gameCount > 0 && !draft.disabled.has(l.source)));
    const accs = sortAccounts(state.accounts.filter((a) => a.state === 'signedIn')).map((a) => sourceName(a.source));
    const line = (label, value) => h('div', { class: 'wz-sum-l' }, h('span', { class: 'k' }, label), value);
    return h('div', { class: 'wz-sum' },
      // at most six chips; the rest as one "+N" so the step never grows past the screen
      ls.length ? line(t('wz.s.games'), h('span', { class: 'wz-chips' },
        ls.slice(0, 6).map((l) => h('span', { class: 'wz-chip' }, launcherMark(l.source), h('span', null, `${sourceName(l.source)} · ${l.gameCount}`))),
        ls.length > 6 ? h('span', { class: 'wz-chip rest' }, `+${ls.length - 6}`) : null)) : null,
      mode === 'first' ? null : line(t('wz.s.accounts'), h('span', { class: 'v' }, accs.length ? accs.join(', ') : t('wz.s.noAccounts'))));
  }

  const noLauncher = (act) => import('../parts/nolauncher.js').then((m) => m[act]()).catch((e) => console.error(e));

  // ---- actions
  const isHere = (l) => l.source !== 'custom' && (l.installed || l.gameCount > 0);
  /** The library knows a launcher this step does not: it was installed just now, here or by hand. Looked for once per change. */
  let hereSig = '';
  function lookAgain() {
    const now = state.launchers.filter(isHere).map((l) => l.source).join();
    if (step !== 'launchers' || !det || detBusy || det.some(isHere) || !now || now === hereSig) return;
    hereSig = now;
    detect();
  }
  async function detect() {
    if (detBusy) return;
    const waited = !det;   // the first search of this start, not one the person asked for
    detBusy = true; render(false);
    try { det = await api.detectLaunchers(); }
    catch (e) { console.error(e); det = det || []; }
    detBusy = false;
    if (state.overlay !== 'wizard') return;
    // "Next" was pressed before the search ended: the step was only the wait for it
    if (step === 'launchers' && waited && mode === 'first' && onlyOne()) { rebuildOrder(); go('prepare'); } else if (step === 'launchers') render(!det.some(isHere));   // nothing found: the focus goes to "Install a launcher"
    else if (step === 'welcome') render(false);   // the number of steps
  }

  const pnText = () => (pn.phase === 'done' ? t('wz.p.done', { n: pn.n }) : t({ busy: 'wz.p.busy', fail: 'wz.p.fail' }[pn.phase] || 'wz.p.safe'));
  async function doImport() {
    if (pn.phase === 'busy') return;
    pn = { phase: 'busy', n: 0 }; render(false);
    try { const r = await api.importPlaynite(); pn = { phase: 'done', n: (r && r.imported) || 0 }; }
    catch (e) { console.error(e); pn = { phase: 'fail', n: 0 }; }
    if (state.overlay === 'wizard') render(false);
  }

  async function commit() {
    const c = comp();
    const patchObj = mode === 'more' ? {} : {   // two pages about accounts and friends change nothing else
      setupDone: true, downloadArt: draft.downloadArt, autostart: draft.autostart,
      disabledSources: [...draft.disabled], aiUpscale: !!(draft.ai && c && c.state === 'ready'),
    };
    if (draft.winPicked) patchObj.startFullscreen = draft.fullscreen;   // big-screen mode is fullscreen too: that alone is no choice
    if (draft.language) patchObj.language = draft.language;
    if (mode === 'first') patchObj.setupOffer = 'new';
    else if (mode === 'all' && fd.seen) patchObj.setupOffer = '';   // the whole setup was walked: nothing is left to offer
    if (Object.keys(patchObj).length) await patchSettings(patchObj);
    if (fd.seen) {   // the friends step was visited: its choices are applied now (nothing is read before this)
      const cfg = state.friendsCfg;
      const any = !!cfg && cfg.platforms.some((p) => p.connected), on = fd.enabled && any;
      for (const p of cfg ? cfg.platforms : []) if (p.connected && p.on === fd.off.has(p.platform)) await setFriendsCfg({ platform: p.platform, on: !fd.off.has(p.platform) });
      // switching off deletes the friends: never only because no account answers now (an expired sign-in) or the answer is not here yet
      // a sign-in on this very page switched them on: its text about invitations is agreed to all the same. Who had them on before is asked by the
      // first invitation (an older Hex had a "no" to them)
      if ((any || !fd.enabled) && (!cfg || cfg.enabled !== on || (on && !cfg.social && fd.before === false))) await switchFriends(on);
    }
    if (patchObj.autostart && !state.settings.autostart) toast(t(state.settings.autostartBlocked ? 'auto.blocked' : 'toast.autostartFail'));
    if (draft.winPicked && draft.fullscreen !== state.fullscreen) toggleFullscreen(draft.fullscreen);
  }

  async function startPrepare() {
    if (prepStarted) return;
    prepStarted = true;
    set({ prepare: null });
    await commit();
    try { const p = await api.startPreparation(); if (p && !(state.prepare && state.prepare.phase === 'done')) set({ prepare: p }); }
    catch (e) { console.error(e); set({ prepare: { phase: 'done', done: 0, total: 0, label: null, offline: false, error: String(e) } }); }
  }

  async function finishMore() {
    set({ overlay: null, ...(bySearch ? {} : { screen: 'home' }) });
    await commit();
  }

  async function finish() {
    const full = sofa() && sofaFull;
    set({ overlay: null });
    if (full) await toggleFullscreen(true);
    if (lang() !== bootLang) location.reload();
  }

  // ---- rendering
  let told = null;   // the title a reader knows: the focus is on "Next" again after every step and says nothing of it
  function render(animate = true) {
    rebuildOrder();
    if (!order.includes(step)) { step = step === 'accounts' ? 'friends' : order[0]; saw(); }   // the accounts came and none can be signed in to: on, not back to the start
    state.wizardBack = canBack();
    const keyBefore = nav[fr] && nav[fr][fc] ? nav[fr][fc].dataset.k : null;
    const c = steps[step]();
    const kids = [
      h('div', { class: 'wz-step' }, t('wz.step', { i: idx() + 1, n: order.length })),
      c.mark ? hexMark() : null,
      h('h1', { class: 'wz-title' }, c.title),
      c.text ? h('p', { class: 'wz-text' + (c.wide ? ' wide' : '') }, c.text) : null,
      ...(c.body || []),
      h('div', { class: 'wz-foot' }, ...(c.foot || [])),
    ].filter(Boolean);
    body.replaceChildren(...kids);
    collect(keyBefore, animate);
    if (c.focus && (animate || !nav.flat().some((e) => e.dataset.k === keyBefore))) toKey(c.focus);
    if (animate) enter(kids);
    lastSig = sig();
    if (told !== null && told !== c.title) say([c.title, c.text].filter(Boolean).join('. '));
    told = c.title;
  }

  function collect(keepKey, animate) {
    const groups = new Map();
    for (const el of body.querySelectorAll('.wz-f')) {
      const r = el.dataset.r || 'foot';
      if (!groups.has(r)) groups.set(r, []);
      groups.get(r).push(el);
    }
    const foot = groups.get('foot'); groups.delete('foot');   // the footer row is always last
    nav = [...groups.values(), ...(foot ? [foot] : [])];
    nav.forEach((row, r) => row.forEach((el, c) => { el.onpointerenter = () => { fr = r; fc = c; paint(); }; }));
    let found = false;
    if (!animate && keepKey) nav.forEach((row, r) => row.forEach((el, c) => { if (el.dataset.k === keepKey) { fr = r; fc = c; found = true; } }));
    if (!found) { fr = Math.max(0, nav.length - 1); const row = nav[fr] || []; fc = Math.max(0, row.findIndex((e) => e.classList.contains('primary'))); }
    paint();
  }
  /** Moves the marked place to the control with this key. */
  function toKey(key) {
    nav.forEach((row, r) => row.forEach((el, c) => { if (el.dataset.k === key) { fr = r; fc = c; } }));
    paint();
  }
  function paint() {
    nav.forEach((row, r) => row.forEach((el, c) => el.classList.toggle('is-focus', r === fr && c === fc)));
  }

  /** What changes the structure of the current step; progress ticks only patch bars in place. */
  function sig() {
    const c = comp(), p = state.prepare;
    return [step, sofa(), c && c.state, c && c.error, p && p.phase, !!(p && p.total > 0), p && p.offline, p && p.error, step === 'prepare' || step === 'launchers' ? state.libVer : 0, step === 'launchers' && state.launcherSetup ? state.launcherSetup.phase + state.launcherSetup.issue : '', pn.phase, detBusy, det && det.length, lang(), step === 'accounts' ? accountsSig(state.accounts) + state.accLost : '', step === 'friends' ? JSON.stringify(state.friendsCfg) + accountsSig(state.accounts) + state.steamKeySet : ''].join('|');
  }
  function patch() {
    if (sig() !== lastSig) { render(false); return; }
    const c = comp();
    const barEl = body.querySelector('[data-bar="ai"] i');
    if (barEl && c) barEl.style.transform = `scaleX(${c.progress})`;
    const pct = body.querySelector('[data-pct="ai"]');
    if (pct && c) pct.textContent = t('wz.q.busy', { p: Math.round(c.progress * 100) });
    const su = body.querySelector('[data-setup]'), row = su && setupRow();
    if (row) su.textContent = `${row.title}: ${row.own.text}`;
    const p = state.prepare;
    if (step === 'prepare' && p && p.total > 0) {
      const which = p.phase === 'art' ? 'art' : p.phase === 'scanning' ? 'scan' : null;
      const fill = which && body.querySelector(`[data-bar="${which}"] i`);
      if (fill) fill.style.transform = `scaleX(${p.done / p.total})`;
      const v = which === 'art' && body.querySelector('[data-pct="art"]');
      if (v) v.textContent = t('wz.r.artN', { done: p.done, total: p.total });
      const lb = which === 'scan' && body.querySelector('[data-pct="scan"]');
      if (lb) lb.textContent = p.label || '';
    }
  }

  function open() {
    const s = state.settings;
    bootLang = lang(); told = null;
    draft.language = null; draft.disabled = new Set(s.disabledSources || []); draft.downloadArt = s.downloadArt !== false;
    draft.fullscreen = !!(state.fullscreen || s.startFullscreen); draft.winPicked = false; draft.autostart = !!s.autostart; draft.ai = !!s.aiUpscale;
    pn = { phase: 'idle', n: 0 }; prepStarted = false; aiNote = null; det = null; detBusy = false; hereSig = ''; bySofa = false; sofaFull = true;
    bySearch = state.wizardMore === 'search';
    mode = state.wizardMore ? 'more' : isOnboarded() || (state.wizardStart && !['launchers', 'prepare'].includes(state.wizardStart)) ? 'all' : 'first'; state.wizardMore = false;
    playnite = null; rebuildOrder(); step = order[0]; fr = fc = 0; seen.clear();
    fd.before = null; fd.init = false; fd.seen = false; fd.off = new Set();
    const first = state.wizardStart;
    if (state.wizardStart && order.includes(state.wizardStart)) step = state.wizardStart;
    state.wizardStart = null;
    set({ prepare: null });
    bring.find().then(() => { if (first === 'bring' && bring.shown()) go('bring'); });
    loadAccounts(); loadFriendsCfg().then(() => { fd.before = state.friendsCfg ? state.friendsCfg.enabled : null; });
    loadComponents().then(() => { const c = comp(); if (c && (c.state === 'downloading' || (c.state === 'ready' && !isOnboarded()))) draft.ai = true; if (step === 'quality') render(false); });
    api.detectPlaynite()
      .then((p) => { playnite = p && p.found ? p : { found: false }; rebuildOrder(); if (state.overlay === 'wizard') render(false); })
      .catch(() => { playnite = { found: false }; });
    render(true); saw();
    detect();
    requestAnimationFrame(() => root.classList.add('shown'));
  }

  subscribe((keys) => {
    if (keys.has('overlay')) {
      const on = state.overlay === 'wizard';
      root.hidden = !on;
      if (on) open(); else root.classList.remove('shown', 'at-once');
    } else if (state.overlay === 'wizard' && (keys.has('libVer') || keys.has('components') || keys.has('prepare') || keys.has('accounts') || keys.has('accLost') || keys.has('launcherSetup') || keys.has('input') || keys.has('friendsCfg'))) {
      patch(); lookAgain();
    }
  });

  return {
    command(cmd) {
      const row = nav[fr] || [];
      if (cmd === 'left') fc = Math.max(0, fc - 1);
      else if (cmd === 'right') fc = Math.min(row.length - 1, fc + 1);
      else if (cmd === 'up' || cmd === 'down') {
        const to = Math.max(0, Math.min(nav.length - 1, fr + (cmd === 'up' ? -1 : 1)));
        if (to !== fr) {
          fr = to;
          fc = fr === nav.length - 1 ? Math.max(0, nav[fr].findIndex((e) => e.classList.contains('primary'))) : Math.min(fc, nav[fr].length - 1);
        }
      } else if (cmd === 'accept') { const el = row[fc]; if (el) el.click(); return true; }
      else if (cmd === 'back') {
        if (!canBack()) return true;
        if (idx() > 0 || mode === 'more') prev(); else set({ overlay: null });
        return true;
      }
      paint();
      return true;
    },
  };
}
