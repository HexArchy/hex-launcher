// The connection to the PC: pairing, coming back, sending. Knows nothing about the page.
import { PAIR_ID, channel, codeKey, fromB64, fromHex, greet, toB64, toHex } from './secure.js';

const STORE = 'hex-phone';
/** Why there is no connection: 'pair' this phone is not known, 'code' wrong, 'over' the code is no longer valid, 'full' too many phones, 'wait' too many tries, 'off' no answer. */
export class LinkError extends Error {}

const TYPES = ['image/jpeg', 'image/png', 'image/webp'];
let chan = null;
let opening = null;
let waits = new Set();

// a private window may refuse storage: then the pairing lasts as long as the page
let memory = {};
function known() {
  try {
    memory = JSON.parse(localStorage.getItem(STORE) || '{}') || {};
  } catch {
    /* what is in memory */
  }
  return memory;
}
function keep(place, entry) {
  known();
  if (entry) memory[place] = entry;
  else delete memory[place];
  try {
    localStorage.setItem(STORE, JSON.stringify(memory));
  } catch {
    /* lasts as long as the page */
  }
}

async function call(path, body, ms, held) {
  const stop = new AbortController();
  if (held) waits.add(stop);
  const timer = setTimeout(() => stop.abort(), ms);
  try {
    const r = await fetch(path, { method: body ? 'POST' : 'GET', body, headers: body ? { 'Content-Type': 'application/octet-stream' } : {}, signal: stop.signal, cache: 'no-store', credentials: 'omit' });
    return { status: r.status, body: new Uint8Array(await r.arrayBuffer()) };
  } catch {
    throw new LinkError('off');
  } finally {
    clearTimeout(timer);
    waits.delete(stop);
  }
}

/** Ends the held-open questions: after a sleep or in another network their answers never come. */
export function endWait() {
  for (const w of waits) w.abort();
  waits = new Set();
}

const json = (b) => JSON.parse(new TextDecoder().decode(b));

async function knock() {
  const r = await call('/key', null, 4000);
  if (r.status !== 200) throw new LinkError('off');
  const { key, place } = json(r.body);
  return { host: fromB64(key), place };
}

async function open(host, id, psk, text) {
  const g = greet(host, id, psk, text);
  const r = await call('/open', JSON.stringify({ id, enc: toB64(g.enc), text: toB64(g.sealed) }), 8000);
  if (r.status !== 200) return { status: r.status };
  const a = json(r.body);
  chan = channel(g.session, fromHex(a.salt), fromHex(a.sid));
  return { status: 200, device: a.device, key: g.device };
}

export async function pair(code, name) {
  const { host, place } = await knock();
  const r = await open(host, PAIR_ID, codeKey(code), JSON.stringify({ name }));
  if (r.status !== 200) throw new LinkError({ 403: 'code', 410: 'over', 409: 'full', 429: 'wait' }[r.status] || 'off');
  keep(place, { id: r.device, key: toHex(r.key) });
}

async function back() {
  // twice: Hex may have been started anew between the two questions, and then has another key
  for (let i = 0; i < 2; i++) {
    const { host, place } = await knock();
    const me = known()[place];
    if (!me) throw new LinkError('pair');
    const r = await open(host, me.id, fromHex(me.key), '{}');
    if (r.status === 200) return;
    if (r.status !== 403) throw new LinkError(r.status === 429 ? 'wait' : 'off');
    if (i) keep(place, null);
  }
  throw new LinkError('pair');
}

/** Comes back with the key of this phone. Several callers at once share one try. */
export function resume() {
  opening ??= back().finally(() => (opening = null));
  return opening;
}

/** Sends one command. The answer: an object, a Blob for a picture, or bytes for a piece. A refusal is `{ e: reason }`. */
export async function send(cmd, ms = 10000) {
  for (let i = 0; ; i++) {
    if (!chan) await resume();
    const used = chan;
    const { body, open: read } = used.seal(JSON.stringify(cmd));
    const r = await call('/m', body, ms, cmd.c === 'wait');
    if (r.status === 200) {
      const plain = read(r.body);
      if (plain[0] === 3) return plain.subarray(1); // a piece of what the PC sent
      return plain[0] === 0x7b ? json(plain) : new Blob([plain.subarray(1)], { type: TYPES[plain[0]] || TYPES[0] });
    }
    // the PC does not know this session (any more) and has done nothing: once more in a new one
    if (chan === used) chan = null;
    if (r.status !== 401 || i) throw new LinkError('off');
  }
}

/** This phone is no longer paired: also here. */
export async function leave() {
  const { place } = await knock();
  await send({ c: 'leave' }).catch(() => {});
  keep(place, null);
  chan = null;
}
