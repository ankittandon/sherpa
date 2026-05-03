// The ephemeral Spotlight-style overlay. Listens for `sherpa://state` and
// `sherpa://event` events from the Rust side; renders the agent's progress
// in three loose phases: listening → thinking + acting → done.

import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { ToolStream, ToolCall } from "./ToolStream";

type Phase = "idle" | "listening" | "thinking" | "done" | "error";

type AgentEvent =
  | { type: "transcript"; text: string }
  | { type: "thinking" }
  | { type: "tool_call_start"; id: string; name: string; args: unknown }
  | { type: "tool_call_awaiting_approval"; id: string; name: string; args: unknown }
  | { type: "tool_call_result"; id: string; ok: boolean; result: string }
  | { type: "final_response"; text: string }
  | { type: "error"; message: string };

export function Overlay() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [transcript, setTranscript] = useState<string>("");
  const [toolCalls, setToolCalls] = useState<ToolCall[]>([]);
  const [finalResponse, setFinalResponse] = useState<string>("");
  const [errorMessage, setErrorMessage] = useState<string>("");

  useEffect(() => {
    let unlistenState: (() => void) | null = null;
    let unlistenEvent: (() => void) | null = null;

    listen<string>("sherpa://state", (e) => {
      if (e.payload === "listening") {
        setPhase("listening");
        setTranscript("");
        setToolCalls([]);
        setFinalResponse("");
        setErrorMessage("");
      }
    }).then((fn) => { unlistenState = fn; });

    listen<AgentEvent>("sherpa://event", (e) => {
      const ev = e.payload;
      switch (ev.type) {
        case "transcript":
          setTranscript(ev.text);
          setPhase("thinking");
          break;
        case "thinking":
          setPhase("thinking");
          break;
        case "tool_call_start":
          setToolCalls((prev) => [
            ...prev,
            { id: ev.id, name: ev.name, args: ev.args, status: "running" },
          ]);
          break;
        case "tool_call_awaiting_approval":
          setToolCalls((prev) => [
            ...prev,
            { id: ev.id, name: ev.name, args: ev.args, status: "pending" },
          ]);
          break;
        case "tool_call_result":
          setToolCalls((prev) =>
            prev.map((c) =>
              c.id === ev.id
                ? { ...c, status: ev.ok ? "ok" : "err", result: ev.result }
                : c
            )
          );
          break;
        case "final_response":
          setFinalResponse(ev.text);
          setPhase("done");
          // Auto-hide after a short delay so the user can read the response.
          setTimeout(() => {
            invoke("hide_overlay").catch(() => {});
            setPhase("idle");
          }, 4500);
          break;
        case "error":
          setErrorMessage(ev.message);
          setPhase("error");
          setTimeout(() => {
            invoke("hide_overlay").catch(() => {});
            setPhase("idle");
          }, 4500);
          break;
      }
    }).then((fn) => { unlistenEvent = fn; });

    // Esc cancels.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        invoke("cancel_request").catch(() => {});
        invoke("hide_overlay").catch(() => {});
        setPhase("idle");
      }
    };
    window.addEventListener("keydown", onKey);

    return () => {
      unlistenState?.();
      unlistenEvent?.();
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  if (phase === "idle") return null;

  return (
    <div className="overlay">
      <span className={`state-pill ${phase}`}>
        {phase === "listening" && "Listening…"}
        {phase === "thinking" && "Thinking…"}
        {phase === "done" && "Done"}
        {phase === "error" && "Error"}
      </span>

      {transcript && <div className="transcript">{transcript}</div>}

      <ToolStream calls={toolCalls} />

      {finalResponse && <div className="final">{finalResponse}</div>}
      {errorMessage && <div className="final">{errorMessage}</div>}
    </div>
  );
}
