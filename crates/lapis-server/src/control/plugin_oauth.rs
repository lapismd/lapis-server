use super::{Control, engine, unavailable};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use lapis_app_core::plugin_oauth::{ConnectionRecord, ConnectionStore};
use std::{io, sync::Arc};
use uuid::Uuid;

const COLUMNS: &str =
    "id,vault_id,plugin_id,provider,account_id,account_email,scopes,expires_at,sealed,created_at";

/// Plugin OAuth rows in the installation control database. Rows hold only
/// sealed token bytes; the key never enters this module.
pub struct PluginOAuthStore(pub Arc<Control>);

fn row(row: &turso::Row) -> io::Result<ConnectionRecord> {
    let text = |i| row.get::<String>(i).map_err(engine);
    let uuid = |value: String| Uuid::parse_str(&value).map_err(|_| unavailable());
    Ok(ConnectionRecord {
        id: uuid(text(0)?)?,
        vault: uuid(text(1)?)?,
        plugin: text(2)?,
        provider: text(3)?,
        account_id: text(4)?,
        account_email: row.get(5).map_err(engine)?,
        scopes: serde_json::from_str(&text(6)?).map_err(|_| unavailable())?,
        expires_at: row.get(7).map_err(engine)?,
        sealed: STANDARD.decode(text(8)?).map_err(|_| unavailable())?,
        created_at: row.get(9).map_err(engine)?,
    })
}

#[async_trait::async_trait]
impl ConnectionStore for PluginOAuthStore {
    async fn list(&self, vault: Uuid, plugin: &str) -> io::Result<Vec<ConnectionRecord>> {
        let guard = self.0.connection.lock().await;
        let mut rows = guard
            .as_ref()
            .ok_or_else(unavailable)?
            .query(
                &format!("SELECT {COLUMNS} FROM plugin_oauth_connections WHERE vault_id=? AND plugin_id=? ORDER BY created_at, id LIMIT 64"),
                turso::params![vault.to_string(), plugin],
            )
            .await
            .map_err(engine)?;
        let mut result = Vec::new();
        while let Some(found) = rows.next().await.map_err(engine)? {
            result.push(row(&found)?);
        }
        Ok(result)
    }

    async fn save(&self, record: &ConnectionRecord) -> io::Result<()> {
        let guard = self.0.connection.lock().await;
        let db = guard.as_ref().ok_or_else(unavailable)?;
        // A replacement must stay in the scope that created the row.
        let mut owner = db
            .query(
                "SELECT vault_id,plugin_id FROM plugin_oauth_connections WHERE id=?",
                [record.id.to_string()],
            )
            .await
            .map_err(engine)?;
        if let Some(found) = owner.next().await.map_err(engine)?
            && (found.get::<String>(0).map_err(engine)? != record.vault.to_string()
                || found.get::<String>(1).map_err(engine)? != record.plugin)
        {
            return Err(io::Error::other(
                "OAuth connection belongs to another scope",
            ));
        }
        drop(owner);
        db.execute(
            &format!("INSERT OR REPLACE INTO plugin_oauth_connections({COLUMNS}) VALUES (?,?,?,?,?,?,?,?,?,?)"),
            turso::params![
                record.id.to_string(),
                record.vault.to_string(),
                record.plugin.as_str(),
                record.provider.as_str(),
                record.account_id.as_str(),
                record.account_email.clone(),
                serde_json::to_string(&record.scopes).map_err(|_| unavailable())?,
                record.expires_at,
                STANDARD.encode(&record.sealed),
                record.created_at
            ],
        )
        .await
        .map_err(engine)?;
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
        let guard = self.0.connection.lock().await;
        let changed = guard
            .as_ref()
            .ok_or_else(unavailable)?
            .execute(
                "UPDATE plugin_oauth_connections SET sealed=?, expires_at=? WHERE id=? AND vault_id=? AND plugin_id=?",
                turso::params![STANDARD.encode(sealed), expires_at, id.to_string(), vault.to_string(), plugin],
            )
            .await
            .map_err(engine)?;
        if changed != 1 {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(())
    }

    async fn delete(&self, vault: Uuid, plugin: &str, id: Uuid) -> io::Result<()> {
        let guard = self.0.connection.lock().await;
        guard
            .as_ref()
            .ok_or_else(unavailable)?
            .execute(
                "DELETE FROM plugin_oauth_connections WHERE id=? AND vault_id=? AND plugin_id=?",
                turso::params![id.to_string(), vault.to_string(), plugin],
            )
            .await
            .map_err(engine)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rows_round_trip_and_stay_in_their_scope() {
        let profile = tempfile::tempdir().unwrap();
        let control = Arc::new(Control::open(profile.path()).await.unwrap());
        let store = PluginOAuthStore(control.clone());
        let vault = Uuid::new_v4();
        let mut record = ConnectionRecord {
            id: Uuid::new_v4(),
            vault,
            plugin: "contacts".into(),
            provider: "google".into(),
            account_id: "sub".into(),
            account_email: None,
            scopes: vec!["scope".into()],
            expires_at: Some(5),
            sealed: vec![1, 2, 3],
            created_at: 1,
        };
        store.save(&record).await.unwrap();
        store
            .update_tokens(vault, "contacts", record.id, &[9], None)
            .await
            .unwrap();
        let listed = store.list(vault, "contacts").await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].sealed.clone(), listed[0].expires_at),
            (vec![9], None)
        );
        assert!(
            store
                .list(Uuid::new_v4(), "contacts")
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            store
                .update_tokens(vault, "tasks", record.id, &[1], None)
                .await
                .is_err()
        );
        record.vault = Uuid::new_v4();
        assert!(store.save(&record).await.is_err());
        store.delete(vault, "contacts", record.id).await.unwrap();
        assert!(store.list(vault, "contacts").await.unwrap().is_empty());
        control.close().await.unwrap();
    }
}
