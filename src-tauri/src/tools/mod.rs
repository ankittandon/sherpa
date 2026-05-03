//! Tool registry. Each tool is a small struct that implements the `Tool`
//! trait. The agent loop asks the registry for schemas (to send to the
//! model) and dispatches tool calls by name.
//!
//! Adding a new tool: implement `Tool` for a new struct, push it into
//! `default_registry()`. The model sees its JSON schema automatically.

pub mod applescript;
pub mod clipboard;
pub mod files;
pub mod registry;
pub mod shortcuts;

use async_trait::async_trait;
use serde_json::Value;

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn parameters_schema(&self) -> Value;
    fn is_destructive(&self) -> bool { false }
    async fn execute(&self, args: Value) -> Result<Value, ToolError>;
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("execution failed: {0}")]
    Failed(String),
}

pub struct ToolRegistry {
    tools: Vec<Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.push(tool);
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.tools.iter().map(|t| t.name()).collect()
    }

    pub fn schemas(&self) -> Vec<Value> {
        self.tools
            .iter()
            .map(|t| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": t.name(),
                        "description": t.description(),
                        "parameters": t.parameters_schema(),
                    }
                })
            })
            .collect()
    }

    pub fn is_destructive(&self, name: &str) -> bool {
        self.tools
            .iter()
            .find(|t| t.name() == name)
            .map(|t| t.is_destructive())
            .unwrap_or(true) // unknown tools default to destructive (= require approval)
    }

    pub async fn execute(&self, name: &str, args: Value) -> Result<Value, ToolError> {
        match self.tools.iter().find(|t| t.name() == name) {
            Some(tool) => tool.execute(args).await,
            None => Err(ToolError::Failed(format!("unknown tool: {name}"))),
        }
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}
