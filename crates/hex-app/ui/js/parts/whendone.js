// "When everything is downloaded": nothing, sleep or shut down. The actions of the Downloads screen (X, and the menu of a running download);
// the same plan as in the system menu (parts/couch.js). Nothing happens now: the PC waits for the downloads, then asks for a minute.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';

export async function whenDone(anchor) {
  let s;
  try { s = await api.couchStatus(); } catch (e) { console.error(e); toast(t('couch.powerFail')); return; }
  const later = s.later || {}, plan = later.at ? null : later.action || '';   // `at`: the sleep timer, a plan of its own
  if (!later.available && !plan) { toast(t('dl.after.none')); return; }
  const pick = async (action) => { try { await api.couchLater(action || null); if (action) toast(t('dl.after.set.' + action)); } catch (e) { console.error(e); toast(t('couch.powerFail')); } };
  const list = ['', 'sleep', 'shutdown'].filter((a) => !a || s.power[a]);
  if (list.length < 2) { toast(t('couch.powerFail')); return; }
  openMenu(anchor, list.map((a) => ({ label: t('dl.after.' + (a || 'nothing')), check: a === plan, run: () => { if (a !== plan) pick(a); } })),
    { title: t('dl.after'), index: Math.max(0, list.indexOf(plan)), align: 'right' });
}
