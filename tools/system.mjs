// The page of another system in the tools that open the mock UI: `--os=mac`, `--os=linux` (a KDE desktop) or `--os=deck` (Game Mode).
// Texts and keys go by the name of the browser, what the system can do by the flags of the mock (js/mock).
const webkit = (on) => `Mozilla/5.0 (${on}) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15`;
const SYSTEMS = { win: ['', ''], mac: [webkit('Macintosh; Intel Mac OS X 10_15_7'), '&macos'], linux: [webkit('X11; Linux x86_64'), '&linux&kde'], deck: [webkit('X11; Linux x86_64'), '&linux&deck'] };
/** `args` for launch() and `flags` for the end of a route. */
export function system(name = 'win') {
  if (!SYSTEMS[name]) throw new Error(`--os=${name}: one of ${Object.keys(SYSTEMS).join(', ')}`);
  const [agent, flags] = SYSTEMS[name];
  return { args: agent ? ['--user-agent=' + agent] : [], flags };
}
