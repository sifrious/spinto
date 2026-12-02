use laravel::Application;
use laravel::config::logging::Destination;
use laravel::console::{Console, command};
use rmcp::ServiceExt;

use super::SpintoMcp;

/// Serve Spinto's read-only MCP tools on stdin and stdout, for an agent on this machine.
///
/// An MCP client on this machine starts this command itself. It reads the workflow
/// store with the application's own database access, so it is for local development and for
/// operators who already have a shell on the server.
#[command("spinto:mcp", long_running)]
pub async fn serve_stdio(app: &Application, console: &mut Console) -> laravel::Result<u8> {
    let logs_to_stdout = laravel::config()
        .logging
        .channels
        .iter()
        .any(|channel| channel.destination == Destination::Stdout);

    if logs_to_stdout {
        console.error(
            "The `stdout` log channel would mix log lines into the MCP messages on stdout. \
             Run the command with LOG_CHANNEL=stderr (or another channel without stdout).",
        );

        return Ok(1);
    }

    let server = SpintoMcp::for_application(app.clone())
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|error| laravel::Error::msg(error.to_string()))?;

    server.waiting().await?;

    Ok(0)
}
