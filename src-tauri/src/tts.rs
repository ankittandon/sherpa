//! Text-to-speech. Skateboard uses macOS's built-in `say`. Swap in Kokoro
//! later by replacing the body of `speak()` with a call into kokoro-micro
//! mirroring Fluent's `screamer_tts_helper` approach.

use tokio::process::Command;

pub async fn speak(text: &str) {
    if text.trim().is_empty() {
        return;
    }
    // Cap the spoken response so a verbose model can't filibuster.
    let trimmed: String = text.chars().take(600).collect();

    let mut cmd = Command::new("say");
    cmd.arg(trimmed);
    if let Err(err) = cmd.spawn() {
        log::warn!("`say` failed to spawn: {err}");
    }
}
