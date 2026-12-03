use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::RwLock;

use crate::{
    domain::{
        IdempotencySupport, OperationRecord, OperationRequest, OperationState,
        ReconciliationSupport, ToolContract,
    },
    store::{InMemoryOperationStore, InsertResult},
    tools::{Tool, ToolOutcome},
};

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("operation_id, workflow_id, and tool must be non-empty")]
    InvalidRequest,
    #[error("tool contract not registered: {0}")]
    UnknownTool(String),
    #[error("operation id was reused with different tool arguments")]
    OperationConflict,
    #[error("operation not found: {0}")]
    NotFound(String),
    #[error("operation is not awaiting reconciliation")]
    NotReconciliableState,
    #[error("tool does not support reconciliation: {0}")]
    ReconciliationUnsupported(String),
}

#[derive(Clone)]
pub struct EffectEngine {
    store: InMemoryOperationStore,
    contracts: Arc<RwLock<HashMap<String, ToolContract>>>,
    tools: Arc<RwLock<HashMap<String, Arc<dyn Tool>>>>,
}

impl EffectEngine {
    pub fn new(store: InMemoryOperationStore) -> Self {
        Self {
            store,
            contracts: Arc::new(RwLock::new(HashMap::new())),
            tools: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn register_tool(&self, contract: ToolContract, tool: Arc<dyn Tool>) {
        self.tools.write().await.insert(contract.name.clone(), tool);
        self.contracts
            .write()
            .await
            .insert(contract.name.clone(), contract);
    }

    pub async fn execute(&self, request: OperationRequest) -> Result<OperationRecord, EngineError> {
        validate_request(&request)?;

        let contract = self
            .contracts
            .read()
            .await
            .get(&request.tool)
            .cloned()
            .ok_or_else(|| EngineError::UnknownTool(request.tool.clone()))?;
        let tool = self
            .tools
            .read()
            .await
            .get(&request.tool)
            .cloned()
            .ok_or_else(|| EngineError::UnknownTool(request.tool.clone()))?;

        let fingerprint = fingerprint(&request);
        let record = OperationRecord::new(request, fingerprint.clone(), now_ms());
        let mut record = match self.store.insert_or_get(record).await {
            InsertResult::Existing(existing) => {
                if existing.request_fingerprint != fingerprint {
                    return Err(EngineError::OperationConflict);
                }
                return Ok(existing);
            }
            InsertResult::Inserted(record) => record,
        };

        if contract.requires_approval {
            record.state = OperationState::Rejected;
            record.error = Some("approval workflow is required but not yet configured".into());
            record.updated_at_unix_ms = now_ms();
            self.store.replace(record.clone()).await;
            return Ok(record);
        }

        record.state = OperationState::Executing;
        record.attempts = 1;
        record.updated_at_unix_ms = now_ms();
        self.store.replace(record.clone()).await;

        let execution_request = record.request.clone();
        let idempotency_key = match contract.idempotency {
            IdempotencySupport::NativeKey => Some(execution_request.operation_id.as_str()),
            IdempotencySupport::Unsupported => None,
        };
        let outcome = tool.execute(&execution_request, idempotency_key).await;
        apply_outcome(&mut record, outcome);
        self.store.replace(record.clone()).await;
        Ok(record)
    }

    pub async fn get(&self, operation_id: &str) -> Result<OperationRecord, EngineError> {
        self.store
            .get(operation_id)
            .await
            .ok_or_else(|| EngineError::NotFound(operation_id.to_owned()))
    }

    pub async fn reconcile(&self, operation_id: &str) -> Result<OperationRecord, EngineError> {
        let mut record = self.get(operation_id).await?;
        if record.state != OperationState::OutcomeUnknown {
            return Err(EngineError::NotReconciliableState);
        }

        let contract = self
            .contracts
            .read()
            .await
            .get(&record.request.tool)
            .cloned()
            .ok_or_else(|| EngineError::UnknownTool(record.request.tool.clone()))?;
        if contract.reconciliation == ReconciliationSupport::Unsupported {
            return Err(EngineError::ReconciliationUnsupported(
                record.request.tool.clone(),
            ));
        }

        let tool = self
            .tools
            .read()
            .await
            .get(&record.request.tool)
            .cloned()
            .ok_or_else(|| EngineError::UnknownTool(record.request.tool.clone()))?;
        apply_outcome(&mut record, tool.reconcile(operation_id).await);
        self.store.replace(record.clone()).await;
        Ok(record)
    }
}

fn apply_outcome(record: &mut OperationRecord, outcome: ToolOutcome) {
    record.updated_at_unix_ms = now_ms();
    match outcome {
        ToolOutcome::Succeeded(result) => {
            record.state = OperationState::Succeeded;
            record.result = Some(result);
            record.error = None;
        }
        ToolOutcome::DefiniteFailure(error) => {
            record.state = OperationState::Failed;
            record.result = None;
            record.error = Some(error);
        }
        ToolOutcome::Unknown(error) => {
            record.state = OperationState::OutcomeUnknown;
            record.result = None;
            record.error = Some(error);
        }
    }
}

fn validate_request(request: &OperationRequest) -> Result<(), EngineError> {
    if request.operation_id.trim().is_empty()
        || request.workflow_id.trim().is_empty()
        || request.tool.trim().is_empty()
    {
        return Err(EngineError::InvalidRequest);
    }
    Ok(())
}

fn fingerprint(request: &OperationRequest) -> String {
    let canonical = serde_json::json!({
        "workflow_id": request.workflow_id,
        "tool": request.tool,
        "arguments": canonicalize(&request.arguments),
    });
    let bytes = serde_json::to_vec(&canonical).expect("JSON value serialization cannot fail");
    format!("{:x}", Sha256::digest(bytes))
}

fn canonicalize(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted = map
                .iter()
                .map(|(key, value)| (key.clone(), canonicalize(value)))
                .collect::<BTreeMap<_, _>>();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(values) => Value::Array(values.iter().map(canonicalize).collect()),
        _ => value.clone(),
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::{domain::EffectKind, tools::DemoPaymentTool};

    fn payment_contract() -> ToolContract {
        ToolContract {
            name: "payments.charge".into(),
            effect: EffectKind::Write,
            idempotency: IdempotencySupport::NativeKey,
            reconciliation: ReconciliationSupport::ByOperationId,
            requires_approval: false,
        }
    }

    fn request(arguments: Value) -> OperationRequest {
        OperationRequest {
            operation_id: "op_123".into(),
            workflow_id: "wf_123".into(),
            tool: "payments.charge".into(),
            arguments,
        }
    }

    async fn engine() -> EffectEngine {
        let engine = EffectEngine::new(InMemoryOperationStore::new());
        engine
            .register_tool(payment_contract(), Arc::new(DemoPaymentTool::default()))
            .await;
        engine
    }

    #[tokio::test]
    async fn duplicate_request_returns_the_original_record() {
        let engine = engine().await;
        let original = engine
            .execute(request(json!({"amount": 42, "currency": "USD"})))
            .await
            .unwrap();
        let duplicate = engine
            .execute(request(json!({"currency": "USD", "amount": 42})))
            .await
            .unwrap();

        assert_eq!(original, duplicate);
        assert_eq!(duplicate.attempts, 1);
        assert_eq!(duplicate.state, OperationState::Succeeded);
    }

    #[tokio::test]
    async fn reusing_an_id_with_different_arguments_is_rejected() {
        let engine = engine().await;
        engine
            .execute(request(json!({"amount": 42})))
            .await
            .unwrap();
        let error = engine
            .execute(request(json!({"amount": 43})))
            .await
            .unwrap_err();

        assert!(matches!(error, EngineError::OperationConflict));
    }

    #[tokio::test]
    async fn unknown_commit_is_resolved_without_reexecuting_the_effect() {
        let engine = engine().await;
        let unknown = engine
            .execute(request(json!({
                "amount": 42,
                "currency": "USD",
                "fault": "timeout_after_commit"
            })))
            .await
            .unwrap();
        assert_eq!(unknown.state, OperationState::OutcomeUnknown);

        let resolved = engine.reconcile("op_123").await.unwrap();
        assert_eq!(resolved.state, OperationState::Succeeded);
        assert_eq!(resolved.attempts, 1);
    }
}
