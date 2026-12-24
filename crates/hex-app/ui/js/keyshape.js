// Does a text look like the key of a game? Whoever would keep or send what is typed (the store search, the search history, the phone) asks
// holdsKey() first. Nothing is imported here, so it can be asked anywhere.

/** Capitals as the stores print them, or letters behind figures: no title looks like that. */
const printed = (s) => /[A-Z]/.test(s) && s === s.toUpperCase();
const mixed = (s) => /\d[a-z]/i.test(s);

/** The whole key in capitals, or null. */
export function keyOf(text) {
  const s = String(text).trim(), up = s.toUpperCase(), n = s.replace(/-/g, '').length;
  if (n < 15 || n > 30 || !/[A-Z]/.test(up)) return null;
  if (/^[A-Z0-9]{3,6}(-[A-Z0-9]{3,6}){2,}$/.test(up)) return printed(s) || mixed(s) ? up : null;
  return /^[A-Z0-9]{15,25}$/.test(up) && /\d/.test(s) && (printed(s) ? mixed(s) : (s.match(/\d[a-z]/gi) || []).length > 2) ? up : null;
}

/** A key, or the beginning of one: nobody waits with typing for the search. */
export function holdsKey(text) {
  const s = String(text).trim();
  if (keyOf(s)) return true;
  if (!/^[A-Z0-9-]{4,}$/i.test(s)) return false;
  if (/^[A-Z0-9]{3,6}-/i.test(s) && !/^\d+-/.test(s)) return mixed(s) || (printed(s) && (/\d/.test(s) || s.split('-').length > 2));   // "HALF-LIFE" is a title
  return !s.includes('-') && s.length > 4 && (printed(s) ? /[A-Z]\d+[A-Z]/.test(s) : s.length > 7 && (s.match(/\d[a-z]/gi) || []).length > 1);
}
