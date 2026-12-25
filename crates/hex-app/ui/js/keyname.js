// Which key of a shortcut was pressed: the letter on it. A Cyrillic, Greek or Korean layout has no Latin letters, and with Option macOS
// types another sign: there the place of the key counts. The letters themselves move too (French AZERTY has the comma where M is).
const PLACES = { Comma: ',', Period: '.' };
/** `e` is a keydown: 'f', ',', or the name of a key that types nothing ('Enter', 'ArrowLeft'). */
export function letterOf(e) {
  if (e.key.length > 1 && !/^(Dead|Process|Unidentified)$/.test(e.key)) return e.key;
  if (/^[!-~]$/.test(e.key)) return e.key.toLowerCase();
  return /^Key[A-Z]$/.test(e.code) ? e.code.slice(3).toLowerCase() : PLACES[e.code] || e.key;
}
