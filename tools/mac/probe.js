// Body of an async function (argument: lang) that tools/mac/shots.swift and tools/mac/pair.mjs run in every page.
/* eslint-disable no-undef -- browser globals */
const E = window.__e2e;
// a row half scrolled out of its list is not cut: inside a scroller only the focused element counts (as in tools/legible.mjs)
for (const el of E.layer().querySelectorAll('*')) {
  let p = el.parentElement;
  while (p && !(p.scrollHeight > p.clientHeight + 1 && getComputedStyle(p).overflowY !== 'visible')) p = p.parentElement;
  el.toggleAttribute('data-in-scroller', !!p);
}
const allow = [{ check: 'clip', selector: '[data-in-scroller]' }, { check: 'text', selector: '[data-in-scroller], [data-in-scroller] *' }];
const all = await E.run({ checks: ['clip', 'text', 'ellipsis', 'i18n', 'focus'], lang, allow });
const ring = await E.run({ checks: ['clip'], focusOnly: true, lang });
// a list that shows a scroll bar takes its width from the content
const bars = [...document.querySelectorAll('body *')].filter((e) => e.checkVisibility() && getComputedStyle(e).overflowY !== 'visible' && e.offsetWidth - e.clientWidth - parseFloat(getComputedStyle(e).borderLeftWidth) * 2 > 1).map((e) => (e.id ? '#' + e.id : '.' + e.className) + ' ' + (e.offsetWidth - e.clientWidth) + 'px');
return { findings: [...all.findings, ...ring.findings], bars, layout: E.snapshot(), size: innerWidth + 'x' + innerHeight, px: devicePixelRatio };
