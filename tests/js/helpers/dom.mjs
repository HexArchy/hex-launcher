// Just enough of a page for the parts that build elements by hand: a tree, classes, listeners, `click`. No layout, no selectors but
// `.class`, a tag name and `#id`. Import it before the module under test.
class Node {
  constructor(tag) { this.tag = tag; this.nodeType = 1; this.children = []; this.parentElement = null; this.style = { setProperty() {} }; this.dataset = {}; this.attrs = {}; this.on = {}; this.hidden = false; this.text = ''; this.names = new Set(); this.scrollTop = 0; }
  get className() { return [...this.names].join(' '); }
  set className(v) { this.names = new Set(String(v).split(/\s+/).filter(Boolean)); }
  get classList() {
    const n = this.names;
    return { add: (...a) => a.forEach((x) => n.add(x)), remove: (...a) => a.forEach((x) => n.delete(x)), contains: (x) => n.has(x), toggle: (x, on = !n.has(x)) => { if (on) n.add(x); else n.delete(x); return on; } };
  }
  setAttribute(k, v) { if (k === 'class') this.className = v; else if (k === 'hidden') this.hidden = true; else { this.attrs[k] = v; if (k.startsWith('data-')) this.dataset[k.slice(5)] = String(v); } }
  getAttribute(k) { return this.attrs[k] ?? null; }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(k, f) { (this.on[k] ||= []).push(f); }
  removeEventListener(k, f) { this.on[k] = (this.on[k] || []).filter((x) => x !== f); }
  click() { for (const f of this.on.click || []) f({ target: this, preventDefault() {}, stopPropagation() {} }); }
  append(...els) { for (const e of els.flat()) { const n = e instanceof Node ? e : Object.assign(new Node('#text'), { text: String(e) }); n.parentElement = this; this.children.push(n); } }
  prepend(...els) { const old = this.children; this.children = []; this.append(...els); this.children.push(...old); }
  appendChild(e) { this.append(e); return e; }
  replaceChildren(...els) { this.children = []; this.append(...els); }
  remove() { if (this.parentElement) this.parentElement.children = this.parentElement.children.filter((x) => x !== this); this.parentElement = null; }
  get lastChild() { return this.children.at(-1) ?? null; }
  get firstChild() { return this.children[0] ?? null; }
  get textContent() { return this.text + this.children.map((c) => c.textContent).join(''); }
  set textContent(v) { this.children = []; this.text = String(v); }
  set innerHTML(_) { this.children = []; }
  querySelectorAll(s) { const hit = (n) => (s[0] === '.' ? n.names.has(s.slice(1)) : s[0] === '#' ? n.attrs.id === s.slice(1) : n.tag === s); return this.children.flatMap((c) => [...(hit(c) ? [c] : []), ...c.querySelectorAll(s)]); }
  querySelector(s) { return this.querySelectorAll(s)[0] ?? null; }
  closest() { return null; }
  getBoundingClientRect() { return { left: 0, top: 0, width: 0, height: 0 }; }
  get offsetWidth() { return 0; }
  focus() {}
  getClientRects() { return []; }
}

const root = new Node('html'), body = new Node('body');
root.append(body);
export const app = new Node('div');
app.attrs.id = 'app';
body.append(app);
const doc = new Node('#document');
doc.append(root);
const make = (tag) => new Node(tag);
Object.assign(globalThis, {
  document: Object.assign(doc, { documentElement: root, body, createElement: make, createElementNS: (_, tag) => make(tag), createTextNode: (s) => Object.assign(make('#text'), { text: String(s) }), getElementById: (id) => root.querySelector('#' + id) }),
  location: { hash: '', search: '', href: 'http://localhost/' },
  localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
  matchMedia: () => ({ matches: false, addEventListener() {} }),
  requestAnimationFrame: (f) => setTimeout(() => f(performance.now()), 0), cancelAnimationFrame: clearTimeout,
});
globalThis.window = Object.assign(globalThis, { addEventListener() {}, removeEventListener() {}, innerWidth: 1920, innerHeight: 1080 });
