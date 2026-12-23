// One row per friends platform, the same model for the wizard step and the Settings page (icon, name, status, "Войти" / switch).
// Not connected: the row's action is the platform's normal sign-in (no dead switch). Connected: a switch.
import { t } from '../i18n.js';
import { state } from '../state.js';
import { platformName, friendSignIn, xboxCancel } from '../friends.js';
import { accountCancel } from '../actions.js';
import { byLauncherOrder } from '../util.js';

/** { platform, name, status, connected, on, busy, actionLabel, act } for every platform of the friends config. */
export function friendPlatforms(c) {
  return byLauncherOrder(c.platforms, (p) => p.platform).map((p) => {
    const busy = p.platform === 'xbox' ? !!c.xboxBusy : (state.accounts.find((a) => a.source === p.platform) || {}).state === 'signingIn';
    const status = p.connected
      ? (p.viaKey ? t('set.f.viaKey') : t('set.f.conn') + (p.name ? '  ·  ' + p.name : ''))
      : busy ? (p.platform === 'xbox' ? t('wz.f.xboxBusy') : t('acc.signingIn')) : p.platform === 'steam' ? t('set.f.steamNeed') : t('set.f.notConn');
    return {
      platform: p.platform, name: platformName(p.platform) + (p.beta ? ' (' + t('acc.beta') + ')' : ''), status,
      connected: p.connected, on: p.on && p.connected, busy,
      actionLabel: busy ? t('acc.cancel') : t('acc.signIn'),
      act: busy ? (p.platform === 'xbox' ? xboxCancel : accountCancel) : () => friendSignIn(p.platform),
    };
  });
}
