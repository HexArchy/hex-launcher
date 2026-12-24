// MCP (AI assistants): the one question the app asks on behalf of an assistant: "start this game?". Everything else lives in Settings.
// The answer goes back to the backend; closing the menu (Back / click away) counts as "no". Nothing starts without a yes.
import { api, onMcpConfirm } from './ipc.js';
import { openMenu } from './parts/menu.js';
import { unitPx } from './scale.js';
import { t } from './i18n.js';

function ask({ id, client, title }) {
  let answered = false;
  const answer = (d) => { answered = true; api.mcpAnswer(id, d).catch((e) => console.error(e)); };
  const at = { x: Math.round(innerWidth / 2 - 330 * unitPx()), y: Math.round(innerHeight * 0.3) };
  openMenu(null, [
    { label: t('ask.cancel'), run: () => answer('deny') },   // first: the focused default is the safe answer
    { label: t('mcp.once'), run: () => answer('once') },
    { label: t('mcp.always', { client }), run: () => answer('always') },
  ], { at, byItself: true, title: t('mcp.ask', { client, game: title }), onclose: () => setTimeout(() => { if (!answered) answer('deny'); }, 0) });
}

export function bindMcpEvents() {
  onMcpConfirm((p) => { if (p && typeof p.id === 'number') ask(p); });
}
