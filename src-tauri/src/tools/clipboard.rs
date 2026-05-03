//! Clipboard tools. Read and write the system pasteboard via macOS pbpaste/pbcopy.
//!
//! Why not the Tauri clipboard plugin? Tauri's clipboard plugin has to round-
//! trip through the webview which adds latency and asyncs awkwardly. The
//! pbcopy/pbpaste binaries are always present on macOS and trivial to call.

use super::{Tool, ToolError};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

pub struct ReadClipboardTool;

#[async_trait]
impl Tool for ReadClipboardTool {
    fn name(&self) -> &'static str { "read_clipboard" }
    fn description(&self) -> &'static str { "Read the current text contents of the system clipboard." }
    fn parameters_schema(&self) -> Value {
        json!({ "type": "object", "properties": {}, "required": [] })
    }
    async fn execute(&self, _args: Value) -> Result<Value, ToolError> {
        let output = Command::new("pbpaste").output()?;
        if !output.status.success() {
            return Err(ToolError::Failed("pbpaste failed".into()));
        }
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(json!({ "text": text, "length": text.len() }))
    }
}

pub struct WriteClipboardTool;

#[derive(Deserialize)]
struct WriteClipboardArgs { text: String }

#[async_trait]
impl Tool for WriteClipboardTool {
    fn name(&self) -> &'static str { "write_clipboard" }
    fn description(&self) -> &'static str {
        "Set the system clipboard to the given text. Overwrites whatever was \
         there. Considered destructive only because it overwrites; usually \
         the user wants this when they ask for a transformation."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"]
        })
    }
    fn is_destructive(&self) -> bool { false } // writes are reversible via cmd-z; treat as safe
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: WriteClipboardArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(args.text.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            return Err(ToolError::Failed("pbcopy failed".into()));
        }
        Ok(json!({ "wrote_bytes": args.text.len() }))
    }
}
