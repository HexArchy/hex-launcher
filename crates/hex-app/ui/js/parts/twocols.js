// Two lists side by side, and maybe one button above them: where a key leads. Up and down stay in their list and stop at its ends,
// left and right go to the other one, to the row one was on there. No page here, so it is tested on its own (tests/js/twocols.test.mjs).

/** The start: the first row of the first list. */
export const twoStart = () => ({ above: false, col: 0, rows: [0, 0] });

/** `at` made to fit `n` = { above: is there a button, cols: [rows of the first list, of the second] }. */
export function twoFit(n, at) {
  const col = n.cols[at.col] || !n.cols[1 - at.col] ? at.col : 1 - at.col;
  return { above: n.above && (at.above || !n.cols[col]), col, rows: at.rows.map((r, i) => Math.max(0, Math.min(r, n.cols[i] - 1))) };
}

/** Where `cmd` leads from `at`. */
export function twoStep(n, at, cmd) {
  const { above, col, rows } = twoFit(n, at);
  const to = (row, up = false) => twoFit(n, { above: up, col, rows: rows.map((r, i) => (i === col ? row : r)) });
  switch (cmd) {
    case 'up': return above ? { above, col, rows } : rows[col] ? to(rows[col] - 1) : to(0, true);
    case 'down': return above ? to(rows[col]) : to(rows[col] + 1);
    case 'left': case 'right': return above ? { above, col, rows } : twoFit(n, { above, col: cmd === 'left' ? 0 : 1, rows });
    case 'pageLeft': return above ? { above, col, rows } : to(rows[col] - 5);
    case 'pageRight': return to(rows[col] + (above ? 0 : 5));
    case 'first': return to(0);
    case 'last': return to(n.cols[col] - 1);
    default: return { above, col, rows };
  }
}
