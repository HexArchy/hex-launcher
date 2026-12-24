// The row of RetroAchievements on the Accounts page: the user's own web API key for the trophies of emulated games (src/emutrophies.rs).
// It is there only when the library has a game it could say something about. The key goes to the backend once and never comes back.
import { api } from '../ipc.js';
import { t } from '../i18n.js';
import { askText } from './ask.js';
import { openMenu } from './menu.js';
import { toast } from './toast.js';
import { forgetTrophies } from '../trophies.js';

const KEYS = 'https://retroachievements.org/settings';

/** `rl`: the list of rows of the screen, `rerender` draws it again. */
export function retroRow(rl, rerender) {
  let s = null, busy = false;

  async function save(user, key) {
    busy = true; rerender();
    try {
      s = await api.setRetroAccount(user, key);
      forgetTrophies();
      if (user) toast(t('ra.done'));
    } catch (e) {
      const why = ['user', 'key', 'network'].includes(e) ? 'ra.err.' + e : 'toast.saveFail';
      console.error('RetroAchievements was not saved'); toast(t(why), 5000);
    }
    busy = false; rerender();
  }
  async function ask() {
    const user = await askText({ title: t('ra.name'), hint: t('ra.nameHint'), okLabel: t('ask.ok'), maxLength: 30, value: (s && s.user) || '' });
    if (!user) return;
    const key = await askText({ title: t('ra.ask'), hint: t('ra.askHint'), okLabel: t('lo.save'), maxLength: 64, secret: true });
    if (key) await save(user, key);
  }
  const how = () => api.shopOpenExternal(KEYS).catch((e) => { console.error(e); toast(t('store.openFail')); });
  function run() {
    if (busy) return;
    const has = !!s.user;
    openMenu(rl.el('retro'), [{ label: t(has ? 'ra.change' : 'ra.enter'), run: ask }, { label: t('ra.how'), run: how }, ...(has ? [{ label: t('ra.clear'), run: () => save('', '') }] : [])], { title: t('ra.key') });
  }

  return {
    load: async () => { try { s = await api.retroAccount(); } catch (e) { console.error(e); } rerender(); },
    rows: () => (s && s.possible ? [{ key: 'retro', kind: 'action', lead: 'emulators', chev: true, label: t('ra.key'), run,
      desc: busy ? t('ra.wait') : s.refused ? t('ra.bad') : s.user ? t('ra.on', { u: s.user }) : t('ra.keyHint'), value: t(s.user ? 'set.x.keySet' : 'set.x.keyNone') }] : []),
  };
}
