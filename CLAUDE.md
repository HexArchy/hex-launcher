@AGENTS.md

## Claude Code specifics

* The project MCP server `hex-dev` (`.mcp.json`) is the way to build, launch off-screen and screenshot the UI. Approve it once when Claude Code asks; it only works inside this repo. First start compiles it (`cargo build -p hex-mcp-dev` beforehand avoids a slow first connect).
* Code, comments and commit messages are in English; UI strings in Russian and English.
