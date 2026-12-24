// Settings > System and the pages below it: language, region and prices; how Hex starts; backups; privacy; the report of an error. The list of
// backups itself is in backuprows.js, the check for a new version in update.js, the temporary files in views/storage.js. Names and conditions of
// the rows: settingsindex.js. A child profile gets the language and the way Hex opens, nothing else of this.
import { state, feature, isChild } from '../state.js';
import { api } from '../ipc.js';
import { t, lang, cap } from '../i18n.js';
import { LANGS, langInfo } from '../langs.js';
import { normalize } from '../util.js';
import { REGION_CURRENCY } from '../regions.js';
import { saveShopSettings, loadRates, shopSources } from '../shop.js';
import { patchSettings, saveDiag, reportBug, copyDetectionReport, setAutostart } from '../actions.js';
import { loadFriendsCfg, setFriendsCfg } from '../friends.js';
import { setSocial } from '../social.js';
import { forgetOptional } from '../views/details.js';
import { openMenu } from './menu.js';
import { askText } from './ask.js';
import { toast } from './toast.js';
import { updateRows } from './update.js';
import { createBackupPages } from './backuprows.js';

// the store's countries: the ones first in the menu, then every country Steam prices in a known currency (hex-shop offers.rs STEAM_REGIONS)
const REGIONS = ['RU', 'KZ', 'UZ', 'BY', 'UA', 'TR', 'AR', 'US', 'DE', 'PL'];
const ALL_REGIONS = Object.keys(REGION_CURRENCY);
const CURRENCIES = ['RUB', 'USD', 'EUR', 'KZT', 'UZS', 'BYN', 'UAH', 'TRY'];   // first in the menu; the rest come from the CBR list
const regionName = (r) => { try { return new Intl.DisplayNames([lang()], { type: 'region' }).of(r); } catch { return r; } };
const currencyName = (c) => { let n = c; try { n = new Intl.DisplayNames([lang()], { type: 'currency' }).of(c); } catch { /* the code */ } return n === c ? c : `${cap(n)} (${c})`; };
const byName = (name) => (a, b) => name(a).localeCompare(name(b), lang());
const langName = (l) => (l === 'auto' ? t('set.lang.auto') : langInfo(l)?.name || l);
const shop = () => state.shopSettings || { region: 'RU', hideRiskySellers: true };

/**
 * A long list in the popup menu: "Search..." on top (types into the usual text box, works with the on-screen keyboard), then the frequent
 * choices, then everything by name. A search shows its matches in the same menu.
 */
function pickSearch(anchor, { title, first, all, name, current, pick }) {
  const item = (v) => ({ label: name(v), check: v === current, run: () => pick(v) });
  const rest = all.filter((v) => !first.includes(v)).sort(byName(name));
  const find = async () => {
    const q = await askText({ title, placeholder: t('set.shop.findHint') });
    if (!q) return;
    const n = normalize(q);
    const hits = [...first, ...rest].filter((v) => v && (normalize(name(v)).includes(n) || normalize(v) === n));
    openMenu(anchor, hits.length ? hits.map(item) : [{ label: t('set.shop.findNone'), run: find }], { title: q, align: 'right' });
  };
  openMenu(anchor, [{ label: t('set.shop.find') + '…', run: find }, ...first.map((v, i) => ({ ...item(v), sep: i === 0 })), ...rest.map((v, i) => ({ ...item(v), sep: i === 0 }))], { title, align: 'right' });
}

// ---- choices made of two settings that belong together: what is chosen now, and what a choice stores

/** Messages of the system. Game updates are only said together with the rest. */
export const noticesNow = (s, sh) => (!sh || !sh.notifyToast ? 'off' : s.notifyUpdates ? 'all' : 'some');
/** Keys of plati.ru. */
export const platiNow = (s) => (!shopSources(s).plati ? 'off' : s.hideRiskySellers !== false ? 'safe' : 'all');
/** Pictures from the internet. */
export const artNow = (s) => (s.downloadArt === false ? 'off' : s.artByTitle === false ? 'number' : 'title');
/** Invitations of friends. */
export const socialNow = (c) => (!c.social ? 'off' : c.announce ? 'card' : 'on');
/** One switch for the prices and the row of games of a store. An older Hex had two: while they differ, it is off and says what there is. */
export function storeNow(s, k) {
  const prices = !!shopSources(s)[k], games = (s.sources || {})[k] !== false && (k === 'gog' ? s.gogCatalog !== false : !!s.epicCatalog);
  return { on: prices && games, half: prices !== games ? (prices ? 'prices' : 'games') : '' };
}
export const storePatch = (s, k, on) => ({ sources: { ...(s.sources || {}), [k]: on }, [k + 'Catalog']: on });

const startMode = () => (state.settings.bigScreen ? 'big' : state.settings.startMinimized ? 'mini' : 'same');

/** `s`: what views/settings.js gives to a module of pages (parts/storepages.js says what). */
export function createSystemPages(s) {
  const { rl, show, rerender, part, partRow } = s;
  const bk = createBackupPages({ rl, show, isPage: (p) => s.current() === p, rerender });
  let extras = null, saves = null, busy = false, pn = null;   // pn: the library of Playnite on this PC, { phase, n }
  const loadExtras = () => part('net-extras', async () => { extras = await api.getExtrasSettings(); });
  const loadFriends = () => part('net-friends', async () => { await loadFriendsCfg(); return !!state.friendsCfg; });

  /** A row with a list of choices: [value, name, what it means]. */
  const choice = (key, now, list, pick, { title, note, ...row } = {}) => ({
    key, kind: 'action', chev: true, value: (list.find((x) => x[0] === now) || ['', ''])[1], ...row,
    run: () => openMenu(rl.el(key), list.map(([v, label, desc]) => ({ label, desc, check: v === now, run: () => { if (v !== now) pick(v); } })), { title, note, align: 'right', index: Math.max(0, list.findIndex((x) => x[0] === now)) }),
  });
  const nav = (p, value = '', desc = '') => ({ key: 'nav-' + p, kind: 'nav', desc, value, run: () => show(p) });   // named by settingsindex.js

  async function file(run) {
    if (busy) return;
    busy = true; rerender();
    try { await run(); } finally { busy = false; rerender(); }
  }
  const bugMenu = () => openMenu(rl.el('bug'), [
    { label: t('bug.write'), run: () => reportBug() },
    { label: t('bug.file'), run: () => file(saveDiag) },
    { label: t('set.l.report'), desc: t('set.l.reportHint'), run: copyDetectionReport },
  ], { title: t('bug.report'), note: t('bug.rowHint'), align: 'right' });

  const noticesRow = () => choice('notices', noticesNow(state.settings, state.shopSettings), ['off', 'some', 'all'].map((x) => [x, t('sys.toast.' + x), x === 'some' ? t('sys.toast.someHint') : '']), async (x) => {
    await saveShopSettings({ notifyToast: x !== 'off' });
    await patchSettings({ notifyUpdates: x === 'all' });
  }, { title: t('set.n.toast') });

  async function setExtras(patch) {
    try { extras = await api.setExtrasSettings(patch); forgetOptional(); } catch { console.error('extras settings rejected'); toast(t('toast.saveFail')); }
    rerender();
  }
  async function setSaves(on) {
    saves.autoAll = on; rerender();
    try { await api.savesSet({ autoAll: on }); } catch (e) { console.error(e); saves.autoAll = !on; toast(t('toast.saveFail')); rerender(); }
  }

  async function importPlaynite() {
    if (pn.phase === 'busy') return;
    pn = { phase: 'busy' }; rerender();
    try { const r = await api.importPlaynite(); pn = { phase: 'done', n: (r && r.imported) || 0 }; } catch (e) { console.error(e); pn = { phase: 'fail' }; }
    rerender();
  }
  const playniteText = () => (pn.phase === 'done' ? t('wz.p.done', { n: pn.n }) : t({ busy: 'wz.p.busy', fail: 'wz.p.fail' }[pn.phase] || 'wz.p.safe'));

  const pages = {
    system: () => [
      isChild() ? { ...nav('region', langInfo(lang())?.name), label: t('set.cat.language') } : nav('region', [langInfo(lang())?.name, regionName(shop().region)].filter(Boolean).join(', ')),
      nav('start', '', isChild() ? '' : t('sys.startHint')),
      nav('backups', bk.count(), t('sys.backupsHint')),
      nav('net', '', t('sys.netHint')),
      { key: 'bug', kind: 'action', chev: true, value: busy ? t('set.d.working') : '', run: bugMenu },
      ...updateRows(),
      ...(state.env && state.env.sandboxOff ? [{ key: 'sandbox', kind: 'info', label: t('set.sandboxOff') }] : []),
    ],

    region: () => {
      const now = state.settings.language || 'auto', cfg = shop(), own = REGION_CURRENCY[cfg.region] || '—';
      const store = (k) => {
        const { on, half } = storeNow(cfg, k);
        return { key: k, kind: 'toggle', on, desc: half ? t('sys.half.' + half) : k === 'epic' ? t('sys.epicHint') : '', run: () => saveShopSettings(storePatch(cfg, k, !on)) };
      };
      return [
        choice('lang', now, ['auto', ...LANGS.map((l) => l.id)].map((l) => [l, langName(l)]), (l) => patchSettings({ language: l }).then(() => location.reload()), { title: t('set.cat.language'), note: t('set.lang.note') }),
        { key: 'region', kind: 'action', chev: true, value: regionName(cfg.region),
          run: () => pickSearch(rl.el('region'), { title: t('set.shop.region'), first: REGIONS, all: ALL_REGIONS, name: regionName, current: cfg.region, pick: (r) => saveShopSettings({ region: r }) }) },
        { key: 'currency', kind: 'action', chev: true, desc: cfg.currency ? t('set.shop.currencyHint') : '', value: cfg.currency ? currencyName(cfg.currency) : t('set.shop.curAuto', { cur: own }),
          run: async () => {
            const rates = await loadRates();
            if (!rates || !rates.perRub) { toast(t('set.shop.curOffline')); return; }
            const all = ['RUB', ...Object.keys(rates.perRub)];
            pickSearch(rl.el('currency'), { title: t('set.shop.currency'), first: ['', ...CURRENCIES.filter((c) => all.includes(c))], all, name: (c) => (c ? currencyName(c) : t('set.shop.curAuto', { cur: own })),
              current: cfg.currency || '', pick: (c) => saveShopSettings({ currency: c }) });
          } },
        store('gog'), store('epic'),
        choice('plati', platiNow(cfg), ['off', 'safe', 'all'].map((x) => [x, t('sys.plati.' + x), x === 'safe' ? t('set.shop.riskyHint') : '']),
          (x) => saveShopSettings({ sources: { ...(cfg.sources || {}), plati: x !== 'off' }, ...(x === 'off' ? {} : { hideRiskySellers: x === 'safe' }) }), { title: t('sys.plati') }),
      ];
    },

    start: () => [
      { key: 'auto', kind: 'toggle', on: !!state.settings.autostart, run: () => setAutostart(!state.settings.autostart) },
      // the two ways to come up exclude each other, so they are one choice
      { key: 'start', kind: 'action', chev: true, value: t('set.w.start.' + startMode()),
        run: () => openMenu(rl.el('start'), [...['same', 'big', ...(isChild() ? [] : ['mini'])].map((x) => ({ label: t('set.w.start.' + x), check: startMode() === x, run: () => patchSettings({ bigScreen: x === 'big', ...(isChild() ? {} : { startMinimized: x === 'mini' }) }) })),
          ...(feature('padWatch') && !isChild() ? [{ label: t('set.w.bigPad'), sep: true, check: !!state.settings.bigScreenOnPad, run: () => patchSettings({ bigScreenOnPad: !state.settings.bigScreenOnPad }) }] : [])], { title: t('set.w.start'), align: 'right' }) },
      { key: 'tray', kind: 'toggle', desc: t('set.w.trayHint'), on: !!state.settings.tray, run: () => patchSettings({ tray: !state.settings.tray }) },
      noticesRow(),
      // without messages of the system there is still the line inside Hex
      { key: 'updates', kind: 'toggle', on: !!state.settings.notifyUpdates, run: () => patchSettings({ notifyUpdates: !state.settings.notifyUpdates }) },
    ],

    backups: () => bk.rows([
      ...(saves ? [{ key: 'saves', kind: 'toggle', desc: t('set.d.savesHint'), on: saves.autoAll, run: () => setSaves(!saves.autoAll) }] : []),
      ...partRow('backups', 'saves', t('set.d.saves')),
      ...(pn ? [{ key: 'playnite', kind: 'action', label: t('wz.p.title'), desc: playniteText(), value: pn.phase === 'fail' ? t('wz.p.retry') : '', run: importPlaynite }] : []),
    ]),

    net: () => {
      const c = state.friendsCfg, art = artNow(state.settings);
      return [
        ...(c ? [{ key: 'master', kind: 'toggle', desc: t('sys.friendsHint'), on: c.enabled, run: () => setFriendsCfg({ enabled: !c.enabled }) }] : partRow('net', 'net-friends', t('wz.f.master'))),
        ...(c && c.enabled ? [choice('social', socialNow(c), ['off', 'on', 'card'].map((x) => [x, t('sys.social.' + x), x === 'card' ? t('soc.setCardHint') : '']), (x) => setSocial({ on: x !== 'off', ...(x === 'off' ? {} : { announce: x === 'card' }) }), { title: t('soc.set'), note: t('soc.setNote'), desc: t('sys.socialHint') })] : []),
        choice('art', art, ['title', 'number', 'off'].map((x) => [x, t('sys.art.' + x), x === 'off' ? '' : t(`sys.art.${x}Hint`)]), (x) => patchSettings({ downloadArt: x !== 'off', ...(x === 'off' ? {} : { artByTitle: x === 'title' }) }),
          { title: t('sys.art'), desc: t('sys.artHint') }),
        ...(extras ? [{ key: 'hltb', kind: 'toggle', desc: t('sys.hltbHint'), on: !!extras.hltb, run: () => setExtras({ hltb: !extras.hltb }) }] : partRow('net', 'net-extras', t('set.x.hltb'))),
        { key: 'outside', kind: 'toggle', desc: t('set.d.outsideHint'), on: state.settings.noticeOutside, run: () => patchSettings({ noticeOutside: !state.settings.noticeOutside }) },
        { key: 'note', kind: 'info', quiet: true, label: t('sys.netNote') },
      ];
    },
  };

  return {
    pages: { ...pages, ...bk.pages },
    title: (id) => (id === 'restoreone' ? bk.title() : id === 'region' && isChild() ? t('set.cat.language') : ''),
    load: {
      system: () => (isChild() ? null : bk.load()),
      backups: () => Promise.all([bk.load(), part('saves', async () => { saves = await api.savesSettings(); }),
        api.detectPlaynite().then((p) => { if (p && p.found && !pn) pn = { phase: '' }; }).catch(() => {})]),
      net: () => Promise.all([loadFriends(), loadExtras()]),
    },
  };
}
