// Sherpa main entrypoint.
//
// Sherpa is a fully-local Mac desktop agent. The Mac app is the platform
// shell: it owns the global hotkey, the microphone capture loop, the Whisper
// transcriber, the Kokoro TTS bridge, and the ephemeral overlay UI. The
// agent loop and tool execution live behind a clean module boundary so we
// can swap the model backend (Ollama → vllm-mlx) without touching the shell.
//
// Lifecycle:
//   - on launch: read config, set up Tauri overlay window (hidden), warm the
//     Whisper model in a background thread, register the global hotkey.
//   - on hotkey press: show overlay in "listening" state, start recorder.
//   - on hotkey release: stop recorder, transcribe via Whisper, push the
//     transcript into agent::run, stream tool calls + final response back
//     to the overlay, optionally speak the final response via TTS.
//   - the overlay fades on completion or Escape.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod hotkey;
mod model;
mod overlay;
mod recorder;
mod tools;
mod tts;
mod voice;

use std::sync::Arc;
use tauri::Manager;
use tokio::sync::Mutex;

/// Application state shared across Tauri commands.
pub struct AppState {
    pub voice: Arc<voice::Voice>,
    pub agent: Arc<Mutex<agent::Agent>>,
    pub config: Arc<Mutex<Config>>,
}

/// Persisted configuration. Loaded from
/// ~/Library/Application Support/Sherpa/config.json on launch.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Config {
    /// Hotkey identifier; default "left_control". User-configurable.
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// Whisper model size: "tiny", "base", "small", "medium". Default "base".
    #[serde(default = "default_whisper_model")]
    pub whisper_model: String,
    /// Ollama model name, e.g. "qwen2.5:7b" or "llama3.2:3b". Default "qwen2.5:7b".
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    /// Ollama base URL. Default "http://localhost:11434".
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    /// Speak final responses via TTS. Default true.
    #[serde(default = "default_speak_responses")]
    pub speak_responses: bool,
    /// Auto-approve non-destructive tool calls. Default true.
    #[serde(default = "default_auto_approve_safe")]
    pub auto_approve_safe: bool,
}

fn default_hotkey() -> String { "left_control".into() }
fn default_whisper_model() -> String { "base".into() }
fn default_ollama_model() -> String { "qwen2.5:7b".into() }
fn default_ollama_url() -> String { "http://localhost:11434".into() }
fn default_speak_responses() -> bool { true }
fn default_auto_approve_safe() -> bool { true }

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: default_hotkey(),
            whisper_model: default_whisper_model(),
            ollama_model: default_ollama_model(),
            ollama_url: default_ollama_url(),
            speak_responses: default_speak_responses(),
            auto_approve_safe: default_auto_approve_safe(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let path = Self::config_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    fn config_path() -> std::path::PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| std::path::PathBuf::from("~"));
        base.join("Sherpa").join("config.json")
    }
}

#[tokio::main]
async fn main() {
    oslog::OsLogger::new("com.sherpa.app")
        .level_filter(log::LevelFilter::Info)
        .init()
        .ok();

    let config = Config::load();
    log::info!("Sherpa starting with model={} hotkey={}", config.ollama_model, config.hotkey);

    // Build the agent: model client + tool registry.
    let model_client = model::OllamaClient::new(&config.ollama_url, &config.ollama_model);
    let registry = tools::registry::default_registry();
    let agent = agent::Agent::new(Box::new(model_client), registry);

    // Build the voice runtime (hotkey + recorder + Whisper). Whisper model
    // load happens lazily on first transcription, but a future improvement
    // would warm it here so the first hotkey press is fast.
    let voice = voice::Voice::new(&config).expect("Failed to initialize voice runtime");

    let app_state = AppState {
        voice: Arc::new(voice),
        agent: Arc::new(Mutex::new(agent)),
        config: Arc::new(Mutex::new(config)),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            overlay::show_overlay,
            overlay::hide_overlay,
            overlay::approve_tool_call,
            overlay::deny_tool_call,
            overlay::cancel_request,
        ])
        .setup(|app| {
            // Hide the overlay at launch; it'll appear when the hotkey fires.
            if let Some(window) = app.get_webview_window("overlay") {
                let _ = window.hide();
            }

            // Spawn the hotkey listener on the main thread.
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = voice::start_voice_loop(app_handle).await {
                    log::error!("Voice loop exited with error: {err:?}");
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Sherpa failed to start");
}
