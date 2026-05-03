//! Run a saved macOS Shortcut by name. This is the single biggest force
//! multiplier on the tool surface: any Shortcut the user has built (or any
//! community shortcut they've added) becomes available to the agent.
//!
//! Implementation: `shortcuts run "<name>" --input-path -` with optional
//! piped stdin, and capture stdout for the result.

use super::{Tool, ToolError};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

pub struct RunShortcutTool;

#[derive(Deserialize)]
struct RunShortcutArgs {
    name: String,
    #[serde(default)]
    input: Option<String>,
}

#[async_trait]
impl Tool for RunShortcutTool {
    fn name(&self) -> &'static str { "run_shortcut" }
    fn description(&self) -> &'static str {
        "Run a saved macOS Shortcut by name. Optionally pipe text input to it. \
         Returns the Shortcut's stdout. Available Shortcuts are whatever the \
         user has saved in the Shortcuts app — list them by name in your \
         response if the user asks what you can do."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Exact Shortcut name as it appears in the Shortcuts app" },
                "input": { "type": "string", "description": "Optional text input to pipe to the Shortcut" }
            },
            "required": ["name"]
        })
    }
    // Conservative: shortcuts can do anything the user has authorized them to
    // do, so we treat this as destructive until we have a per-shortcut allowlist.
    fn is_destructive(&self) -> bool { true }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: RunShortcutArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let mut cmd = Command::new("shortcuts");
        cmd.arg("run").arg(&args.name);
        if args.input.is_some() {
            cmd.arg("--input-path").arg("-");
            cmd.stdin(Stdio::piped());
        }
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        let mut child = cmd.spawn()?;
        if let (Some(input), Some(mut stdin)) = (args.input.as_ref(), child.stdin.take()) {
            stdin.write_all(input.as_bytes())?;
        }
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(ToolError::Failed(format!(
                "shortcut '{}' failed: {}",
                args.name,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(json!({
            "shortcut": args.name,
            "stdout": stdout,
        }))
    }
}
