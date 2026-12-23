// The rows of something that could not be read: what happened, and the way to ask again.
import { t } from '../i18n.js';

/** `busy`: the new try is on its way. */
export const lostRows = (text, retry, busy = false) => [
  { key: 'lost', kind: 'info', label: text },
  { key: 'again', kind: 'action', label: t('cat.retry'), value: busy ? t('store.loading') : '', run: () => retry() },
];
