use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::json;

use crate::{domain::OperationRequest, EffectEngine, EngineError};

pub fn router(engine: Arc<EffectEngine>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/operations", post(execute))
        .route("/v1/operations/{operation_id}", get(get_operation))
        .route("/v1/operations/{operation_id}/reconcile", post(reconcile))
        .with_state(engine)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({"status": "ok"}))
}

async fn execute(
    State(engine): State<Arc<EffectEngine>>,
    Json(request): Json<OperationRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let record = engine.execute(request).await?;
    let status = match record.state {
        crate::OperationState::OutcomeUnknown => StatusCode::ACCEPTED,
        _ => StatusCode::OK,
    };
    Ok((status, Json(record)))
}

async fn get_operation(
    State(engine): State<Arc<EffectEngine>>,
    Path(operation_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(engine.get(&operation_id).await?))
}

async fn reconcile(
    State(engine): State<Arc<EffectEngine>>,
    Path(operation_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(engine.reconcile(&operation_id).await?))
}

struct ApiError(EngineError);

impl From<EngineError> for ApiError {
    fn from(value: EngineError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            EngineError::InvalidRequest => StatusCode::BAD_REQUEST,
            EngineError::UnknownTool(_) | EngineError::NotFound(_) => StatusCode::NOT_FOUND,
            EngineError::OperationConflict | EngineError::NotReconciliableState => {
                StatusCode::CONFLICT
            }
            EngineError::ReconciliationUnsupported(_) => StatusCode::UNPROCESSABLE_ENTITY,
        };
        (status, Json(json!({"error": self.0.to_string()}))).into_response()
    }
}
