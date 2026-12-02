//! `spinto:mcp` over stdio, started the way an agent's MCP client starts it: as the example
//! application's binary, speaking newline-delimited JSON-RPC.

#![cfg(feature = "mcp")]

mod mcp_support;

use mcp_support::{Stdio, example, structured};
use serde_json::json;

/// The memory store: nothing to list, and no database needed for the handshake.
const NO_DATABASE: &[(&str, &str)] = &[("WORKFLOW_STORE", "memory")];

#[test]
fn a_legacy_client_initializes_lists_the_tools_and_calls_one() {
    let mut server = Stdio::start(NO_DATABASE);

    let reply = server.initialize();
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(reply["result"]["serverInfo"]["name"], "spinto");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    assert!(reply["result"]["capabilities"]["resources"].is_object());

    let reply = server.request("tools/list", json!({}));
    let names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(names.len(), 16);
    assert!(names.contains(&"inspect_workflow_run"));
    assert!(names.contains(&"search_workflows"));

    let result = server.call("get_runtime_capabilities", json!({}));
    assert_eq!(structured(&result)["contractVersion"], "spinto.v1");
    assert_eq!(structured(&result)["tool"], "get_runtime_capabilities");

    assert!(server.close().success());
}

#[test]
fn a_current_client_discovers_and_calls_without_a_handshake() {
    let mut server = Stdio::start(NO_DATABASE);
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "spinto-tests", "version": "0" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });

    let reply = server.request("server/discover", json!({ "_meta": meta }));
    assert_eq!(reply["result"]["resultType"], "complete");
    assert!(
        reply["result"]["supportedVersions"]
            .as_array()
            .is_some_and(|versions| versions.contains(&json!("2026-07-28")))
    );

    let reply = server.request("tools/list", json!({ "_meta": meta }));
    assert_eq!(reply["result"]["ttlMs"], 0);
    assert_eq!(reply["result"]["tools"].as_array().map(Vec::len), Some(16));

    let reply = server.request(
        "tools/call",
        json!({ "name": "search_workflows", "arguments": { "query": "a" }, "_meta": meta }),
    );
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(
        reply["result"]["structuredContent"]["error"]["kind"],
        "invalidArgument"
    );

    let reply = server.request("resources/templates/list", json!({ "_meta": meta }));
    assert_eq!(
        reply["result"]["resourceTemplates"][0]["uriTemplate"],
        "spinto://runs/{run_id}"
    );

    assert!(server.close().success());
}

#[test]
fn every_line_on_stdout_is_a_protocol_message() {
    let mut server = Stdio::start(NO_DATABASE);
    server.initialize();
    server.request("tools/list", json!({}));
    server.call("list_workflow_definitions", json!({}));

    // `request` already parsed each line as JSON-RPC; nothing else may appear in between.
    assert!(server.transcript.len() >= 3);
    assert!(server.close().success());
}

#[test]
fn the_command_refuses_to_log_into_its_own_protocol_stream() {
    let output = example(&[("LOG_CHANNEL", "stdout"), ("WORKFLOW_STORE", "memory")])
        .arg("spinto:mcp")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the example binary runs");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("LOG_CHANNEL=stderr"));
}

#[test]
fn the_command_is_off_when_spinto_is() {
    let output = example(&[("SPINTO_ENABLED", "false"), ("WORKFLOW_STORE", "memory")])
        .arg("spinto:mcp")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the example binary runs");

    // The provider registers Spinto's commands only when Spinto is on.
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown command `spinto:mcp`"));
}
