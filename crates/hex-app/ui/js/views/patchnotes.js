// The official update notes of a game, one post at a time (overlay): the game's picture behind, large type, Up / Down scrolls, Left / Right goes to
// the newer and the older post. The posts come as plain blocks from the backend (hex-shop/src/markup.rs) and go in via textContent.
import { h, ico, enter, reducedMotion } from '../dom.js';
import { state, set, subscribe, gameById } from '../state.js';
import { t, locale, plural, steamLang } from '../i18n.js';
import { imgUrl, api } from '../ipc.js';
import { heroSrc, devW } from '../parts/art.js';
import { openExternal } from '../shop.js';
import { sinceLast } from '../parts/leftoff.js';

let ctx = { id: null, posts: [], at: 0 };
/** Open the posts of game `id`, starting with number `at` (0 = the newest). */
export function openPatchNotes(id, posts, at = 0) {
  if (!posts || !posts.length) return;
  ctx = { id, posts, at };
  set({ overlay: 'patchnotes' });
}

/** Opens a game's notes by its id alone (addresses for design work and tests). */
export const openFor = (id, at) => api.getGameNews(id, steamLang()).then((posts) => openPatchNotes(id, posts, at));

const when = (ts) => new Date(ts * 1000).toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: 'numeric' }).replace(/\s*г\.$/, '');

const MANY = 10;   // the backend sends no more (hex-shop/src/news.rs), so there may be others behind them
const sinceText = (n) => (n >= MANY ? t('news.sinceMany', { n: n - 1, u: plural('news.sinceU', n - 1) }) : t('news.since', { n, u: plural('news.sinceU', n) }));

/** The blocks of a post as elements; list lines in a row share one list. */
export function blockNodes(blocks) {
  const out = [];
  let list = null;
  for (const b of blocks || []) {
    if (b.k !== 'li') list = null;
    if (b.k === 'li') {
      if (!list) out.push(list = h('ul', { class: 'pn-list' }));
      if (b.n > 9) list.classList.add('long');   // room for two digits
      list.append(h('li', { class: 'd' + (b.d || 0) }, h('i', { 'aria-hidden': b.n == null ? 'true' : null }, b.n == null ? '' : b.n + '.'), h('span', null, b.t)));
    } else if (b.k === 'h') out.push(h(b.l === 1 ? 'h2' : 'h3', null, b.t));
    else if (b.k === 'p') out.push(h('p', null, b.t));
    else if (b.k === 'q') out.push(h('blockquote', null, b.t));
    else if (b.k === 'img') {
      const im = h('img', { alt: '', draggable: 'false', decoding: 'async', loading: 'lazy', referrerpolicy: 'no-referrer', src: imgUrl(b.src) });
      im.addEventListener('error', () => im.remove());
      out.push(im);
    } else if (b.k === 'table') {
      out.push(h('table', null, b.rows.map((r, i) => h('tr', null, r.map((c) => h(b.head && i === 0 ? 'th' : 'td', null, c))))));
    }
  }
  return out;
}

export function mountPatchNotes(root) {
  const pic = h('img', { class: 'pn-pic', alt: '', draggable: 'false', hidden: true });
  pic.addEventListener('error', () => { pic.hidden = true; });
  const back = h('button', { class: 'st-back ringable', type: 'button', 'aria-label': t('set.back'), onclick: () => leave() }, ico('back'));
  const title = h('div', { class: 'pn-game' });
  const newer = h('button', { class: 'vbtn ringable', type: 'button', 'aria-label': t('news.newer'), title: t('news.newer'), onclick: () => go(-1) }, ico('back'));
  const older = h('button', { class: 'vbtn next ringable', type: 'button', 'aria-label': t('news.older'), title: t('news.older'), onclick: () => go(1) }, ico('back'));
  const nav = h('div', { class: 'pn-nav' }, newer, older);
  const web = h('button', { class: 'cbtn ringable', type: 'button', onclick: () => openExternal(ctx.posts[ctx.at].url) });
  const post = h('article', { class: 'pn-post', 'aria-live': 'polite' });
  const scroller = h('div', { class: 'pn-scroll' }, post);
  root.append(pic, h('i', { class: 'pn-scrim' }), scroller, back, title, nav);

  function leave() { set({ overlay: null }); }

  /** The text of a post that came without it (Riot's sites: a page for each post). Until then, and without an answer, its first words stand there. */
  const asked = new Set();
  function readOn(p) {
    if (asked.has(p)) return;
    asked.add(p);
    api.getGamePost(ctx.id, p.id, steamLang()).then((full) => {
      if (!full || full.more) return;
      Object.assign(p, full);
      if (open && ctx.posts[ctx.at] === p) fill(p);
    }).catch(() => {}).finally(() => { asked.delete(p); if (open) paint(); });
  }

  function draw() {
    const p = ctx.posts[ctx.at], g = gameById(ctx.id);
    const { n, here } = sinceLast(ctx.posts, g && g.lastPlayed);
    title.replaceChildren(h('span', null, g ? g.title : ''), ...(n ? [h('span', { class: 'pn-new' }, sinceText(n))] : []));
    top = [...(ctx.at === here ? [h('p', { class: 'pn-here' }, t('news.here', { date: when(g.lastPlayed) }))] : []), h('time', { class: 'pn-date' }, when(p.at)), h('h1', null, p.title)];
    if (p.more) readOn(p);
    fill(p);
    nav.hidden = ctx.posts.length < 2;
    newer.disabled = ctx.at === 0;
    older.disabled = ctx.at === ctx.posts.length - 1;
    clearTimeout(fix);
    scroller.scrollTop = 0;
    paint();
    enter([post], 0);
  }
  /** The title and what stands under it. */
  let top = [];
  function fill(p) {
    const g = gameById(ctx.id), site = p.from === 'riot';
    web.textContent = t(site ? 'news.site' : 'news.steam');
    web.classList.toggle('site', site);
    post.replaceChildren(...top, ...(p.more ? [h('p', null, p.lead)] : blockNodes(p.blocks)),
      h('footer', { class: 'pn-end' }, p.cut ? h('p', null, t(site ? 'news.cutSite' : 'news.cut')) : null, g && g.source !== 'steam' && !site ? h('p', null, t('news.steamCopy')) : null, web));
    paint();
  }
  function go(d) {
    const at = ctx.at + d;
    if (at < 0 || at >= ctx.posts.length) return;
    ctx.at = at;
    draw();
  }

  // the link is at the end of the text and has the focus once it is in view; until then the focus is on the way to the next post, so that
  // Accept never acts on something unseen. Nor does the link take the focus while the text is on its way: a second press on "older" would open the browser
  const webSeen = () => { const a = web.getBoundingClientRect(), b = scroller.getBoundingClientRect(); return a.height > 0 && a.bottom <= b.bottom + 1 && a.top >= b.top; };
  const target = () => (webSeen() && !asked.has(ctx.posts[ctx.at]) ? web : [older, newer].find((x) => !nav.hidden && !x.disabled) || back);
  const paint = () => { const at = state.input !== 'mouse' && target(); for (const x of [web, older, newer, back]) x.classList.toggle('focus', x === at); };
  scroller.addEventListener('scroll', paint, { passive: true });

  let fix = 0, to = null;
  function scrollBy(share) {
    const max = scroller.scrollHeight - scroller.clientHeight;
    to = Math.max(0, Math.min(max, (to ?? scroller.scrollTop) + share * scroller.clientHeight));
    const smooth = !reducedMotion();
    scroller.scrollTo({ top: to, behavior: smooth ? 'smooth' : 'auto' });
    clearTimeout(fix);
    fix = setTimeout(() => { if (to != null) scroller.scrollTop = to; to = null; paint(); }, smooth ? 420 : 0);
  }
  const jump = (top) => { clearTimeout(fix); to = null; scroller.scrollTop = top; paint(); };
  scroller.addEventListener('wheel', () => { clearTimeout(fix); to = null; }, { passive: true });

  let open = false;
  subscribe((keys) => {
    if (keys.has('input') && open) paint();
    if (!keys.has('overlay')) return;
    const on = state.overlay === 'patchnotes';
    if (on === open) return;
    open = on;
    root.hidden = !on;
    if (!on) { root.classList.remove('shown'); clearTimeout(fix); to = null; post.replaceChildren(); pic.removeAttribute('src'); return; }
    const g = gameById(ctx.id), src = g && (heroSrc(g) || imgUrl(g.cover, devW()));
    pic.hidden = !src;
    if (src) pic.src = src;
    draw();
    requestAnimationFrame(() => { root.classList.add('shown'); paint(); });
  });

  return {
    command(cmd) {
      switch (cmd) {
        case 'up': scrollBy(-0.35); return true;
        case 'down': scrollBy(0.35); return true;
        case 'pageLeft': scrollBy(-0.85); return true;
        case 'pageRight': scrollBy(0.85); return true;
        case 'first': jump(0); return true;
        case 'last': jump(scroller.scrollHeight); return true;
        case 'left': go(-1); return true;
        case 'right': go(1); return true;
        case 'accept': target().click(); return true;
        case 'back': leave(); return true;
        default: return true;
      }
    },
  };
}
