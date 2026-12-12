//! Fixed page scripts for `run_checks` / `read_dom` (nothing from a tool call is ever evaluated as code: only JSON-encoded
//! values are passed to them as arguments). Basic versions: the hex-e2e branch extends the checks.

const HELPERS: &str = r#"
const vis = (e) => { const s = getComputedStyle(e); if (s.display === 'none' || s.visibility === 'hidden' || +s.opacity === 0) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
const path = (e) => { let s = e.tagName.toLowerCase(); if (e.id) s += '#' + e.id; else if (typeof e.className === 'string' && e.className.trim()) s += '.' + e.className.trim().split(/\s+/).slice(0, 2).join('.'); return s; };
const rect = (e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); };
"#;

/// Clipped text and elements sticking out of the window (outside any scrolling container).
pub fn clipping() -> String {
    format!(
        r#"(() => {{ {HELPERS}
const vw = innerWidth, vh = innerHeight, out = [];
const scrollable = (e) => {{ for (let p = e.parentElement; p; p = p.parentElement) {{ const s = getComputedStyle(p); if (/(auto|scroll)/.test(s.overflowX + s.overflowY) && (p.scrollHeight > p.clientHeight + 1 || p.scrollWidth > p.clientWidth + 1)) return true; }} return false; }};
for (const e of document.querySelectorAll('body *')) {{
  if (out.length >= 40) break;
  if (!vis(e)) continue;
  if (![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
  const s = getComputedStyle(e), r = e.getBoundingClientRect();
  const text = e.textContent.trim().replace(/\s+/g, ' ').slice(0, 60);
  if (e.scrollWidth > e.clientWidth + 1 && s.overflowX !== 'visible' && s.textOverflow !== 'ellipsis') out.push({{ kind: 'text-cut', el: path(e), text }});
  else if ((r.right > vw + 1 || r.bottom > vh + 1 || r.left < -1 || r.top < -1) && !scrollable(e)) out.push({{ kind: 'outside-window', el: path(e), text, rect: rect(e) }});
}}
return {{ viewport: [vw, vh], findings: out }}; }})()"#
    )
}

/// What shows focus right now: the DOM focus and the app's own markers.
pub fn focus() -> String {
    format!(
        r#"(() => {{ {HELPERS}
const ae = document.activeElement;
const marks = [...document.querySelectorAll('.focus, .focused, .ringable:focus, .menu-item.on')].filter(vis);
const findings = [];
if (!marks.length && !(ae && ae !== document.body)) findings.push({{ kind: 'no-focus', note: 'nothing shows focus: gamepad and keyboard users are lost' }});
for (const m of marks) {{ const r = m.getBoundingClientRect(); if (r.right < 0 || r.bottom < 0 || r.left > innerWidth || r.top > innerHeight) findings.push({{ kind: 'focus-offscreen', el: path(m), rect: rect(m) }}); }}
return {{ active: ae && ae !== document.body ? path(ae) : null, markers: marks.slice(0, 8).map((m) => ({{ el: path(m), rect: rect(m) }})), count: marks.length, findings }}; }})()"#
    )
}

/// Visible texts that look like a missing translation or a broken template.
pub fn i18n_runtime() -> String {
    format!(
        r#"(() => {{ {HELPERS}
const out = [], lang = document.documentElement.lang || '';
const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
let n, cyr = 0;
while ((n = w.nextNode())) {{
  const t = n.textContent.trim();
  if (!t || !n.parentElement || !vis(n.parentElement)) continue;
  if (/\bundefined\b|\[object |\bNaN\b|\{{[A-Za-z]+\}}/.test(t)) out.push({{ kind: 'broken-text', text: t.slice(0, 80), el: path(n.parentElement) }});
  else if (/^[a-z]{{2,10}}\.[A-Za-z0-9.]{{2,40}}$/.test(t)) out.push({{ kind: 'raw-key', text: t, el: path(n.parentElement) }});
  if (lang === 'en' && /[Ѐ-ӿ]/.test(t) && t !== 'Русский') {{ cyr++; if (out.length < 30) out.push({{ kind: 'cyrillic-in-en', text: t.slice(0, 60), el: path(n.parentElement), note: 'may be a game title' }}); }}
}}
return {{ lang, findings: out.slice(0, 30) }}; }})()"#
    )
}

pub fn read_dom(selector_json: &str, limit: u32) -> String {
    format!(
        r#"(() => {{ {HELPERS}
let els; try {{ els = [...document.querySelectorAll({selector_json})]; }} catch (e) {{ return {{ error: 'invalid selector' }}; }}
return {{ count: els.length, items: els.slice(0, {limit}).map((e) => ({{ el: path(e), text: (e.innerText || e.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 160), rect: rect(e), visible: vis(e), attrs: Object.fromEntries(['aria-label', 'role', 'href', 'data-id', 'type', 'disabled'].filter((a) => e.hasAttribute(a)).map((a) => [a, String(e.getAttribute(a)).slice(0, 80)])) }})) }}; }})()"#
    )
}

pub fn read_text(selector_json: &str) -> String {
    format!(
        r#"(() => {{ let e; try {{ e = document.querySelector({selector_json}); }} catch (x) {{ return {{ error: 'invalid selector' }}; }} if (!e) return {{ error: 'no such element' }}; const t = (e.innerText || '').trim(); return {{ text: t.slice(0, 6000), truncated: t.length > 6000 }}; }})()"#
    )
}

/// Replays real keydown / keyup events on `window` (the same path `&keys=` uses in the app).
pub fn press(spec_json: &str, delay_ms: u32) -> String {
    format!(
        r#"(async () => {{ for (const k of {spec_json}) {{ const o = {{ key: k.key, ctrlKey: !!k.ctrl, shiftKey: !!k.shift, bubbles: true, cancelable: true }}; window.dispatchEvent(new KeyboardEvent('keydown', o)); await new Promise((r) => setTimeout(r, 60)); window.dispatchEvent(new KeyboardEvent('keyup', o)); await new Promise((r) => setTimeout(r, {delay_ms})); }} return true; }})()"#
    )
}

pub fn navigate(route_json: &str) -> String {
    format!("(() => {{ history.replaceState(null, '', '#' + {route_json}); setTimeout(() => location.reload(), 0); return true; }})()")
}

pub fn state_probe() -> &'static str {
    "(() => ({ hash: location.hash, lang: document.documentElement.lang, title: document.title, size: [innerWidth, innerHeight] }))()"
}
