// A word without its ending, so that "обложку" and "обложка", "covers" and "cover" are one. Russian after the Snowball rules, English the
// short way, other languages by the endings their file names (js/searchlang). Loaded with the search.
const V = 'аеиоуыэюя';
const GERUND = /(?:(?:ив|ыв)(?:ши(?:сь)?)?|(?<=[ая])в(?:ши(?:сь)?)?)$/;
const ADJ = /(?:ими|ыми|его|ого|ему|ому|ее|ие|ые|ое|ей|ий|ый|ой|ем|им|ым|ом|их|ых|ую|юю|ая|яя|ою|ею)$/;
const PART = /(?:ивш|ывш|ующ|(?<=[ая])(?:ем|нн|вш|ющ|щ))$/;
const VERB = /(?:уть|ул|ула|ули|ила|ыла|ена|ейте|уйте|ите|или|ыли|ей|уй|ил|ыл|им|ым|ен|ило|ыло|ено|ят|ует|уют|ит|ыт|ены|ить|ыть|ишь|ую|ю|(?<=[ая])(?:ете|йте|ешь|нно|ла|на|ли|й|л|ем|н|ло|но|ет|ют|ны|ть))$/;
const NOUN = /(?:иями|ями|ами|ией|иям|ием|иях|ев|ов|ие|ье|еи|ии|ей|ой|ий|ям|ем|ам|ом|ах|ях|ию|ью|ия|ья|а|е|и|й|о|у|ы|ь|ю|я)$/;

function russian(w) {
  let at = 0;
  while (at < w.length && !V.includes(w[at])) at++;
  const head = w.slice(0, at + 1);
  let r = w.slice(at + 1);
  const cut = (re) => { const s = r.replace(re, ''); const did = s !== r; r = s; return did; };
  if (!cut(GERUND)) {
    cut(/с[яь]$/);
    if (cut(ADJ)) cut(PART); else if (!cut(VERB)) cut(NOUN);
  }
  cut(/и$/);
  if (/[аеиоуыэюя].*[^аеиоуыэюя].*ость?$/.test(r)) cut(/ость?$/);
  if (cut(/ейше?$/) || /нн$/.test(r)) cut(/(?<=н)н$/); else cut(/ь$/);
  return head + r;
}
function english(w) {
  if (w.length < 4) return w;
  let s = w.replace(/ies$/, 'y').replace(/(?<=ss|sh|ch|x)es$/, '').replace(/(?<![su])s$/, '');
  if (/[aeiouy].*ing$/.test(s) && s.length > 5) s = s.slice(0, -3); else if (/[aeiouy].*ed$/.test(s) && s.length > 4) s = s.slice(0, -2);
  return s.replace(/([^aeiouls])\1$/, '$1').replace(/(?<=..[^aeiou])e$/, '');
}
export function stemOf(w, endings) {
  if (w.length < 3) return w;
  const s = /[а-я]/.test(w) && !/[іїєґ]/.test(w) ? russian(w) : /^[a-z]+$/.test(w) && !endings ? english(w) : w;
  if (endings && s === w) for (const e of endings.split(' ')) if (e && w.endsWith(e) && w.length - e.length > 2) return w.slice(0, -e.length);
  return s.length < 3 ? w : s;
}
