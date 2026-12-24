// The password of the shared folder of sync: typed once on a PC that finds the folder protected, twice where it is set.
import { t } from '../i18n.js';
import { askText } from './ask.js';

const MIN = 8;   // MIN_LETTERS in crates/hex-app/src/synckey.rs

const ask = (title, hint, okLabel) => askText({ title, hint, okLabel, secret: true });
const codeOf = (e) => String((e && e.message) || e);

/** Asks until `run(password)` takes it. Resolves with its answer, or null when the user left. Other errors are thrown. */
export async function askPassword(run) {
  for (let hint = t('sync.p.enterHint'); ;) {
    const p = await ask(t('sync.p.enter'), hint, t('sync.p.go'));
    if (!p) return null;
    try { return await run(p); } catch (e) { if (codeOf(e) !== 'wrongPassword') throw e; }
    hint = t('sync.p.wrong');
  }
}

/** A new password, the same twice; null when the user left. */
export async function askNewPassword(title, hint) {
  for (let note = hint; ;) {
    const a = await ask(title, note, t('sync.p.next'));
    if (!a) return null;
    if ([...a].length < MIN) { note = t('sync.p.short', { n: MIN }); continue; }
    const b = await ask(t('sync.p.again'), t('sync.p.againHint'), t('sync.p.set'));
    if (!b) return null;
    if (a === b) return a;
    note = t('sync.p.differ');
  }
}
