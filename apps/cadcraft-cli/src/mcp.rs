use super::args::{McpArgs, McpTarget};
use super::error::{CliError, Result};

/// Serve MCP on stdin and stdout against the running app or a headless session held to the roots given.
pub(crate) fn mcp(a: &McpArgs) -> Result {
    let backend: Box<dyn cadcraft_mcp::Backend> = match a.target() {
        McpTarget::Connect { addr, lazy: true, launch } => Box::new(cadcraft_mcp::Remote::lazy(&addr, launch)),
        McpTarget::Connect { addr, .. } => match cadcraft_mcp::Remote::connect(&addr) {
            Ok(r) => Box::new(r),
            Err(source) => return Err(CliError::McpConnect { addr, source }),
        },
        McpTarget::Headless { read_root, write_root } => {
            let roots = cadcraft_engine::file_access::AutomationRoots::new(
                read_root.as_deref().map(std::path::Path::new),
                write_root.as_deref().map(std::path::Path::new),
            )
            .map_err(CliError::AutomationRoots)?;
            Box::new(cadcraft_mcp::Headless::default().with_automation_roots(roots))
        }
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    // craneye: this is Craneye CAD's server (the upstream profile is the library's default).
    cadcraft_mcp::Server::with_profile(backend, cadcraft_mcp::Profile::craneye()).serve(stdin.lock(), stdout.lock())?;
    Ok(())
}
