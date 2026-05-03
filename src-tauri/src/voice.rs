//! Voice runtime. Holds the recorder + a lazily-loaded Whisper transcriber.
//! Exposes `transcribe(samples)` for the press-release flow.
//!
//! `start_voice_loop` installs the global hotkey, so a press shows the
//! overlay and starts recording, and a release stops recording, transcribes,
//! and runs the agent.

use crate::agent::AgentEvent;
use crate::hotkey::Hotkey;
use crate::recorder::Recorder;
use crate::tts;
use crate::AppState;
use crate::Config;
use sherpa_whisper::Transcriber;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

pub struct Voice {
    pub recorder: Arc<Recorder>,
    pub hotkey: Arc<Hotkey>,
    pub transcriber: Arc<Mutex<Option<Transcriber>>>,
    pub whisper_model: String,
}

impl Voice {
    pub fn new(config: &Config) -> Result<Self, String> {
        let recorder = Arc::new(Recorder::new());
        let hotkey = Arc::new(Hotkey::new(&config.hotkey));
        Ok(Self {
            recorder,
            hotkey,
            transcriber: Arc::new(Mutex::new(None)),
            whisper_model: config.whisper_model.clone(),
        })
    }

    pub async fn ensure_transcriber(&self) -> Result<(), String> {
        let mut guard = self.transcriber.lock().await;
        if guard.is_some() {
            return Ok(());
        }
        let model_name = self.whisper_model.clone();
        let path: PathBuf = Transcriber::find_model(&model_name)
            .ok_or_else(|| format!("Whisper model '{model_name}' not found. Run `./scripts/download_whisper.sh {model_name}`"))?;
        let transcriber = Transcriber::new(&path)?;
        *guard = Some(transcriber);
        Ok(())
    }

    pub async fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        self.ensure_transcriber().await?;
        let mut guard = self.transcriber.lock().await;
        let transcriber = guard.as_mut().ok_or("transcriber not loaded")?;
        let output = transcriber.transcribe(samples)
            .map_err(|e| format!("Transcription failed: {e}"))?;
        Ok(output.text.trim().to_string())
    }
}

/// Install the global hotkey and run the press/release loop forever.
pub async fn start_voice_loop(app: AppHandle) -> Result<(), String> {
    use std::sync::mpsc;

    let state = app.state::<AppState>();
    let voice = state.voice.clone();
    let agent = state.agent.clone();
    let config = state.config.clone();

    // Channel that the (main-thread) hotkey callback uses to wake the async
    // worker. Press = true, release = false.
    let (tx, rx) = mpsc::sync_channel::<bool>(8);
    let tx_press = tx.clone();
    let tx_release = tx;

    voice.hotkey.install(
        move || { let _ = tx_press.send(true); },
        move || { let _ = tx_release.send(false); },
    );

    log::info!("Sherpa ready — hold the configured hotkey to talk");

    // Async worker loop
    loop {
        let event = match rx.recv() {
            Ok(e) => e,
            Err(_) => return Err("hotkey channel closed".into()),
        };

        if event {
            // Press: show overlay, start recording.
            if let Err(err) = voice.recorder.start() {
                log::error!("Recorder start failed: {err}");
                continue;
            }
            if let Some(window) = app.get_webview_window("overlay") {
                let _ = window.show();
                let _ = window.set_focus();
                let _ = app.emit("sherpa://state", "listening");
            }
        } else {
            // Release: stop, transcribe, run the agent.
            let samples = voice.recorder.stop();
            if samples.is_empty() {
                if let Some(window) = app.get_webview_window("overlay") {
                    let _ = window.hide();
                }
                continue;
            }

            let voice_clone = voice.clone();
            let agent_clone = agent.clone();
            let config_clone = config.clone();
            let app_for_agent = app.clone();

            // Run the rest async so we don't block the channel.
            tokio::spawn(async move {
                let transcript = match voice_clone.transcribe(&samples).await {
                    Ok(t) => t,
                    Err(err) => {
                        let _ = app_for_agent.emit(
                            "sherpa://event",
                            AgentEvent::Error { message: format!("Transcription failed: {err}") },
                        );
                        return;
                    }
                };
                if transcript.is_empty() {
                    let _ = app_for_agent.emit(
                        "sherpa://event",
                        AgentEvent::Error { message: "No speech detected.".into() },
                    );
                    return;
                }

                let auto_approve_safe = {
                    let cfg = config_clone.lock().await;
                    cfg.auto_approve_safe
                };
                let speak_responses = {
                    let cfg = config_clone.lock().await;
                    cfg.speak_responses
                };

                let app_emit = app_for_agent.clone();
                let agent_lock = agent_clone.lock().await;
                let result = agent_lock
                    .run(transcript, auto_approve_safe, move |event| {
                        let _ = app_emit.emit("sherpa://event", event);
                    })
                    .await;

                match result {
                    Ok(final_text) => {
                        if speak_responses && !final_text.trim().is_empty() {
                            tts::speak(&final_text).await;
                        }
                    }
                    Err(err) => {
                        let _ = app_for_agent.emit(
                            "sherpa://event",
                            AgentEvent::Error { message: err.to_string() },
                        );
                    }
                }
            });
        }
    }
}
