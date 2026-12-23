// The PS5-style row list shared by Settings and the game "Управление игрой" screen: keyed rows that are patched in place
// (switches animate, focus survives live updates). Row: { key, kind, label, desc, value, thumb (picture; `letter` stands in until there is one) | lead (launcher id) | avatar (Steam account), on, chev, sub, bar, run }.
// kinds: nav | action | toggle | radio | account | info (not focusable) | head (section title, not focusable).
import { h, ico, enter } from '../dom.js';
import { launcherMark } from './launchermark.js';
import { avatarEl } from '../steam.js';
import { reveal } from '../nav.js';

const focusable = (r) => r.kind !== 'info' && r.kind !== 'status' && r.kind !== 'head';

let filter = null;
/** Rows left out everywhere. The public demo uses it for what a web page cannot do (site/demo/demo/pc.js). */
export const filterRows = (fn) => { filter = fn; };

export function createRows(list) {
  let rows = [], fIdx = [], fi = 0, sig = '';
  const els = new Map();   // key -> element

  const rowOf = (el) => rows.find((x) => x.key === el.dataset.key);
  const focusKeyIdx = (key) => fIdx.findIndex((x) => rows[x].key === key);

  function build() {
    const el = h('button', { class: 'st-row ringable', type: 'button' },
      h('span', { class: 'st-lead' }), h('span', { class: 'st-tx' }, h('span', { class: 'st-l' }), h('span', { class: 'st-d' })),
      h('span', { class: 'st-v' }), h('span', { class: 'st-more', 'aria-hidden': 'true' }, ico('dots')), h('span', { class: 'sw' }, h('i')), h('span', { class: 'st-ck' }, ico('check')), h('span', { class: 'st-go' }, ico('chevron')),
      h('span', { class: 'st-bar' }, h('i')));
    el.addEventListener('click', () => { const i = focusKeyIdx(el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rowOf(el); rr && rr.run && rr.run(); });
    el.querySelector('.st-more').addEventListener('click', (e) => { e.stopPropagation(); const i = focusKeyIdx(el.dataset.key); if (i >= 0) { fi = i; paint(); } const rr = rowOf(el); rr && rr.more && rr.more(); });
    el.addEventListener('pointerenter', () => { const i = focusKeyIdx(el.dataset.key); if (i >= 0) { fi = i; paint(); } });
    return el;
  }

  function fill(el, r) {
    el.dataset.key = r.key;
    el.dataset.kind = r.kind;
    el.classList.toggle('sub', !!r.sub);
    el.classList.toggle('sub2', r.sub === 2);   // a second level (Settings > Launchers > Third-party > Minecraft > ...)
    el.classList.toggle('open', !!r.open);
    el.querySelector('.st-l').textContent = r.label || '';
    const d = el.querySelector('.st-d'); d.textContent = r.desc || ''; d.hidden = !r.desc;
    const lead = el.querySelector('.st-lead');
    const leadKey = r.thumb ? 'img:' + r.thumb : r.letter ? 'ph:' + r.letter : r.lead || (r.avatar ? 'av:' + r.avatar.steamId + ':' + (r.avatar.avatar ? r.avatar.avatar.length : 0) : '');
    if (leadKey && lead.dataset.src !== leadKey) { lead.replaceChildren(r.thumb ? h('img', { class: 'st-thumb', src: r.thumb, alt: '' }) : r.letter ? h('span', { class: 'st-thumb ph', 'aria-hidden': 'true' }, r.letter) : r.avatar ? avatarEl(r.avatar) : launcherMark(r.lead)); lead.dataset.src = leadKey; }
    lead.hidden = !leadKey;
    const v = el.querySelector('.st-v'); v.textContent = r.value || ''; v.hidden = !r.value;
    el.querySelector('.st-more').hidden = !r.more;   // a "…" at the right edge: the row's own menu (also X / the menu key)
    el.querySelector('.sw').hidden = r.kind !== 'toggle';
    el.querySelector('.sw').classList.toggle('on', !!r.on);
    el.querySelector('.st-ck').hidden = !(r.kind === 'radio' && r.on);
    el.querySelector('.st-go').hidden = r.kind !== 'nav' && !r.chev && !(r.kind === 'account' && r.menu);
    const bar = el.querySelector('.st-bar'); bar.hidden = r.bar == null;
    if (r.bar != null) bar.firstChild.style.transform = `scaleX(${r.bar})`;
    // a plain row is a button; only a switch and a choice carry a state
    if (r.kind === 'toggle' || r.kind === 'radio') { el.setAttribute('role', r.kind === 'toggle' ? 'switch' : 'radio'); el.setAttribute('aria-checked', String(!!r.on)); }
    else { el.removeAttribute('role'); el.removeAttribute('aria-checked'); }
    if (r.open != null) el.setAttribute('aria-expanded', String(!!r.open)); else el.removeAttribute('aria-expanded');
  }

  function paint() {
    const cur = fIdx[fi];
    rows.forEach((r, i) => { const el = els.get(r.key); if (el && focusable(r)) el.classList.toggle('on', i === cur); });
    const sel = rows[cur] && els.get(rows[cur].key);
    if (sel) reveal(sel);
  }

  return {
    el: (key) => els.get(key),
    get fi() { return fi; },
    set fi(v) { fi = v; },
    reset() { sig = ''; },
    get rows() { return rows; },
    /** The focused row. */
    current: () => rows[fIdx[fi]] || null,
    /** Put the focus on a row by key (if it exists). */
    focusKey(key) { const i = focusKeyIdx(key); if (i >= 0) { fi = i; paint(); } },
    /** `scope` names the page: another scope or another set of keys rebuilds the list, otherwise rows are patched in place. */
    render(next, { scope = '', animate = false } = {}) {
      rows = filter ? filter(next) : next;
      fIdx = rows.map((r, i) => (focusable(r) ? i : -1)).filter((i) => i >= 0);
      fi = Math.max(0, Math.min(fi, fIdx.length - 1));
      const nsig = scope + ':' + rows.map((r) => r.key).join(',');
      const same = nsig === sig;
      sig = nsig;
      const nodes = rows.map((r) => {
        let el = same ? els.get(r.key) : null;
        if (!el) el = r.kind === 'info' ? h('p', { class: 'st-info' }) : r.kind === 'head' ? h('h2', { class: 'st-head' }) : build();
        if (r.kind === 'info' || r.kind === 'head') { el.textContent = r.label; el.classList.toggle('quiet', !!r.quiet); el.classList.toggle('sub', !!r.sub); el.dataset.key = r.key; } else fill(el, r);
        return [r.key, el];
      });
      if (!same) { els.clear(); nodes.forEach(([k, e]) => els.set(k, e)); list.replaceChildren(...nodes.map(([, e]) => e)); if (animate) enter(nodes.map(([, e]) => e)); }
      paint();
    },
    /** Move / accept; false for anything else. */
    command(cmd) {
      if (cmd === 'up') { fi = (fi + fIdx.length - 1) % fIdx.length; paint(); }
      else if (cmd === 'down') { fi = (fi + 1) % fIdx.length; paint(); }
      else if (cmd === 'first') { fi = 0; paint(); }
      else if (cmd === 'last') { fi = fIdx.length - 1; paint(); }
      else if (cmd === 'pageLeft') { fi = Math.max(0, fi - 5); paint(); }
      else if (cmd === 'pageRight') { fi = Math.min(fIdx.length - 1, fi + 5); paint(); }
      else if (cmd === 'accept') { const r = rows[fIdx[fi]]; r && r.run && r.run(); }
      else if (cmd === 'menu') { const r = rows[fIdx[fi]]; if (!r || !r.more) return false; r.more(); }
      else return false;
      return true;
    },
  };
}
