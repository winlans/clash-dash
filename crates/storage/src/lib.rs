//! Durable local state, migrations, backups and audit records.

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("storage I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("database operation failed: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor: String,
    pub action: String,
    pub resource: String,
    pub detail: Option<serde_json::Value>,
    pub success: bool,
}

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    pub enabled: bool,
    pub updated_at: String,
    pub metadata: Option<serde_json::Value>,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_memory() -> Result<Self, StorageError> {
        let store = Self {
            conn: Connection::open_in_memory()?,
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn migrate(&self) -> Result<(), StorageError> {
        self.conn.execute_batch("PRAGMA foreign_keys = ON;\nCREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);\n")?;
        let applied: Option<i64> = self
            .conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();
        if applied.unwrap_or(0) < 1 {
            self.conn.execute_batch("CREATE TABLE IF NOT EXISTS subscriptions (id TEXT PRIMARY KEY, name TEXT NOT NULL, url TEXT, enabled INTEGER NOT NULL DEFAULT 1, updated_at TEXT NOT NULL, metadata TEXT); CREATE TABLE IF NOT EXISTS config_backups (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL, created_at TEXT NOT NULL, sha256 TEXT, note TEXT); CREATE TABLE IF NOT EXISTS audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL, actor TEXT NOT NULL, action TEXT NOT NULL, resource TEXT NOT NULL, detail TEXT, success INTEGER NOT NULL); INSERT INTO schema_migrations(version, applied_at) VALUES (1, datetime('now')); ")?;
        }
        Ok(())
    }

    pub fn record_audit(
        &self,
        actor: &str,
        action: &str,
        resource: &str,
        detail: Option<&serde_json::Value>,
        success: bool,
    ) -> Result<i64, StorageError> {
        let detail = detail.map(serde_json::to_string).transpose()?;
        self.conn.execute("INSERT INTO audit_log(at, actor, action, resource, detail, success) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![Utc::now().to_rfc3339(), actor, action, resource, detail, success as i64])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn recent_audit(&self, limit: u32) -> Result<Vec<AuditEntry>, StorageError> {
        let mut stmt = self.conn.prepare("SELECT id, at, actor, action, resource, detail, success FROM audit_log ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map([limit], |r| {
            let at: String = r.get(1)?;
            let detail: Option<String> = r.get(5)?;
            Ok(AuditEntry {
                id: r.get(0)?,
                at: DateTime::parse_from_rfc3339(&at)
                    .map(|v| v.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                actor: r.get(2)?,
                action: r.get(3)?,
                resource: r.get(4)?,
                detail: detail
                    .map(|d| serde_json::from_str(&d))
                    .transpose()
                    .map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?,
                success: r.get::<_, i64>(6)? != 0,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn subscriptions(&self) -> Result<Vec<Subscription>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, url, enabled, updated_at, metadata FROM subscriptions ORDER BY name",
        )?;
        let rows = stmt.query_map([], |r| {
            let metadata: Option<String> = r.get(5)?;
            Ok(Subscription {
                id: r.get(0)?,
                name: r.get(1)?,
                url: r.get(2)?,
                enabled: r.get::<_, i64>(3)? != 0,
                updated_at: r.get(4)?,
                metadata: metadata
                    .map(|value| serde_json::from_str(&value))
                    .transpose()
                    .map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(
                            5,
                            rusqlite::types::Type::Text,
                            Box::new(error),
                        )
                    })?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn upsert_subscription(
        &self,
        id: &str,
        name: &str,
        url: Option<&str>,
        enabled: bool,
        metadata: Option<&serde_json::Value>,
    ) -> Result<(), StorageError> {
        let metadata = metadata.map(serde_json::to_string).transpose()?;
        self.conn.execute(
            "INSERT INTO subscriptions(id, name, url, enabled, updated_at, metadata) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(id) DO UPDATE SET name=excluded.name, url=excluded.url, enabled=excluded.enabled, updated_at=excluded.updated_at, metadata=excluded.metadata",
            params![id, name, url, enabled as i64, Utc::now().to_rfc3339(), metadata],
        )?;
        Ok(())
    }

    pub fn delete_subscription(&self, id: &str) -> Result<(), StorageError> {
        self.conn
            .execute("DELETE FROM subscriptions WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn backup_file(
        source: impl AsRef<Path>,
        backup_dir: impl AsRef<Path>,
    ) -> Result<PathBuf, StorageError> {
        let source = source.as_ref();
        let dir = backup_dir.as_ref();
        fs::create_dir_all(dir)?;
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.yaml");
        let target = dir.join(format!(
            "{}.{}.bak",
            name,
            Utc::now().format("%Y%m%d%H%M%S")
        ));
        fs::copy(source, &target)?;
        Ok(target)
    }

    pub fn restore_file(
        backup: impl AsRef<Path>,
        destination: impl AsRef<Path>,
    ) -> Result<(), StorageError> {
        let destination = destination.as_ref();
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = destination.with_extension("restore.tmp");
        fs::copy(backup, &tmp)?;
        fs::rename(tmp, destination)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_and_audit_work() {
        let s = Store::open_memory().unwrap();
        let id = s
            .record_audit("test", "update", "settings", None, true)
            .unwrap();
        assert_eq!(id, 1);
        assert_eq!(s.recent_audit(10).unwrap()[0].action, "update");
        s.upsert_subscription("demo", "Demo", Some("https://example.com/sub"), true, None)
            .unwrap();
        assert_eq!(s.subscriptions().unwrap()[0].name, "Demo");
        s.delete_subscription("demo").unwrap();
        assert!(s.subscriptions().unwrap().is_empty());
    }
}
