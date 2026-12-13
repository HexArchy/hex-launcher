// Trophies: shared pieces of the game page line, the details row and the overview screen.
// The data is the backend's (hex-accounts/trophies.rs): Steam achievements with a PS5 rarity tier. Text goes in via textContent only.
// The tier glyphs are the one place with colour: muted bronze / silver / gold / platinum tones (css/trophies.css). Everything else is white and grey.
import { h, ico } from './dom.js';
import { api, onTrophiesChanged } from './ipc.js';
import { state, set } from './state.js';
import { t, lang, locale } from './i18n.js';
import { buzz } from './haptics.js';
import { toast } from './parts/toast.js';

export const TIERS = ['ultraRare', 'veryRare', 'rare', 'common'];
export const tierName = (tier) => t('tro.tier.' + tier);
export const tlang = () => (lang() === 'ru' ? 'russian' : 'english');

/** The cup in the colour of a tier (a platinum badge uses the same cup, larger). */
export const cup = (tier, cls = '') => { const e = ico('trophy', 'tcup tier-' + tier + (cls ? ' ' + cls : '')); return e; };

export const percentText = (p) => new Intl.NumberFormat(locale(), { maximumFractionDigits: 1, minimumFractionDigits: p < 10 ? 1 : 0 }).format(p);
/** "3,2% игроков · Ультраредкий" */
export const rarityText = (x) => (x.rarity == null ? tierName(x.tier) : t('tro.rarity', { p: percentText(x.rarity) }) + ' · ' + tierName(x.tier));

/** "23/50 · 46%" */
export const lineText = (g) => t('tro.line', { u: g.unlocked, n: g.total, p: g.percent });

/** The platinum badge: shown instead of a plain cup when every trophy of a game is earned. */
export const platinumBadge = () => h('span', { class: 'tpl' }, cup('platinum', 'big'), h('b', null, t('tro.platinum')));

// ---- one answer per game, kept until something changes (the backend has the disk cache)
const memo = new Map();   // `${id}|${lang}` -> Promise<GameTrophies | null>
export function trophiesOf(id) {
  const k = id + '|' + tlang();
  if (!memo.has(k)) {
    // a rejected read is not remembered: the next ask tries again (a real "no trophies" answer is null and stays)
    const p = api.getTrophies(id, tlang()).catch(() => { if (memo.get(k) === p) memo.delete(k); return null; });
    memo.set(k, p);
  }
  return memo.get(k);
}
/** Forget the answers (all, or one game): after a session, a sign-in change or a scan step. */
export function forgetTrophies(id) {
  for (const k of [...memo.keys()]) if (!id || k.startsWith(id + '|')) memo.delete(k);
  set({ trophyVer: state.trophyVer + 1 });
}

/** A session ended and Steam has new unlocks: a quiet toast, and every view that shows trophies asks again. */
export function bindTrophyEvents() {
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

/** A trophy's picture: always fills its square (cover); a hidden locked one is blurred. */
/** The same Steam icon on Steam's other CDNs (one host or path is often slow or failing from a given country): the address the
 *  backend gives first, then the others. Anything that is not a Steam achievement icon is used as it is. */
const STEAM_ICON = /^https:\/\/[a-z0-9.-]+\.steamstatic\.com\/(?:steamcommunity\/public|community_assets)\/images\/apps\/(\d{1,10})\/([0-9a-f]{40})\.(jpg|png)$/i;
export function iconMirrors(url) {
  const m = STEAM_ICON.exec(url || '');
  if (!m) return url ? [url] : [];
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
  box.append(h('span', { class: 'tcorner' }, cup(x.unlocked || !x.hidden ? x.tier : 'common')));
  return box;
}

export const trophyName = (x) => (x.name || t('tro.hidden'));
