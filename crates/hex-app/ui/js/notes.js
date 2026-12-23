// Release notes (a section of CHANGELOG.md, Markdown) turned into what fits on a small card: the opening sentence and one line per change.
const plain = (s) => s.replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/[*_`]{1,3}(?=\S)|(?<=\S)[*_`]{1,3}/g, '').replace(/\s+/g, ' ').trim();

/** { intro, items: string[] }. A change is told by its bold opening, or by its first sentence. */
export function shortNotes(text) {
  let intro = '';
  const items = [];
  for (const line of String(text || '').split(/\r?\n/)) {
    const m = /^[-*]\s+(.*)/.exec(line);   // nested points are details
    if (m) {
      const bold = /^\*\*(.+?)\*\*/.exec(m[1]);
      const s = plain(bold ? bold[1] : m[1].split(/(?<=[.!?])\s/)[0]).replace(/\.$/, '');
      if (s) items.push(s);
    } else if (!intro && !items.length && line.trim() && !/^\s|^#|^[-*]/.test(line)) intro = plain(line);
  }
  return { intro, items };
}
