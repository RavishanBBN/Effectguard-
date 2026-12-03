use std::{net::SocketAddr, sync::Arc};

use effectguard::{
    api, DemoPaymentTool, EffectEngine, EffectKind, IdempotencySupport, InMemoryOperationStore,
    ReconciliationSupport, ToolContract,
};
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "effectguard=info".into()),
        )
        .init();

    let engine = Arc::new(EffectEngine::new(InMemoryOperationStore::new()));
    engine
        .register_tool(
            ToolContract {
                name: "payments.charge".into(),
                effect: EffectKind::Write,
                idempotency: IdempotencySupport::NativeKey,
                reconciliation: ReconciliationSupport::ByOperationId,
                requires_approval: false,
            },
            Arc::new(DemoPaymentTool::default()),
        )
        .await;

    let address = SocketAddr::from(([127, 0, 0, 1], 3000));
    info!(%address, "EffectGuard listening");
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, api::router(engine)).await?;
    Ok(())
}
