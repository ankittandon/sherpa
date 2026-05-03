//! Default tool set wired up at startup.

use super::{
    applescript::RunAppleScriptTool,
    clipboard::{ReadClipboardTool, WriteClipboardTool},
    files::{FindFilesTool, ListFilesTool, MoveFileTool, RenameFileTool, TrashFileTool},
    shortcuts::RunShortcutTool,
    ToolRegistry,
};

pub fn default_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    // File ops
    registry.register(Box::new(ListFilesTool));
    registry.register(Box::new(FindFilesTool));
    registry.register(Box::new(MoveFileTool));
    registry.register(Box::new(RenameFileTool));
    registry.register(Box::new(TrashFileTool));
    // Clipboard
    registry.register(Box::new(ReadClipboardTool));
    registry.register(Box::new(WriteClipboardTool));
    // Shortcuts / AppleScript bridge
    registry.register(Box::new(RunShortcutTool));
    registry.register(Box::new(RunAppleScriptTool));
    registry
}
