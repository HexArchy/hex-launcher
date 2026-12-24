// Release notes (a section of CHANGELOG.md, Markdown) turned into what fits on a small card: the opening sentence and one line per change.
// The section holds the news twice, as "### In short" and "### Коротко"; tools/release-notes.mjs refuses a release without them.
const plain = (s) => s.replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/[*_`]{1,3}(?=\S)|(?<=\S)[*_`]{1,3}/g, '').replace(/\s+/g, ' ').trim();
export const NEWS = { en: 'In short', ru: 'Коротко' };   // written in these two; readers of other languages get the English news

/** The lines under a heading, up to the next one; null without that heading. */
function under(lines, title) {
  const from = lines.findIndex((l) => /^###\s/.test(l) && l.slice(3).trim() === title);
  if (from < 0) return null;
  const to = lines.findIndex((l, i) => i > from && /^#{1,3}\s/.test(l));
  return { from, to: to < 0 ? lines.length : to };
}

/** { intro, items: string[] } in `lang`. A change is told by its bold opening, or by its first sentence. Without a text in that language
 *  both are empty: foreign words are not news. The rest of the section is English, so English can do without its own block. */
export function shortNotes(text, want = 'en') {
  const lang = NEWS[want] ? want : 'en';
  let lines = String(text || '').split(/\r?\n/);
  const own = under(lines, NEWS[lang]);
  if (own) lines = lines.slice(own.from + 1, own.to);
  else if (lang !== 'en') lines = [];
  else for (const l of Object.keys(NEWS)) { const b = under(lines, NEWS[l]); if (b) lines.splice(b.from, b.to - b.from); }
  let intro = '';
  const items = [];
  for (const line of lines) {
    const m = /^[-*]\s+(.*)/.exec(line);   // nested points are details
    if (m) {
      const bold = /^\*\*(.+?)\*\*/.exec(m[1]);
      const s = plain(bold ? bold[1] : m[1].split(/(?<=[.!?])\s/)[0]).replace(/\.$/, '');
      if (s) items.push(s);
    } else if (!intro && !items.length && line.trim() && !/^\s|^#|^[-*]/.test(line)) intro = plain(line);
  }
  return { intro, items };
}
