# Sherpa

A fully-local Mac desktop agent. Hold a hotkey, speak a request, the agent plans tool calls against your Mac and executes them. The model never leaves your machine.

## What's in here

- **Tauri 2 + Rust backend** owns the global hotkey, microphone capture (cpal), Whisper transcription, the agent loop, and macOS automation.
- **React frontend** is a small ephemeral overlay that shows the agent's progress while it works.
- **Three reusable crates** under `crates/` — copied from the Fluent project — handle audio resampling, Whisper inference, and model file lookup.
- **Ollama** is the default model runtime. Pull any tool-calling model (e.g. `qwen2.5:7b`) and Sherpa hits its local API.

The agent has nine tools out of the box: `list_files`, `find_files`, `move_file`, `rename_file`, `trash_file`, `read_clipboard`, `write_clipboard`, `run_shortcut`, `run_applescript`. Destructive ones (move/rename/trash/applescript/shortcut) are flagged so the overlay can ask for approval before they run.

## Setup

Prerequisites: Rust (rustup), Node 20+, pnpm, and Ollama.

```bash
# Install pnpm if you do not have it
brew install pnpm

# Install Ollama and pull a tool-calling model
brew install ollama
ollama serve &              # starts the daemon in the background
ollama pull qwen2.5:7b      # ~5 GB

# Get the Whisper model Sherpa transcribes with
./scripts/download_whisper.sh base   # ~150 MB

# Frontend deps
pnpm install

# Run the dev build
pnpm tauri dev
```

The first launch will compile a lot of Rust (whisper-rs, llama-cpp-2 deps, Tauri). Expect ~3–5 minutes the first time.

## Usage

Hold **left Control** (configurable in `~/Library/Application Support/Sherpa/config.json`) and speak a request. Release the key. The overlay appears, transcribes, plans, and executes. Press **Escape** any time to cancel.

Example requests to try:

- "What's in my Downloads folder?"
- "Find the PDF about Q4 planning."
- "Copy the contents of the file at ~/notes.md to my clipboard."
- "Run the 'Daily Standup' shortcut with this text: <speak text>."

## Configuration

`~/Library/Application Support/Sherpa/config.json`:

```json
{
  "hotkey": "left_control",
  "whisper_model": "base",
  "ollama_model": "qwen2.5:7b",
  "ollama_url": "http://localhost:11434",
  "speak_responses": true,
  "auto_approve_safe": true
}
```

Hotkey options: `left_control`, `right_control`, `left_option`, `right_option`, `fn_key`. Edit and restart Sherpa.

## Architecture (one paragraph)

Press hotkey → overlay shows "Listening…" → cpal captures mic → release hotkey → audio is resampled to 16 kHz → Whisper transcribes locally → transcript becomes the user message → Ollama returns either a final response or a tool call → Rust executes the tool → result is appended to the conversation → loop until the model gives a final response → Kokoro TTS speaks the response (currently macOS `say` as a placeholder; Kokoro wiring is a TODO) and the overlay fades.

The agent loop is in `src-tauri/src/agent.rs`. The model client is in `src-tauri/src/model.rs`. Tools are in `src-tauri/src/tools/`. The hotkey/recorder/voice loop is in `src-tauri/src/hotkey.rs`, `recorder.rs`, and `voice.rs`. The frontend overlay is in `src/components/Overlay.tsx`.

## Known gaps in this initial commit

- `tts.rs` uses macOS `say` as a stand-in. Kokoro integration is a follow-up.
- Tool-call approval flow emits the prompt but doesn't yet wait for the user's decision before executing — destructive calls are currently auto-denied. Wiring the approval channel is a small follow-up in `agent.rs` + `overlay.rs`.
- The Whisper transcriber loads on first use, not at app startup. A background warmup is a one-line addition in `main.rs`.
- macOS permissions (microphone, accessibility) need to be granted manually on first launch. A guided onboarding flow is a future polish.

## Roadmap

1. Wire the tool-approval channel end to end.
2. Add a vllm-mlx backend alongside Ollama and benchmark the two against each other.
3. Run [MacAgentBench](https://github.com/JetAstra/MacAgentBench) against Sherpa and add ~15 custom tasks. Publish the results.
4. Settings UI for hotkey + model selection (currently config-file only).
5. Voice output via Kokoro instead of `say`.

## License

MIT.
