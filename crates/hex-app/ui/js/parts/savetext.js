// When and how much, for everything that shows game saves.
import { t, plural, locale } from '../i18n.js';
import { fmtSize } from '../util.js';

export const saveSize = (b) => (b >= 1024 ** 2 ? fmtSize(b) : `${Math.max(1, Math.round(b / 1024))} ${t('sv.kb')}`);
export const saveAmount = (x) => `${x.files} ${plural('u.file', x.files)} · ${saveSize(x.bytes)}`;

export function saveWhen(at) {
  const d = new Date(at * 1000), day = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const time = d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
  const ago = Math.round((day(new Date()) - day(d)) / 86400000);
  if (ago === 0) return t('sv.today', { time });
  if (ago === 1) return t('sv.yesterday', { time });
  return d.toLocaleDateString(locale(), { day: 'numeric', month: 'long', year: ago > 300 ? 'numeric' : undefined }) + ', ' + time;
}
