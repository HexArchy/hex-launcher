// `hex-addon test`: starts the add-on in the real sandbox script of Hex and asks it for everything its manifest promises.
import { sandbox, folder, stopAll } from './sandbox.mjs';
import { askAll, useStore } from './answers.mjs';

const s = folder(process.argv[2]);
const line = (e) => String((e && e.message) || e).split('\n')[0];
let bad = 0;
const fail = (text) => { bad++; console.log('  error    ' + text); };
if (!s.code) console.log('  no script: nothing to run');
else {
  const box = sandbox(s.manifest, s.code, { texts: s.texts });
  const ask = box.invoke;
  let last = '';
  box.invoke = async (method, params) => { last = method; const v = await ask(method, params); console.log('  answered ' + method); return v; };
  try {
    await box.ready();
    console.log('  started');
    await askAll(box, s.manifest);
    for (const st of (s.manifest.contributes || {}).stores || []) await useStore(box, st);
    last = 'events';
    await box.ping();   // everything sent before it has arrived
  } catch (e) { fail((last ? last + ': ' : '') + (box.dead || line(e))); }
  for (const l of box.logs) if (l.level === 'error') fail('log: ' + line(l.text ?? l.message ?? JSON.stringify(l)));
  for (const r of new Set(box.refused)) fail(r);
  box.stop();
}
stopAll();
process.exit(bad ? 1 : 0);
