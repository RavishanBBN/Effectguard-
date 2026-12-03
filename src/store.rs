use std::{collections::HashMap, sync::Arc};

use tokio::sync::Mutex;

use crate::domain::OperationRecord;

#[derive(Debug, Clone)]
pub struct InMemoryOperationStore {
    records: Arc<Mutex<HashMap<String, OperationRecord>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InsertResult {
    Inserted(OperationRecord),
    Existing(OperationRecord),
}

impl Default for InMemoryOperationStore {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryOperationStore {
    pub fn new() -> Self {
        Self {
            records: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn insert_or_get(&self, record: OperationRecord) -> InsertResult {
        let mut records = self.records.lock().await;
        if let Some(existing) = records.get(&record.request.operation_id) {
            return InsertResult::Existing(existing.clone());
        }

        records.insert(record.request.operation_id.clone(), record.clone());
        InsertResult::Inserted(record)
    }

    pub async fn get(&self, operation_id: &str) -> Option<OperationRecord> {
        self.records.lock().await.get(operation_id).cloned()
    }

    pub async fn replace(&self, record: OperationRecord) {
        self.records
            .lock()
            .await
            .insert(record.request.operation_id.clone(), record);
    }
}
