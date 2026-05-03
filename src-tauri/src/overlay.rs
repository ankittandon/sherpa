//! Tauri commands the overlay UI invokes. Most of the agent flow is driven
//! from the Rust side and emits events to the frontend; these commands
//! cover the small set of user-initiated actions (approve/deny tool call,
//! cancel the request, hide the overlay).

use crate::AppState;
use tauri::{Manager, State};

#[tauri::command]
pub fn show_overlay(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overlay") {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn hide_overlay(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overlay") {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// User approved the in-flight tool call. The agent loop's approval channel
/// will be wired in the next pass — this is the placeholder command so the
/// frontend's button is connected from day one.
#[tauri::command]
pub fn approve_tool_call(_id: String, _state: State<'_, AppState>) -> Result<(), String> {
    // TODO: signal the agent loop's approval channel for this tool call id.
    log::info!("approve_tool_call: not yet wired to agent loop");
    Ok(())
}

#[tauri::command]
pub fn deny_tool_call(_id: String, _state: State<'_, AppState>) -> Result<(), String> {
    // TODO: signal the agent loop's denial channel for this tool call id.
    log::info!("deny_tool_call: not yet wired to agent loop");
    Ok(())
}

#[tauri::command]
pub fn cancel_request(_state: State<'_, AppState>) -> Result<(), String> {
    // TODO: cancel the in-flight agent run + close overlay.
    log::info!("cancel_request: not yet wired to agent loop");
    Ok(())
}
