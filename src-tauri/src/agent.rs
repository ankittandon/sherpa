//! The agent loop.
//!
//! Plain English: send the conversation + tool schemas to the model. If the
//! model returns text, we're done. If it returns tool calls, execute them
//! (asking the user to confirm destructive ones), append the results to the
//! conversation, and loop. Bound by max iterations so a confused model can't
//! spiral forever.

use crate::model::{ChatMessage, ChatResponse, ModelClient, ToolCall};
use crate::tools::{ToolError, ToolRegistry};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const MAX_ITERATIONS: usize = 6;

/// Events emitted to the frontend overlay as the agent works.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// Initial transcription from Whisper.
    Transcript { text: String },
    /// Model is thinking (between tool calls or before final response).
    Thinking,
    /// A tool call has been requested by the model.
    ToolCallStart { id: String, name: String, args: serde_json::Value },
    /// A tool call needs user approval before executing.
    ToolCallAwaitingApproval { id: String, name: String, args: serde_json::Value },
    /// A tool call finished; result is the (truncated) JSON or error string.
    ToolCallResult { id: String, ok: bool, result: String },
    /// The model produced a final text response.
    FinalResponse { text: String },
    /// An unrecoverable error occurred.
    Error { message: String },
}

/// Public agent handle.
pub struct Agent {
    model: Box<dyn ModelClient + Send + Sync>,
    tools: Arc<ToolRegistry>,
}

impl Agent {
    pub fn new(model: Box<dyn ModelClient + Send + Sync>, tools: ToolRegistry) -> Self {
        Self {
            model,
            tools: Arc::new(tools),
        }
    }

    /// Run the agent loop. Caller provides a callback that receives events
    /// as they happen (so the overlay can stream tool calls live), plus an
    /// approval channel for destructive tool calls.
    pub async fn run<F>(
        &self,
        user_input: String,
        auto_approve_safe: bool,
        mut on_event: F,
    ) -> Result<String, AgentError>
    where
        F: FnMut(AgentEvent) + Send,
    {
        on_event(AgentEvent::Transcript { text: user_input.clone() });

        let mut messages = vec![
            ChatMessage::system(self.system_prompt()),
            ChatMessage::user(&user_input),
        ];

        let tool_schemas = self.tools.schemas();

        for _ in 0..MAX_ITERATIONS {
            on_event(AgentEvent::Thinking);

            let response: ChatResponse = self
                .model
                .chat(&messages, &tool_schemas)
                .await
                .map_err(AgentError::Model)?;

            // No tool calls — final response.
            if response.tool_calls.is_empty() {
                let final_text = response.content.clone().unwrap_or_default();
                on_event(AgentEvent::FinalResponse { text: final_text.clone() });
                return Ok(final_text);
            }

            // Append the assistant message (with tool_calls) so the model
            // can correlate the upcoming tool results.
            messages.push(ChatMessage::assistant_with_tool_calls(
                response.content.clone(),
                response.tool_calls.clone(),
            ));

            // Execute each tool call.
            for call in &response.tool_calls {
                let tool_id = call.id.clone();
                let tool_name = call.function.name.clone();
                let args = call.function.arguments.clone();

                let is_destructive = self.tools.is_destructive(&tool_name);

                if is_destructive || !auto_approve_safe {
                    on_event(AgentEvent::ToolCallAwaitingApproval {
                        id: tool_id.clone(),
                        name: tool_name.clone(),
                        args: args.clone(),
                    });
                    // For now, the skateboard auto-rejects destructive calls.
                    // Wire the approval channel from the overlay in the next
                    // pass — the AgentEvent is already emitted, so the UI
                    // can show the prompt; we just don't yet wait for it.
                    let denied = "denied: awaiting approval flow not wired in skateboard";
                    on_event(AgentEvent::ToolCallResult {
                        id: tool_id.clone(),
                        ok: false,
                        result: denied.to_string(),
                    });
                    messages.push(ChatMessage::tool_result(&tool_id, &tool_name, denied));
                    continue;
                }

                on_event(AgentEvent::ToolCallStart {
                    id: tool_id.clone(),
                    name: tool_name.clone(),
                    args: args.clone(),
                });

                let result = self
                    .tools
                    .execute(&tool_name, args)
                    .await;

                match result {
                    Ok(value) => {
                        let serialized = serde_json::to_string(&value)
                            .unwrap_or_else(|_| "<unserializable>".into());
                        on_event(AgentEvent::ToolCallResult {
                            id: tool_id.clone(),
                            ok: true,
                            result: truncate(&serialized, 1000),
                        });
                        messages.push(ChatMessage::tool_result(&tool_id, &tool_name, &serialized));
                    }
                    Err(err) => {
                        let err_str = err.to_string();
                        on_event(AgentEvent::ToolCallResult {
                            id: tool_id.clone(),
                            ok: false,
                            result: err_str.clone(),
                        });
                        messages.push(ChatMessage::tool_result(&tool_id, &tool_name, &format!("error: {err_str}")));
                    }
                }
            }
        }

        Err(AgentError::MaxIterations)
    }

    fn system_prompt(&self) -> String {
        let tool_names: Vec<&str> = self.tools.names();
        format!(
            "You are Sherpa, a helpful agent that runs locally on the user's Mac. \
             You have access to these tools: {}. \
             Plan and call tools to satisfy the user's request. \
             Use the smallest set of tool calls that gets the job done. \
             When you finish, give a short, conversational confirmation of what you did \
             — at most two sentences, since it will be spoken aloud. \
             Never invent file paths; list directories first if you are unsure. \
             Refuse cleanly if a request is unsafe or beyond your tools.",
            tool_names.join(", ")
        )
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}… [truncated, {} bytes total]", &s[..max], s.len())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("model error: {0}")]
    Model(#[from] crate::model::ModelError),
    #[error("tool error: {0}")]
    Tool(#[from] ToolError),
    #[error("agent exceeded max iterations ({MAX_ITERATIONS})")]
    MaxIterations,
}
