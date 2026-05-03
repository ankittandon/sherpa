// Live log of tool calls inside the overlay. Each tool call is one row that
// updates in place from running → ok/err. Pending calls show approve/deny.

import { invoke } from "@tauri-apps/api/core";

export type ToolStatus = "running" | "ok" | "err" | "pending";

export interface ToolCall {
  id: string;
  name: string;
  args: unknown;
  status: ToolStatus;
  result?: string;
}

export function ToolStream({ calls }: { calls: ToolCall[] }) {
  if (calls.length === 0) return null;

  return (
    <div className="tool-stream">
      {calls.map((call) => (
        <ToolRow key={call.id} call={call} />
      ))}
    </div>
  );
}

function ToolRow({ call }: { call: ToolCall }) {
  const statusLabel =
    call.status === "running" ? "running…" :
    call.status === "ok"      ? "done" :
    call.status === "err"     ? "failed" :
                                "needs approval";

  return (
    <div>
      <div className={`tool-row ${call.status}`}>
        <span className="tool-name">{call.name}</span>
        <span className="tool-status">{statusLabel}</span>
      </div>
      {call.status === "pending" && (
        <div className="approval-row">
          <button
            className="approve"
            onClick={() => invoke("approve_tool_call", { id: call.id }).catch(() => {})}
          >
            Approve
          </button>
          <button
            className="deny"
            onClick={() => invoke("deny_tool_call", { id: call.id }).catch(() => {})}
          >
            Deny
          </button>
        </div>
      )}
    </div>
  );
}
