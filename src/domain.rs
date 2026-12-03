use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    ReadOnly,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdempotencySupport {
    NativeKey,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconciliationSupport {
    ByOperationId,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolContract {
    pub name: String,
    pub effect: EffectKind,
    pub idempotency: IdempotencySupport,
    pub reconciliation: ReconciliationSupport,
    #[serde(default)]
    pub requires_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationRequest {
    /// Identity of one logical effect. Retries must reuse this value.
    pub operation_id: String,
    pub workflow_id: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationState {
    Received,
    Executing,
    Succeeded,
    Failed,
    OutcomeUnknown,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationRecord {
    pub request: OperationRequest,
    pub request_fingerprint: String,
    pub state: OperationState,
    pub attempts: u32,
    pub result: Option<Value>,
    pub error: Option<String>,
    pub created_at_unix_ms: u128,
    pub updated_at_unix_ms: u128,
}

impl OperationRecord {
    pub fn new(request: OperationRequest, request_fingerprint: String, now_ms: u128) -> Self {
        Self {
            request,
            request_fingerprint,
            state: OperationState::Received,
            attempts: 0,
            result: None,
            error: None,
            created_at_unix_ms: now_ms,
            updated_at_unix_ms: now_ms,
        }
    }
}
