// One quiet message at the bottom centre. { pop: true } = a celebration (trophy unlocked): scale-pop instead of a plain slide.
let timer = 0;
export function toast(text, ms = 3200, { pop = false } = {}) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = text;
  el.classList.remove('show', 'pop');
  void el.offsetWidth;   // restart the in-animation when a toast replaces another
  el.classList.toggle('pop', pop);
  el.classList.add('show');
  clearTimeout(timer);
  timer = setTimeout(() => el.classList.remove('show'), ms);
}
