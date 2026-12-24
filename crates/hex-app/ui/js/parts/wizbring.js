// First start on a second computer: the wizard step that brings the library and the store sign-ins over. It is shown only when a
// cloud folder of this computer already has the library of another Hex. Nothing starts before the user presses the button.
import { h } from '../dom.js';
import { t } from '../i18n.js';
import { api, onSigninShareChanged } from '../ipc.js';
import { toast } from './toast.js';
import { signinError } from './signinrows.js';
import { askPassword } from './syncpass.js';
import { sourceName } from '../util.js';

/** `ui` = { btn, switchRow, note, backBtn, nextBtn, next, render } of the wizard; `render()` draws the wizard again if it is open. */
export function createBring(ui) {
  let other = null, phase = 'ask', code = null, got = [], todo = false;   // phase: ask | busy | code | done
  const want = { lib: true, sign: true };
  const name = () => other.devices[0] || 'PC';

  onSigninShareChanged(async () => {
    if (phase !== 'code') return;
    try {
      const s = await api.signinShareStatus();
      if (s.pending) return;
      got = s.links.filter((l) => !l.gave).flatMap((l) => l.items); todo = s.todo.length > 0;
      phase = 'done'; ui.render();
    } catch (e) { console.error(e); }
  });

  async function start() {
    if (!want.lib && !want.sign) return ui.next();
    phase = 'busy'; ui.render();
    try {
      if (want.lib) {
        const s = await api.syncChoose(other.folder, t('sync.pick'));
        // left without it: Settings, Sync keeps the question
        if (s.error === 'askPassword') await askPassword((p) => api.syncUnlock(p));
      }
      if (want.sign) {
        await api.signinShareEnable(true);
        await api.signinShareFolder(other.folder, t('sg.pick'));
        code = (await api.signinShareAsk()).pending.code;
      }
      phase = code ? 'code' : 'done';
    } catch (e) { console.error(e); phase = 'ask'; toast(signinError(e), 7000); }
    ui.render();
  }

  return {
    shown: () => !!other,
    async find() {
      other = null; phase = 'ask'; code = null; got = []; todo = false; want.lib = want.sign = true;
      try { if (!(await api.syncStatus()).enabled) other = await api.signinShareFind(); } catch (e) { console.error(e); }
      if (other) ui.render();
    },
    step() {
      if (phase === 'code') return {
        title: t('wz.b.codeTitle', { name: name() }), text: t('wz.b.codeText'),
        body: [h('div', { class: 'wz-code' }, code)],
        foot: [ui.backBtn(), ui.nextBtn()],
      };
      if (phase === 'done') return {
        title: t('wz.b.doneTitle'), text: want.lib ? t('wz.b.doneText') : '',
        body: [got.length ? ui.note(t('sg.got', { list: got.map((i) => sourceName(i.store)).join(', ') })) : null, todo ? ui.note(t('wz.b.todo'), 'quiet') : null],
        foot: [ui.backBtn(), ui.nextBtn()],
      };
      const busy = phase === 'busy';
      const row = (k, label, hintText) => ui.switchRow({ k: 'b-' + k, label, hintText, on: want[k], disabled: busy, onToggle: (v) => { want[k] = v; } });
      return {
        title: t('wz.b.title', { name: name() }), text: t('wz.b.text', { folder: other.name }),
        body: [h('div', { class: 'wz-rows' }, row('lib', t('wz.b.lib'), t('wz.b.libHint')), row('sign', t('wz.b.sign'), t('wz.b.signHint')))],
        foot: busy ? [ui.note(t('wz.b.busy'))] : [ui.backBtn(), ui.btn(t('gl.later'), { on: ui.next, k: 'skip', cls: 'quiet' }), ui.btn(t('wz.b.go'), { primary: true, on: start, k: 'next' })],
      };
    },
  };
}
