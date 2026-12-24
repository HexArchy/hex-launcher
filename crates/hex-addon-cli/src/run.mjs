// `hex-addon test`: starts the add-on in the real sandbox script of Hex and asks it for everything its manifest promises.
// Arguments: folder, language, file with made-up answers of the web (or '').
import fs from 'node:fs';
import { sandbox, folder, stopAll } from './sandbox.mjs';
import { askAll, useStore } from './answers.mjs';

const [, , dir, lang, webFile] = process.argv;
const s = folder(dir);
const line = (e) => String((e && e.message) || e).split('\n')[0];
const needsWeb = (s.manifest.permissions || []).some((p) => p.startsWith('net:'));
let bad = 0;
const fail = (text) => { bad++; console.log('  error    ' + text); };

/** The made-up web: { "part of the url": the answer as JSON or text, or { "status": 404, "body": ... }, or null for no answer }. */
function web() {
  if (!webFile) return undefined;
  const pages = Object.entries(JSON.parse(fs.readFileSync(webFile, 'utf8')));
  return (url) => {
    const hit = pages.find(([part]) => url.includes(part));
    if (!hit) { console.log('  no answer for ' + url); return null; }
    const v = hit[1], full = v && typeof v === 'object' && 'status' in v && 'body' in v;
    const body = full ? v.body : v;
    return v === null ? null : { status: full ? v.status : 200, text: typeof body === 'string' ? body : JSON.stringify(body) };
  };
}

async function round(opt, quiet) {
  const seen = new Set();
  const box = sandbox(s.manifest, s.code, { texts: s.texts, lang, limits: true, onLog: (l) => { if (!quiet) console.log('  log ' + l.level.padEnd(5) + ' ' + line(l.text ?? l.message ?? JSON.stringify(l))); }, ...opt });
  const ask = box.invoke;
  let last = '', error = null;
  box.invoke = async (method, params) => { last = method; const v = await ask(method, params); if (!quiet && !seen.has(method)) console.log('  answered ' + method); seen.add(method); return v; };
  try {
    await box.ready();
    if (!quiet) console.log('  started');
    await askAll(box, s.manifest);
    for (const st of (s.manifest.contributes || {}).stores || []) await useStore(box, st);
    last = 'events';
    await box.ping();   // everything sent before it has arrived
  } catch (e) { error = (last ? last + ': ' : '') + (box.dead || line(e)); }
  box.stop();
  return { error, box };
}

if (!s.code) console.log('  no script: nothing to run');
else {
  if (needsWeb) console.log('  the web is made up: ' + (webFile ? webFile : 'every page answers {}. Give your own answers with --web <file.json>'));
  const { error, box } = await round({ web: web() });
  if (error) fail(error);
  for (const l of box.logs) if (l.level === 'error') fail('log: ' + line(l.text ?? l.message ?? JSON.stringify(l)));
  for (const r of new Set(box.refused)) if (!r.endsWith(': no answer')) fail(r);
  if (needsWeb && !error) {
    const off = await round({ web: () => null }, true);
    console.log(off.error ? '  warning  without a network: ' + off.error : '  without a network it answers too');
  }
}
stopAll();
process.exit(bad ? 1 : 0);
