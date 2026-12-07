use std::{collections::HashMap, io, sync::Mutex};
use uuid::Uuid;

/// One durable linked account. `sealed` is AES-GCM ciphertext of its tokens.
#[derive(Clone)]
pub struct ConnectionRecord {
    pub id: Uuid,
    pub vault: Uuid,
    pub plugin: String,
    pub provider: String,
    pub account_id: String,
    pub account_email: Option<String>,
    pub scopes: Vec<String>,
    pub expires_at: Option<i64>,
    pub sealed: Vec<u8>,
    pub created_at: i64,
}

/// Host persistence for linked accounts. Every operation is scoped by vault and plugin.
#[async_trait::async_trait]
pub trait ConnectionStore: Send + Sync {
    async fn list(&self, vault: Uuid, plugin: &str) -> io::Result<Vec<ConnectionRecord>>;
    /// Insert, or replace the row with the same id in the same scope.
    async fn save(&self, record: &ConnectionRecord) -> io::Result<()>;
    async fn update_tokens(
        &self,
        vault: Uuid,
        plugin: &str,
        id: Uuid,
        sealed: &[u8],
        expires_at: Option<i64>,
    ) -> io::Result<()>;
    async fn delete(&self, vault: Uuid, plugin: &str, id: Uuid) -> io::Result<()>;
}

/// Process-local persistence for tests and hosts without a database.
#[derive(Default)]
pub struct MemoryConnectionStore(Mutex<HashMap<Uuid, ConnectionRecord>>);

impl MemoryConnectionStore {
    fn rows(&self) -> io::Result<std::sync::MutexGuard<'_, HashMap<Uuid, ConnectionRecord>>> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("OAuth store is unavailable"))
    }

    /// Test inspection of raw rows, including sealed bytes.
    pub fn records(&self) -> Vec<ConnectionRecord> {
        self.rows()
            .map(|rows| rows.values().cloned().collect())
            .unwrap_or_default()
    }
}

#[async_trait::async_trait]
impl ConnectionStore for MemoryConnectionStore {
    async fn list(&self, vault: Uuid, plugin: &str) -> io::Result<Vec<ConnectionRecord>> {
        let mut rows: Vec<_> = self
            .rows()?
            .values()
            .filter(|row| row.vault == vault && row.plugin == plugin)
            .cloned()
            .collect();
        rows.sort_by_key(|row| (row.created_at, row.id));
        Ok(rows)
    }

    async fn save(&self, record: &ConnectionRecord) -> io::Result<()> {
        let mut rows = self.rows()?;
        if rows
            .get(&record.id)
            .is_some_and(|row| row.vault != record.vault || row.plugin != record.plugin)
        {
            return Err(io::Error::other(
                "OAuth connection belongs to another scope",
            ));
        }
        rows.insert(record.id, record.clone());
        Ok(())
    }

    async fn update_tokens(
        &self,
        vault: Uuid,
        plugin: &str,
        id: Uuid,
        sealed: &[u8],
        expires_at: Option<i64>,
    ) -> io::Result<()> {
        let mut rows = self.rows()?;
        let row = rows
            .get_mut(&id)
            .filter(|row| row.vault == vault && row.plugin == plugin)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        row.sealed = sealed.to_vec();
        row.expires_at = expires_at;
        Ok(())
    }

    async fn delete(&self, vault: Uuid, plugin: &str, id: Uuid) -> io::Result<()> {
        let mut rows = self.rows()?;
        if rows
            .get(&id)
            .is_some_and(|row| row.vault == vault && row.plugin == plugin)
        {
            rows.remove(&id);
        }
        Ok(())
    }
}
