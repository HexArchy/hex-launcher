// Settings > Phone: the switch, the QR code, the phones. The code is on screen only while this page is (docs/phone.md).
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { api, onPhone } from '../ipc.js';
import { state, onMac } from '../state.js';
import { qrSvg } from '../qr.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';
import { fmtLastPlayed } from '../util.js';
import { asParent } from '../family.js';

const CHECK_MS = 1000;

/** `rl` = the settings row list; `isPage(p)` says whether it is the open page; `rerender()` redraws it. */
export function createPhonePage({ rl, isPage, rerender }) {
  let s = null, busy = false, timer = 0, ends = 0;
  let first = true;   // the page was just opened: with no phone yet the code comes by itself
  const visible = () => state.overlay === 'settings' && isPage('phone');
  const windows = () => !!(s && s.networkSettings);

  const pic = h('div', { class: 'st-qr-pic', role: 'img' }), link = h('b'), code = h('b', { class: 'st-qr-code' });
  const steps = h('p'), or = h('p'), life = h('p', { class: 'quiet' });
  const block = h('div', { class: 'st-qr' }, pic, h('div', { class: 'st-qr-tx' }, steps, or, link, code, life));
  let drawn = '';
  function draw() {
    const at = s.addresses[0], key = at + s.code.code;
    pic.setAttribute('aria-label', t('phone.qr'));
    steps.textContent = t('phone.scan'); or.textContent = t('phone.orType'); life.textContent = t('phone.life');
    link.textContent = at; code.textContent = s.code.code.slice(0, 4) + '-' + s.code.code.slice(4);
    if (drawn !== key) { drawn = key; pic.replaceChildren(qrSvg(`http://${at}/#k=${s.code.code}`)); }
  }

  function take(n) {
    s = { devices: [], addresses: [], code: null, ...n };   // these three are missing until the phone side has started
    ends = s.code ? performance.now() + s.code.left * 1000 : 0;
    clearInterval(timer);
    // the code goes when the page is left or its time is over
    if (s.code) timer = setInterval(() => {
      if (!visible()) { clearInterval(timer); s.code = null; api.phoneCode(false).catch((e) => console.error(e)); } else if (performance.now() > ends) { clearInterval(timer); s.code = null; rerender(); }
    }, CHECK_MS);
  }
  const wants = () => s.enabled && s.net === 'on' && !s.code && !s.devices.length;

  async function load() {
    first = true;
    try {
      take(await api.phoneStatus());
      if (visible() && wants()) take(await api.phoneCode(true));
      first = false;
    } catch (e) { console.error(e); return false; }
    rerender();
    return true;
  }

  async function act(call) {
    if (busy) return;
    busy = true;
    try { take(await call()); } catch (e) { console.error(e); toast(t('toast.saveFail')); }
    busy = false;
    rerender();
  }
  const flip = () => act(async () => { const n = await api.phoneSetEnabled(!s.enabled); return n.enabled && n.net === 'on' && !n.devices.length ? api.phoneCode(true) : n; });

  onPhone('changed', async () => {
    if (!visible() || busy) return;
    try {
      take(await api.phoneStatus());
      // the network has just become private: the code is what one waits for
      if (first && wants()) take(await api.phoneCode(true));
    } catch (e) { console.error(e); }
    rerender();
  });

  const nameOf = (d) => d.name || t('phone.unnamed');
  /** With a child's profile here: which phones are a parent's is said once, with the PIN. */
  const hasKids = () => !!state.family && Object.keys(state.family.children).length > 0;
  const setAnswers = async (d) => { try { const n = await asParent(() => api.phoneAnswers(d.id, !d.answers)); if (n) { take(n); rerender(); } } catch (e) { console.error(e); toast(t('toast.saveFail')); } };
  const deviceMenu = (d) => (hasKids() ? openMenu(rl.el('d-' + d.id), [{ label: t('phone.answers'), check: !!d.answers, run: () => setAnswers(d) }, { label: t('phone.remove') + '…', sep: true, run: () => removeMenu(d) }], { title: nameOf(d) }) : removeMenu(d));
  const removeMenu = (d) => openMenu(rl.el('d-' + d.id), [{ label: t('ask.cancel'), run: () => {} }, { label: t('phone.remove'), run: () => act(() => api.phoneRemove(d.id)) }], { title: t('phone.removeAsk', { name: nameOf(d) }), full: true });

  function page() {
    const rows = [
      { key: 'intro', kind: 'info', label: t('phone.intro') },
      { key: 'on', kind: 'toggle', label: t('phone.switch'), desc: s.enabled ? '' : t('phone.offHint'), on: s.enabled, run: flip },
    ];
    // said before the question of the system comes
    if (!s.enabled) return [...rows, { key: 'fire', kind: 'info', label: t(windows() ? 'phone.fireWin' : onMac() ? 'phone.fireMac' : 'phone.fireLinux') }, { key: 'safe', kind: 'info', quiet: true, label: t('phone.safe') }];
    if (s.net === 'off') return [...rows, { key: 'wait', kind: 'info', quiet: true, label: t('store.loading') }];   // on, but still starting: 'changed' follows
    if (s.net === 'public') {
      rows.push({ key: 'net', kind: 'info', label: t('phone.public') });
      if (s.networkSettings) rows.push({ key: 'netgo', kind: 'action', label: t('phone.netOpen'), desc: t('phone.netOpenHint'), run: () => api.phoneNetworkSettings().catch((e) => { console.error(e); toast(t('phone.netFail')); }) });
    } else if (s.net !== 'on') rows.push({ key: 'net', kind: 'info', label: t(s.net === 'busy' ? 'phone.busy' : 'phone.none') });
    else if (s.code) { draw(); rows.push({ key: 'qr', kind: 'block', node: block }); }
    else if (s.full) rows.push({ key: 'full', kind: 'info', label: t('phone.full') });
    else rows.push({ key: 'add', kind: 'action', label: t(s.devices.length ? 'phone.add' : 'phone.showCode'), desc: t('phone.addHint'), run: () => act(() => api.phoneCode(true)) });
    if (s.devices.length) {
      rows.push({ key: 'h-dev', kind: 'head', label: t('phone.devices') });
      // with nothing to choose but removing, the row says so
      s.devices.forEach((d) => rows.push({ key: 'd-' + d.id, kind: 'action', ...(hasKids() ? { chev: true } : { danger: true }), label: nameOf(d), desc: (d.here ? t('phone.here') : t('phone.seen', { d: fmtLastPlayed(d.seen) })) + (d.answers && hasKids() ? '  ·  ' + t('phone.answersOn') : ''), run: () => deviceMenu(d) }));
    }
    // for who waits for a phone to connect, not beside one that already has
    if (s.net === 'on' && (s.code || !s.devices.length)) rows.push({ key: 'help', kind: 'info', quiet: true, label: t(windows() ? 'phone.helpWin' : 'phone.help') + (s.knowsPublic ? '' : ' ' + t('phone.unknown')) });
    return rows;
  }

  return { load, page, ready: () => !!s };
}
