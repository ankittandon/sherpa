//! AppleScript escape hatch. Use sparingly — this tool can do nearly anything
//! the user has authorized. Always destructive, always requires approval.

use super::{Tool, ToolError};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};

pub struct RunAppleScriptTool;

#[derive(Deserialize)]
struct RunAppleScriptArgs { script: String }

#[async_trait]
impl Tool for RunAppleScriptTool {
    fn name(&self) -> &'static str { "run_applescript" }
    fn description(&self) -> &'static str {
        "Run a raw AppleScript snippet. Use this only when no specific tool \
         covers the task — for example, controlling Mail, Calendar, Notes, \
         or another GUI app. Always destructive: requires user approval."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "script": {
                    "type": "string",
                    "description": "AppleScript source. Will be passed to osascript -e."
                }
            },
            "required": ["script"]
        })
    }
    fn is_destructive(&self) -> bool { true }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: RunAppleScriptArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let output = std::process::Command::new("osascript")
            .arg("-e")
            .arg(&args.script)
            .output()?;
        if !output.status.success() {
            return Err(ToolError::Failed(format!(
                "osascript failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(json!({
            "stdout": String::from_utf8_lossy(&output.stdout).trim().to_string()
        }))
    }
}
