//! hex-mcp-dev: MCP server (stdio) for AI-assisted development of this repository. Registered in the repo-root `.mcp.json`.
//! Protocol: MCP 2026-07-28 via rmcp 3.x (older revisions are negotiated down by the SDK). stdout carries protocol messages only.
mod cdp;
mod job;
mod checks;
mod repo;
mod session;
mod tools;

use rmcp::ServiceExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let repo = match repo::Repo::find() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("hex-mcp-dev: {e}");
            std::process::exit(2);
        }
    };
    let service = tools::DevServer::new(repo).serve((tokio::io::stdin(), tokio::io::stdout())).await?;
    service.waiting().await?;
    Ok(())
}
