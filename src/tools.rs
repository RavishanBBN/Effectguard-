use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::domain::OperationRequest;

#[derive(Debug, Clone, PartialEq)]
pub enum ToolOutcome {
    Succeeded(Value),
    DefiniteFailure(String),
    /// The request may have committed, but its acknowledgement was lost.
    Unknown(String),
}

#[async_trait]
pub trait Tool: Send + Sync {
    async fn execute(
        &self,
        request: &OperationRequest,
        idempotency_key: Option<&str>,
    ) -> ToolOutcome;

    async fn reconcile(&self, operation_id: &str) -> ToolOutcome;
}

/// A deterministic external-service simulator for demos and fault-injection tests.
///
/// Supported `arguments.fault` values:
/// - `definite_failure`: the effect definitely did not commit.
/// - `timeout_after_commit`: the effect committed but the acknowledgement was lost.
#[derive(Debug, Clone, Default)]
pub struct DemoPaymentTool {
    committed: Arc<Mutex<HashMap<String, Value>>>,
}

#[async_trait]
impl Tool for DemoPaymentTool {
    async fn execute(
        &self,
        request: &OperationRequest,
        idempotency_key: Option<&str>,
    ) -> ToolOutcome {
        let key = idempotency_key.unwrap_or(&request.operation_id);

        if let Some(existing) = self.committed.lock().await.get(key).cloned() {
            return ToolOutcome::Succeeded(existing);
        }

        let fault = request
            .arguments
            .get("fault")
            .and_then(Value::as_str)
            .unwrap_or("none");

        if fault == "definite_failure" {
            return ToolOutcome::DefiniteFailure("simulated provider rejection".into());
        }

        let result = json!({
            "provider_payment_id": format!("pay_{key}"),
            "amount": request.arguments.get("amount").cloned().unwrap_or(Value::Null),
            "currency": request.arguments.get("currency").cloned().unwrap_or(Value::Null)
        });
        self.committed
            .lock()
            .await
            .insert(key.to_owned(), result.clone());

        if fault == "timeout_after_commit" {
            ToolOutcome::Unknown("connection lost after provider commit".into())
        } else {
            ToolOutcome::Succeeded(result)
        }
    }

    async fn reconcile(&self, operation_id: &str) -> ToolOutcome {
        match self.committed.lock().await.get(operation_id).cloned() {
            Some(result) => ToolOutcome::Succeeded(result),
            None => ToolOutcome::DefiniteFailure("provider has no matching effect".into()),
        }
    }
}
