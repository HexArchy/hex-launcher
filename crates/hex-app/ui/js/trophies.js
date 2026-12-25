// Trophies: shared pieces of the game page line, the details row and the overview screen.
// Data comes from hex-accounts/trophies.rs (Steam achievements with a PS5 rarity tier). Text goes in via textContent only.
// The cups are the only colour (muted bronze/silver/gold/platinum, css/trophies.css): the metal a PlayStation game gave its trophy, and platinum for a
// finished game. How rare a trophy is stands in words.
import { h, ico } from './dom.js';
import { api, imgUrl, onTrophiesChanged } from './ipc.js';
import { state, set } from './state.js';
import { t, steamLang, locale } from './i18n.js';
import { buzz } from './haptics.js';
import { toast } from './parts/toast.js';
import { onNetworkBack } from './offline.js';

export const TIERS = ['ultraRare', 'veryRare', 'rare', 'common'];
export const tierName = (tier) => t('tro.tier.' + tier);
/** A PlayStation trophy has the metal its game gave it, not a share of players. */
export const gradeName = (tier) => t('tro.grade.' + tier);
export const tlang = steamLang;

/** The cup in a metal (a platinum badge uses the same cup, larger). */
export const cup = (tier, cls = '') => { const e = ico('trophy', 'tcup tier-' + tier + (cls ? ' ' + cls : '')); return e; };

export const percentText = (p) => new Intl.NumberFormat(locale(), { maximumFractionDigits: 1, minimumFractionDigits: p < 10 ? 1 : 0 }).format(p);
/** "3,2% игроков · Ультраредкий" */
export const rarityText = (x) => (x.graded ? gradeName(x.tier) : x.rarity == null ? tierName(x.tier) : t('tro.rarity', { p: percentText(x.rarity) }) + ' · ' + tierName(x.tier));

/** The day a trophy was earned: "23 декабря", with the year only when it is another one. `month`: 'long' | 'short'. */
export const dayOf = (ts, month = 'long', now = new Date()) => { const d = new Date(ts * 1000); return d.toLocaleDateString(locale(), { day: 'numeric', month, ...(d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }) }); };

/** "23/50 · 46%" */
export const lineText = (g) => t('tro.line', { u: g.unlocked, n: g.total, p: g.percent });

/** The platinum badge: shown instead of a plain cup when every trophy of a game is earned. */
export const platinumBadge = () => h('span', { class: 'tpl' }, cup('platinum', 'big'), h('b', null, t('tro.platinum')));

// ---- one answer per game, kept until something changes (the backend has the disk cache)
const memo = new Map();   // `${id}|${lang}` -> Promise<GameTrophies | null>
const MEMO_MAX = 60;   // the lists of some games are long: the one looked at longest ago goes. As many as pages are remembered (views/page.js)
export function trophiesOf(id) {
  const k = id + '|' + tlang();
  let p = memo.get(k);
  memo.delete(k);   // asked for now: the youngest
  // a rejected read is not remembered: the next ask tries again (a real "no trophies" answer is null and stays)
  p ||= api.getTrophies(id, tlang()).catch(() => { if (memo.get(k) === p) memo.delete(k); return null; });
  memo.set(k, p);
  if (memo.size > MEMO_MAX) memo.delete(memo.keys().next().value);
  return p;
}
/** Forget the answers (all, or one game): after a session, a sign-in change or a scan step. */
export function forgetTrophies(id) {
  for (const k of [...memo.keys()]) if (!id || k.startsWith(id + '|')) memo.delete(k);
  set({ trophyVer: state.trophyVer + 1 });
}

/** The ids the user pinned in a game, in that order. */
export const PINS_MAX = 5;
export const pinsOf = (id) => api.getTrophyPins(id).then((x) => (Array.isArray(x) ? x : [])).catch((e) => { console.error(e); return []; });
/** The pinned trophies still to earn. An earned one leaves by itself. */
export const pinnedOf = (g, pins) => pins.map((p) => g.items.find((x) => x.id === p)).filter((x) => x && !x.unlocked);
/** Pins a trophy of `g`, or takes the pin off; the pins as they are now. */
export async function togglePinned(id, g, pins, x) {
  const now = pinnedOf(g, pins).map((y) => y.id);
  const next = now.includes(x.id) ? now.filter((p) => p !== x.id) : [...now, x.id];
  if (next.length > PINS_MAX) { toast(t('tro.pinsFull')); return pins; }
  try { await api.setTrophyPins(id, next); } catch (e) { console.error(e); toast(t('toast.saveFail')); return pins; }
  set({ trophyVer: state.trophyVer + 1 });   // the page behind names the next one
  return next;
}

/** A session ended and Steam has new unlocks: a quiet toast, and every view that shows trophies asks again. */
export function bindTrophyEvents() {
  onNetworkBack(() => forgetTrophies());
  onTrophiesChanged((e) => {
    if (!e) return;
    if (e.scan != null) { forgetTrophies(); return; }
    if (e.gameId) forgetTrophies(e.gameId);
    if (e.gained && e.gained.length) {
      buzz('trophy');
      const rest = (e.count || e.gained.length) - e.gained.length;
      toast(e.count > 1 ? t('toast.trophies', { n: e.count, g: e.gained.join(', ') + (rest > 0 ? ' ' + t('tro.more', { n: rest }) : '') }) : t('toast.trophy', { n: e.gained[0] }), 4200, { pop: true });
    }
  });
}

/** The same Steam icon on Steam's other CDNs (one host is often slow or blocked in some countries): the backend's address first. Other URLs pass through. */
const STEAM_ICON = /^https:\/\/[a-z0-9.-]+\.steamstatic\.com\/(?:steamcommunity\/public|community_assets)\/images\/apps\/(\d{1,10})\/([\w-]{1,80})\.(jpg|png)$/i;
export function iconMirrors(url) {
  const m = STEAM_ICON.exec(url || '');
  if (!m) return url ? [imgUrl(url)] : [];   // a file of RPCS3 comes through the backend
  const [, app, hash, ext] = m;
  const all = [
    url,
    `https://shared.fastly.steamstatic.com/community_assets/images/apps/${app}/${hash}.${ext}`,
    `https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/${app}/${hash}.${ext}`,
    `https://shared.akamai.steamstatic.com/community_assets/images/apps/${app}/${hash}.${ext}`,
    `https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/${app}/${hash}.${ext}`,
  ];
  return [...new Set(all)];
}

/** A trophy's picture always fills its square; a hidden locked one is blurred. The cup stands on it only where the game gave the trophy a metal. */
export function trophyIcon(x, cls = '') {
  const box = h('span', { class: 'ticon' + (x.unlocked ? '' : ' off') + (x.hidden && !x.unlocked ? ' secret' : '') + (cls ? ' ' + cls : '') });
  if (x.icon) {
    const srcs = iconMirrors(x.icon);
    let i = 0;
    const im = h('img', { src: srcs[0], alt: '', loading: 'lazy', decoding: 'async', draggable: 'false' });
    // a failing address: the next mirror; when none answers, only the cup stays
    im.addEventListener('error', () => { if (++i < srcs.length) im.src = srcs[i]; else im.remove(); });
    box.append(im);
  }
  if (x.graded) box.append(h('span', { class: 'tcorner' }, cup(x.tier)));
  return box;
}

export const trophyName = (x) => (x.name || t('tro.hidden'));
