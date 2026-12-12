// Mock of the MCP commands (same names / shapes as crates/hex-app/src/mcp.rs).
// Design-time flags in the hash: #...&mcpon (switch on, with a few log lines), #...&mcperr (could not open the pipe), #...&mcpask (the "start this game?" question).

const H = location.hash;
const flag = (f) => H.includes(f);
const EXE = 'C:\\Program Files\\Hex Launcher\\hex-launcher.exe';

export function makeMcpCommands({ emit, NOW }) {
  const cfg = { enabled: flag('mcpon') || flag('mcperr'), trusted: flag('mcpon') ? ['Claude Desktop'] : [] };
  const ago = (s) => NOW - s;
  let log = flag('mcpon') ? [
    { at: ago(40), client: 'Claude Desktop', tool: 'launch_game', outcome: 'ok', note: '{"id":"steam:1245620"}' },
    { at: ago(95), client: 'Claude Desktop', tool: 'list_games', outcome: 'ok', note: '{"installed":true,"limit":10}' },
    { at: ago(300), client: 'Claude Code', tool: 'stats', outcome: 'ok', note: '' },
    { at: ago(310), client: 'Claude Code', tool: 'launch_game', outcome: 'denied', note: '{"id":"steam:1091500"}' },
    { at: ago(900), client: 'Claude Code', tool: 'search_store', outcome: 'limited', note: '{"term":"hades"}' },
  ] : [];
  const view = () => ({
    enabled: cfg.enabled, running: cfg.enabled && !flag('mcperr'), error: flag('mcperr') && cfg.enabled ? 'cannot open the local pipe: Access is denied. (os error 5)' : null,
    protocol: '2026-07-28', exe: EXE,
    claudeDesktop: JSON.stringify({ mcpServers: { 'hex-launcher': { command: EXE, args: ['--mcp'] } } }, null, 2),
    claudeCode: `claude mcp add --scope user hex-launcher -- "${EXE}" --mcp`,
    generic: `command: ${EXE}\nargs: --mcp\ntransport: stdio`,
    trusted: [...cfg.trusted],
  });
  const changed = () => emit('mcp-changed', null);
  if (flag('mcpask')) setTimeout(() => emit('mcp-confirm', { id: 1, client: 'Claude Desktop', gameId: 'steam:1245620', title: 'ELDEN RING' }), 1500);
  return {
    mcp_get: () => view(),
    mcp_set_enabled: ({ enabled }) => { cfg.enabled = !!enabled; log = [{ at: NOW, client: 'settings', tool: enabled ? 'mcp_on' : 'mcp_off', outcome: 'ok', note: '' }, ...log]; changed(); return view(); },
    mcp_revoke: () => { cfg.trusted = []; log = [{ at: NOW, client: 'settings', tool: 'revoke', outcome: 'ok', note: '' }, ...log]; changed(); return view(); },
    mcp_forget_clients: () => { cfg.trusted = []; changed(); return view(); },
    mcp_audit: ({ limit }) => log.slice(0, limit || 50),
    mcp_audit_clear: () => { log = []; changed(); },
    mcp_answer: ({ id, decision }) => { if (decision === 'always' && !cfg.trusted.includes('Claude Desktop')) cfg.trusted.push('Claude Desktop'); changed(); },
  };
}
