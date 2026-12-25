// Top line: text tabs (Games, Store) with a gliding underline, the Library heading, search / fullscreen / settings buttons and the clock.
import { h, ico } from '../dom.js';
import { api } from '../ipc.js';
import { unitPx } from '../scale.js';
import { state, settingsFrom, set, feature, isChild } from '../state.js';
import { clockText } from '../util.js';
import { t } from '../i18n.js';
import { openFriends } from '../friends.js';
import { openDownloads, topDownloads } from '../downloads.js';
import { openCouch } from './couch.js';
import { offerDot } from './places.js';
import { everySeen } from './quiet.js';
import { leftSign } from './timeleft.js';

export function toggleFullscreen(force) {
  const f = typeof force === 'boolean' ? force : !state.fullscreen;
  set({ fullscreen: f, settings: { ...state.settings, startFullscreen: f } });
  return api.windowSetFullscreen(f).catch(() => {});
}

export function mountTopbar(root) {
  const line = h('i', { class: 'tab-line' });
  const tabs = h('nav', { class: 'tabs', 'aria-label': t('top.sections') }, line);
  const heading = h('h1', { class: 'heading' }, t('lib.title'));
  const clock = h('button', { class: 'clock', type: 'button', title: t('couch.title'), onclick: () => openCouch() }, clockText());
  const fsBtn = h('button', { class: 'round-btn', type: 'button', onclick: () => toggleFullscreen() }, ico('fullscreen'));
  const fr = h('button', { class: 'round-btn friends-btn', type: 'button', hidden: true, onclick: () => openFriends() }, ico('friends'), h('b', { class: 'cnt', hidden: true }));
  const bell = h('button', { class: 'round-btn bell', type: 'button', hidden: true, onclick: () => settingsFrom('notifications') }, ico('bell'), h('i', { class: 'dot', 'aria-hidden': 'true' }));
  const dlBar = h('i');
  const dlLine = h('span', { class: 'dl-line', 'aria-hidden': 'true' }, dlBar);
  const dl = h('button', { class: 'round-btn dl-btn', type: 'button', hidden: true, onclick: () => openDownloads() }, ico('download'), dlLine, h('span', { class: 'dot', hidden: true }));
  const gear = h('button', { class: 'round-btn bell', type: 'button', 'aria-label': t('set.title'), title: t('set.title'), onclick: () => set({ overlay: 'settings', ...(offerDot() ? { overlayAt: { page: 'menu', key: 'offer' } } : { settingsPage: 'root' }) }) }, ico('settings'), h('i', { class: 'dot', hidden: true, 'aria-hidden': 'true' }));
  const offSign = h('span', { class: 'net-off', role: 'img', 'aria-label': t('couch.net.offline'), title: t('couch.net.offline'), hidden: true }, ico('netoff'));
  const right = h('div', { class: 'top-right' },
    leftSign(),
    dl,
    fr,
    bell,
    h('button', { class: 'round-btn', type: 'button', dataset: { find: '1' }, 'aria-label': t('top.search'), onclick: () => set({ overlay: 'search' }) }, ico('search')),
    feature('windowed') ? fsBtn : null,
    gear,
    offSign,
    clock);
  root.append(tabs, heading, right);

  const middles = new Map();   // screen -> the middle of its tab: measuring it on every change of screen forced the layout of the screen that opens
  function moveLine() {
    const a = tabs.querySelector('.tab.active'), id = a && a.dataset.screen;
    if (a && !middles.has(id) && tabs.offsetWidth) middles.set(id, a.offsetLeft + a.offsetWidth / 2);
    if (!middles.has(id)) { line.style.opacity = 0; return; }
    line.style.opacity = 1;
    line.style.transform = `translate3d(${middles.get(id) - 28 * unitPx()}px, 0, 0)`;
  }
  const measure = () => { middles.clear(); moveLine(); };
  const TABS = [{ id: 'home', label: t('tab.games') }, ...(isChild() ? [] : [{ id: 'store', label: t('tab.store') }])];
  for (const x of TABS) {
    tabs.append(h('button', { class: 'tab', type: 'button', dataset: { screen: x.id }, onclick: () => set({ screen: x.id }) },
      x.label, x.id === 'store' ? h('i', { class: 'dot', hidden: true, 'aria-hidden': 'true' }) : null));
  }
  function render() {
    for (const b of tabs.querySelectorAll('.tab')) {
      const on = b.dataset.screen === state.screen;
      b.classList.toggle('active', on);
      b.setAttribute('aria-current', on ? 'true' : 'false');
      const dot = b.querySelector('.dot');
      if (dot) { dot.hidden = !state.storeBadge; b.setAttribute('aria-label', state.storeBadge ? t('tab.store') + ' ' + t('tab.storeNew') : t('tab.store')); }
    }
    fr.hidden = !state.friends.enabled;
    fr.querySelector('.cnt').hidden = !state.friends.inGame;
    fr.querySelector('.cnt').textContent = state.friends.inGame || '';
    fr.setAttribute('aria-label', state.friends.inGame ? t('top.friendsIn', { n: state.friends.inGame }) : t('top.friends'));
    const d = topDownloads();
    const asks = state.prompts.length > 0;
    dl.hidden = !d.n && !asks;
    dl.querySelector('.dot').hidden = !asks;
    dl.setAttribute('aria-label', asks ? t('pr.top') : d.part == null ? t('dl.title') : t('dl.top', { p: Math.round(d.part * 100) }));
    dlLine.hidden = d.part == null;
    if (d.part != null) dlBar.style.transform = `scaleX(${d.part})`;
    gear.querySelector('.dot').hidden = !offerDot();
    offSign.hidden = !state.offline;
    bell.hidden = !state.notes.unread;
    bell.setAttribute('aria-label', t('top.notes', { n: state.notes.unread }));
    fsBtn.setAttribute('aria-label', state.fullscreen ? t('top.window') : t('top.fullscreen'));
    fsBtn.firstChild.innerHTML = ico(state.fullscreen ? 'windowed' : 'fullscreen').innerHTML;
    tabs.inert = state.screen !== 'home' && state.screen !== 'store';
    heading.inert = state.screen !== 'library';
    right.inert = state.screen === 'page' || state.screen === 'storepage';
    requestAnimationFrame(moveLine);
  }
  everySeen(() => { clock.textContent = clockText(); }, 15000);
  window.addEventListener('resize', () => requestAnimationFrame(measure));
  document.fonts && document.fonts.ready.then(measure);
  render();
  return render;
}
