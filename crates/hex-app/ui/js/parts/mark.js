// The Hex mark as its five facets (docs/media/logo.svg), for the pictures that build it piece by piece: the opening and the update.
const NS = 'http://www.w3.org/2000/svg';
/** Clockwise from the top: outline, colour, the way it leaves the ring. */
export const FACETS = [
  ['M50 6 88 28 72 37 50 24 28 37 12 28Z', '#ff6b9d', [0, -1]],
  ['M88 28v44l-16-9V37Z', '#c45bff', [1, 0]],
  ['M88 72 50 94V76l22-13Z', '#7b5bff', [0.5, 0.87]],
  ['M50 94 12 72l16-9 22 13Z', '#5b8cff', [-0.5, 0.87]],
  ['M12 72V28l16 9v26Z', '#5bd6ff', [-1, 0]],
];

/** `cls` on the svg; every facet is a `path` with its colour in `--c`. */
export function facetMark(cls) {
  const s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', '0 0 100 100'); s.setAttribute('class', cls); s.setAttribute('aria-hidden', 'true');
  for (const [d, colour] of FACETS) {
    const p = document.createElementNS(NS, 'path');
    p.setAttribute('d', d); p.style.setProperty('--c', colour);
    s.append(p);
  }
  return s;
}
