// One quiet message at the bottom centre. { pop: true } = a celebration (trophy unlocked): scale-pop instead of a plain slide.
let timer = 0;
export function toast(text, ms = 3200, { pop = false } = {}) {
  const el = document.getElementById('toast');
  if (!el) return;
  el.textContent = text;
  const restart = !el.classList.contains('show') || el.classList.contains('pop') !== pop;
  if (restart) el.classList.remove('show', 'pop');
  if (restart) void el.offsetWidth;   // restart the in-animation only when the look changes (no dip when a plain toast replaces a plain toast)
  el.classList.toggle('pop', pop);
  el.classList.add('show');
  clearTimeout(timer);
  timer = setTimeout(() => el.classList.remove('show'), ms);
}
