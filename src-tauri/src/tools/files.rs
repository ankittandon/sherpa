//! File-system tools. v0 covers the highest-value cases: list, find, move,
//! rename, trash. Paths are expanded (`~`) but otherwise passed through —
//! we trust the user's home directory boundary rather than build a sandbox.
//!
//! Destructive ops (move, rename, trash) are flagged so the agent loop asks
//! for user approval before executing them.

use super::{Tool, ToolError};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn expand_path(input: &str) -> PathBuf {
    if let Some(stripped) = input.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    if input == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(input)
}

// ── list_files ────────────────────────────────────────────────────────────

pub struct ListFilesTool;

#[derive(Deserialize)]
struct ListFilesArgs {
    path: String,
    #[serde(default)]
    recursive: bool,
}

#[async_trait]
impl Tool for ListFilesTool {
    fn name(&self) -> &'static str { "list_files" }
    fn description(&self) -> &'static str {
        "List files and directories at the given path. Supports `~` expansion. \
         Returns up to 200 entries with name, type, size, and modified time."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Absolute or ~-relative path" },
                "recursive": { "type": "boolean", "default": false }
            },
            "required": ["path"]
        })
    }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: ListFilesArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let path = expand_path(&args.path);
        if !path.exists() {
            return Err(ToolError::Failed(format!("path does not exist: {}", path.display())));
        }
        let mut entries = Vec::new();
        list_dir(&path, args.recursive, &mut entries, 0)?;
        if entries.len() > 200 {
            entries.truncate(200);
        }
        Ok(json!({
            "path": path.display().to_string(),
            "count": entries.len(),
            "entries": entries,
        }))
    }
}

fn list_dir(
    path: &Path,
    recursive: bool,
    out: &mut Vec<Value>,
    depth: u32,
) -> Result<(), std::io::Error> {
    if depth > 4 { return Ok(()); }
    let read = std::fs::read_dir(path)?;
    for entry in read.flatten() {
        let meta = entry.metadata()?;
        let kind = if meta.is_dir() { "dir" } else { "file" };
        out.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "path": entry.path().display().to_string(),
            "kind": kind,
            "size": meta.len(),
        }));
        if recursive && meta.is_dir() {
            let _ = list_dir(&entry.path(), true, out, depth + 1);
        }
        if out.len() >= 500 { break; }
    }
    Ok(())
}

// ── find_files ────────────────────────────────────────────────────────────

pub struct FindFilesTool;

#[derive(Deserialize)]
struct FindFilesArgs {
    path: String,
    /// Substring of the filename to match (case-insensitive).
    query: String,
    #[serde(default = "default_max_results")]
    max_results: usize,
}

fn default_max_results() -> usize { 50 }

#[async_trait]
impl Tool for FindFilesTool {
    fn name(&self) -> &'static str { "find_files" }
    fn description(&self) -> &'static str {
        "Recursively search for files whose name contains the given query \
         (case-insensitive). Useful for 'find that doc' style requests."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "query": { "type": "string" },
                "max_results": { "type": "integer", "default": 50 }
            },
            "required": ["path", "query"]
        })
    }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: FindFilesArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let path = expand_path(&args.path);
        let needle = args.query.to_lowercase();
        let mut results = Vec::new();
        find_recursive(&path, &needle, &mut results, args.max_results, 0)?;
        Ok(json!({
            "query": args.query,
            "root": path.display().to_string(),
            "count": results.len(),
            "results": results,
        }))
    }
}

fn find_recursive(
    path: &Path,
    needle: &str,
    out: &mut Vec<Value>,
    max: usize,
    depth: u32,
) -> Result<(), std::io::Error> {
    if depth > 8 || out.len() >= max { return Ok(()); }
    let Ok(read) = std::fs::read_dir(path) else { return Ok(()); };
    for entry in read.flatten() {
        if out.len() >= max { break; }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.to_lowercase().contains(needle) {
            out.push(json!({
                "name": name_str,
                "path": entry.path().display().to_string(),
            }));
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_dir() && !name_str.starts_with('.') {
                let _ = find_recursive(&entry.path(), needle, out, max, depth + 1);
            }
        }
    }
    Ok(())
}

// ── move_file ─────────────────────────────────────────────────────────────

pub struct MoveFileTool;

#[derive(Deserialize)]
struct MoveFileArgs { source: String, destination: String }

#[async_trait]
impl Tool for MoveFileTool {
    fn name(&self) -> &'static str { "move_file" }
    fn description(&self) -> &'static str {
        "Move a file or directory from source to destination. Destructive — \
         requires user approval."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "source": { "type": "string" },
                "destination": { "type": "string" }
            },
            "required": ["source", "destination"]
        })
    }
    fn is_destructive(&self) -> bool { true }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: MoveFileArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let source = expand_path(&args.source);
        let destination = expand_path(&args.destination);
        std::fs::rename(&source, &destination)?;
        Ok(json!({
            "moved": source.display().to_string(),
            "to": destination.display().to_string(),
        }))
    }
}

// ── rename_file ───────────────────────────────────────────────────────────

pub struct RenameFileTool;

#[derive(Deserialize)]
struct RenameFileArgs { path: String, new_name: String }

#[async_trait]
impl Tool for RenameFileTool {
    fn name(&self) -> &'static str { "rename_file" }
    fn description(&self) -> &'static str {
        "Rename a file in place. `new_name` is the new basename, not a path. \
         Destructive — requires user approval."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "new_name": { "type": "string" }
            },
            "required": ["path", "new_name"]
        })
    }
    fn is_destructive(&self) -> bool { true }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: RenameFileArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let source = expand_path(&args.path);
        let parent = source
            .parent()
            .ok_or_else(|| ToolError::Failed("source has no parent directory".into()))?;
        let destination = parent.join(&args.new_name);
        std::fs::rename(&source, &destination)?;
        Ok(json!({
            "renamed": source.display().to_string(),
            "to": destination.display().to_string(),
        }))
    }
}

// ── trash_file ────────────────────────────────────────────────────────────

pub struct TrashFileTool;

#[derive(Deserialize)]
struct TrashFileArgs { path: String }

#[async_trait]
impl Tool for TrashFileTool {
    fn name(&self) -> &'static str { "trash_file" }
    fn description(&self) -> &'static str {
        "Move a file or directory to the macOS Trash (recoverable). \
         Destructive — requires user approval. Uses AppleScript so the file \
         appears in the user's actual Trash, not removed permanently."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        })
    }
    fn is_destructive(&self) -> bool { true }
    async fn execute(&self, args: Value) -> Result<Value, ToolError> {
        let args: TrashFileArgs = serde_json::from_value(args)
            .map_err(|e| ToolError::InvalidArgs(e.to_string()))?;
        let path = expand_path(&args.path);
        if !path.exists() {
            return Err(ToolError::Failed(format!("path does not exist: {}", path.display())));
        }
        let escaped = path.display().to_string().replace('"', "\\\"");
        let script = format!(
            r#"tell application "Finder" to delete (POSIX file "{escaped}" as alias)"#
        );
        let output = std::process::Command::new("osascript")
            .arg("-e")
            .arg(&script)
            .output()?;
        if !output.status.success() {
            return Err(ToolError::Failed(format!(
                "osascript failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(json!({ "trashed": path.display().to_string() }))
    }
}
