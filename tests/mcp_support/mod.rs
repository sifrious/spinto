//! A small MCP client for the tests: it starts the onboarding example's binary the way an agent's
//! MCP client does, and speaks newline-delimited JSON-RPC to it over stdio.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{self, Child, ChildStdin, Command};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

pub const REPLY_TIMEOUT: Duration = Duration::from_secs(30);

/// The onboarding example's directory, where its `.env` lives.
pub fn example_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/onboarding")
}

/// The onboarding example's binary. `cargo build` at the workspace root builds it; set
/// `SPINTO_EXAMPLE_BIN` to use another one.
pub fn example_bin() -> PathBuf {
    let path = std::env::var_os("SPINTO_EXAMPLE_BIN").map_or_else(
        || {
            let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
                || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"),
                PathBuf::from,
            );

            target.join("debug/onboarding")
        },
        PathBuf::from,
    );

    assert!(
        path.exists(),
        "{} doesn't exist: run `cargo build` at the workspace root first",
        path.display()
    );

    path
}

/// The example binary with its working directory and the given environment. The binary reads the
/// example's `.env`, so this names an in-memory database: a test that needs another one says which,
/// and no test opens the database a developer's `.env` points at.
pub fn example(envs: &[(&str, &str)]) -> Command {
    let mut command = Command::new(example_bin());
    command
        .current_dir(example_dir())
        .env("DB_CONNECTION", "sqlite")
        .env("DATABASE_URL", "sqlite::memory:")
        .env("LOG_CHANNEL", "stderr")
        .env("NO_COLOR", "1");

    for (name, value) in envs {
        command.env(name, value);
    }

    command
}

/// An MCP session with `spinto:mcp` over stdio.
pub struct Stdio {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next_id: u64,
    /// Every line the server wrote to stdout, in order.
    pub transcript: Vec<String>,
}

impl Stdio {
    pub fn start(envs: &[(&str, &str)]) -> Self {
        let mut child = example(envs)
            .arg("spinto:mcp")
            .stdin(process::Stdio::piped())
            .stdout(process::Stdio::piped())
            .stderr(process::Stdio::piped())
            .spawn()
            .expect("the example binary starts");

        let stdout = child.stdout.take().expect("stdout");
        let (sender, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });

        // Drain stderr so the server never blocks on a full pipe.
        let stderr = child.stderr.take().expect("stderr");
        thread::spawn(move || for _ in BufReader::new(stderr).lines().map_while(Result::ok) {});

        Self {
            stdin: child.stdin.take(),
            child,
            lines,
            next_id: 0,
            transcript: Vec::new(),
        }
    }

    pub fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        writeln!(stdin, "{message}").expect("write to the server");
        stdin.flush().expect("flush");
    }

    /// Sends a request and waits for the reply with the same ID. Every line stdout carries must be
    /// one JSON-RPC message.
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));

        loop {
            let line = self
                .lines
                .recv_timeout(REPLY_TIMEOUT)
                .unwrap_or_else(|_| panic!("no reply to `{method}` within {REPLY_TIMEOUT:?}"));
            self.transcript.push(line.clone());

            let message: Value = serde_json::from_str(&line).unwrap_or_else(|error| {
                panic!("stdout carried a line that isn't JSON ({error}): {line}")
            });
            assert_eq!(message["jsonrpc"], "2.0", "not JSON-RPC: {line}");

            if message["id"] == id {
                return message;
            }
        }
    }

    /// The legacy handshake: `initialize`, then `notifications/initialized`.
    pub fn initialize(&mut self) -> Value {
        let reply = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "spinto-tests", "version": "0" },
            }),
        );
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));

        reply
    }

    /// Calls a tool and returns the JSON-RPC `result`.
    pub fn call(&mut self, name: &str, arguments: Value) -> Value {
        let reply = self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        assert!(
            reply.get("error").is_none(),
            "`{name}` answered a protocol error: {reply}"
        );

        reply["result"].clone()
    }

    /// Closes stdin, the specification's shutdown signal, and waits for the server to exit.
    pub fn close(mut self) -> process::ExitStatus {
        drop(self.stdin.take());

        for _ in 0..100 {
            if let Some(status) = self.child.try_wait().expect("wait") {
                return status;
            }
            thread::sleep(Duration::from_millis(100));
        }

        let _ = self.child.kill();
        panic!("spinto:mcp didn't exit within 10 seconds of stdin closing");
    }
}

impl Drop for Stdio {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The structured result of a tool call.
pub fn structured(result: &Value) -> &Value {
    &result["structuredContent"]
}

/// The concise text of a tool call: its first content block.
pub fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap_or_default()
}
