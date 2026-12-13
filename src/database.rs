use crate::model::{file_identity, snapshot, Snapshot};
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
    path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct HistoryItem {
    pub time_ms: i64,
    pub kind: String,
    pub path: String,
    pub old_path: Option<String>,
    pub details: String,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub undone: bool,
}

#[derive(Clone, Debug)]
pub struct UndoRecord {
    pub id: i64,
    pub kind: String,
    pub before: serde_json::Value,
    pub after: serde_json::Value,
}

impl Database {
    pub fn open() -> Result<Self> {
        let data_dir = dirs::data_local_dir()
            .context("Windows Local AppData directory could not be located")?
            .join("Changeker");
        std::fs::create_dir_all(&data_dir)
            .with_context(|| format!("Cannot create {}", data_dir.display()))?;
        Self::open_at(data_dir.join("changeker.sqlite3"))
    }

    pub(crate) fn open_at(path: PathBuf) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Cannot create {}", parent.display()))?;
        }
        let connection = Connection::open(&path)
            .with_context(|| format!("Cannot open database {}", path.display()))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS files (
                 id INTEGER PRIMARY KEY,
                 identity TEXT NOT NULL UNIQUE,
                 current_path TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 created_ms INTEGER,
                 modified_ms INTEGER,
                 accessed_ms INTEGER,
                 attributes TEXT NOT NULL,
                 deleted INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS files_current_path ON files(current_path);
             CREATE TABLE IF NOT EXISTS paths (
                 id INTEGER PRIMARY KEY,
                 file_id INTEGER NOT NULL REFERENCES files(id),
                 path TEXT NOT NULL,
                 first_seen_ms INTEGER NOT NULL,
                 last_seen_ms INTEGER NOT NULL,
                 active INTEGER NOT NULL DEFAULT 1,
                 UNIQUE(file_id, path)
             );
             CREATE INDEX IF NOT EXISTS paths_path ON paths(path);
             CREATE TABLE IF NOT EXISTS snapshots (
                 id INTEGER PRIMARY KEY,
                 file_id INTEGER NOT NULL REFERENCES files(id),
                 time_ms INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 created_ms INTEGER,
                 modified_ms INTEGER,
                 accessed_ms INTEGER,
                 attributes TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS snapshots_file_time ON snapshots(file_id, time_ms);
             CREATE TABLE IF NOT EXISTS events (
                 id INTEGER PRIMARY KEY,
                 file_id INTEGER REFERENCES files(id),
                 time_ms INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 path TEXT NOT NULL,
                 old_path TEXT,
                 details TEXT NOT NULL DEFAULT '',
                 before_json TEXT,
                 after_json TEXT,
                 source TEXT NOT NULL DEFAULT 'changeker'
             );
             CREATE INDEX IF NOT EXISTS events_file_time ON events(file_id, time_ms DESC);
             CREATE TABLE IF NOT EXISTS hashes (
                 id INTEGER PRIMARY KEY,
                 file_id INTEGER NOT NULL REFERENCES files(id),
                 algorithm TEXT NOT NULL,
                 value TEXT NOT NULL,
                 time_ms INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS hashes_file_algorithm ON hashes(file_id, algorithm, time_ms DESC);
             CREATE TABLE IF NOT EXISTS operations (
                 id INTEGER PRIMARY KEY,
                 time_ms INTEGER NOT NULL,
                 operation TEXT NOT NULL,
                 path TEXT NOT NULL,
                 result TEXT NOT NULL,
                 before_json TEXT,
                 after_json TEXT
             );
             CREATE TABLE IF NOT EXISTS scan_runs (
                 id INTEGER PRIMARY KEY,
                 root TEXT NOT NULL,
                 started_ms INTEGER NOT NULL,
                 finished_ms INTEGER,
                 files_seen INTEGER NOT NULL DEFAULT 0,
                 errors INTEGER NOT NULL DEFAULT 0,
                 status TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS preferences (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS event_undos (
                 event_id INTEGER PRIMARY KEY REFERENCES events(id),
                 undo_event_id INTEGER NOT NULL REFERENCES events(id)
             );
             CREATE TABLE IF NOT EXISTS folder_slots (
                 slot INTEGER PRIMARY KEY CHECK(slot BETWEEN 1 AND 5),
                 path TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS watch_roots (
                 path TEXT PRIMARY KEY,
                 added_ms INTEGER NOT NULL
             );",
        )?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn preference(&self, key: &str) -> Result<Option<String>> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        Ok(connection
            .query_row(
                "SELECT value FROM preferences WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_preference(&self, key: &str, value: &str) -> Result<()> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO preferences(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn set_folder_slot(&self, slot: u8, path: &Path) -> Result<()> {
        if !(1..=5).contains(&slot) {
            anyhow::bail!("Folder slot must be between 1 and 5");
        }
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO folder_slots(slot, path) VALUES(?1, ?2)
             ON CONFLICT(slot) DO UPDATE SET path = excluded.path",
            params![slot, path.to_string_lossy()],
        )?;
        Ok(())
    }

    pub fn folder_slot(&self, slot: u8) -> Result<Option<PathBuf>> {
        if !(1..=5).contains(&slot) {
            anyhow::bail!("Folder slot must be between 1 and 5");
        }
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let path = connection
            .query_row(
                "SELECT path FROM folder_slots WHERE slot = ?1",
                params![slot],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(path.map(PathBuf::from))
    }

    pub fn add_watch_root(&self, path: &Path) -> Result<()> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO watch_roots(path, added_ms) VALUES(?1, ?2)
             ON CONFLICT(path) DO NOTHING",
            params![path.to_string_lossy(), Utc::now().timestamp_millis()],
        )?;
        Ok(())
    }

    pub fn remove_watch_root(&self, path: &Path) -> Result<bool> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        Ok(connection.execute(
            "DELETE FROM watch_roots WHERE path = ?1",
            params![path.to_string_lossy()],
        )? > 0)
    }

    pub fn watch_roots(&self) -> Result<Vec<PathBuf>> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut statement =
            connection.prepare("SELECT path FROM watch_roots ORDER BY added_ms, path")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .map(PathBuf::from)
            .collect())
    }

    pub fn paths_matching_hash(&self, fragment: &str) -> Result<std::collections::HashSet<String>> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut statement = connection.prepare(
            "SELECT DISTINCT f.current_path
             FROM hashes h JOIN files f ON f.id = h.file_id
             WHERE instr(lower(h.value), ?1) > 0 AND f.deleted = 0",
        )?;
        let rows = statement.query_map(params![fragment.to_ascii_lowercase()], |row| {
            row.get::<_, String>(0)
        })?;
        Ok(rows
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?
            .into_iter()
            .map(|path| path.to_lowercase())
            .collect())
    }

    pub fn paths_with_event(&self, fragment: &str) -> Result<std::collections::HashSet<String>> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut statement = connection.prepare(
            "SELECT DISTINCT e.path FROM events e
             WHERE instr(lower(e.kind), ?1) > 0 AND e.path <> ''
             UNION
             SELECT DISTINCT e.old_path FROM events e
             WHERE instr(lower(e.kind), ?1) > 0 AND e.old_path IS NOT NULL",
        )?;
        let rows = statement.query_map(params![fragment.to_ascii_lowercase()], |row| {
            row.get::<_, String>(0)
        })?;
        Ok(rows
            .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?
            .into_iter()
            .map(|path| path.to_lowercase())
            .collect())
    }

    pub fn needs_sha256_refresh(&self, path: &Path) -> Result<bool> {
        let metadata = std::fs::metadata(path)?;
        let modified_ms = metadata
            .modified()
            .ok()
            .map(chrono::DateTime::<chrono::Utc>::from)
            .map(|value| value.timestamp_millis());
        let path_text = path.to_string_lossy().into_owned();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let changed = connection.query_row(
            "SELECT EXISTS(
                    SELECT 1 FROM files f
                    WHERE f.current_path = ?1 AND f.deleted = 0
                      AND (f.size <> ?2 OR f.modified_ms IS NOT ?3)
                      AND EXISTS(
                          SELECT 1 FROM hashes h
                          WHERE h.file_id = f.id AND h.algorithm = 'SHA-256'
                      )
                 )",
            params![path_text, metadata.len() as i64, modified_ms],
            |row| row.get::<_, bool>(0),
        )?;
        Ok(changed)
    }

    pub fn record_hash_change(&self, path: &Path, previous: &str, current: &str) -> Result<()> {
        self.record_event(
            "hash_changed",
            path,
            None,
            "SHA-256 differs from the previous recorded content hash",
            Some(&json!({"algorithm": "SHA-256", "hash": previous})),
            Some(&json!({"algorithm": "SHA-256", "hash": current})),
            "monitor",
        )
    }

    pub fn observe(&self, path: &Path, first_seen_kind: &str, source: &str) -> Result<()> {
        let metadata = std::fs::metadata(path)
            .with_context(|| format!("Cannot inspect {}", path.display()))?;
        let current = snapshot(path)?;
        let identity = file_identity(path, &metadata);
        let path_text = path.to_string_lossy().into_owned();
        let now = Utc::now().timestamp_millis();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut connection = connection;
        let transaction = connection.transaction()?;

        let existing = transaction
            .query_row(
                "SELECT id, current_path, size, created_ms, modified_ms, accessed_ms, attributes
                 FROM files WHERE identity = ?1",
                params![identity],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                },
            )
            .optional()?;

        let (file_id, old_path, before) = if let Some((
            id,
            old_path,
            size,
            created,
            modified,
            accessed,
            attributes,
        )) = existing
        {
            let before = Snapshot {
                size: size as u64,
                created_ms: created,
                modified_ms: modified,
                accessed_ms: accessed,
                attributes,
            };
            if old_path != path_text {
                transaction.execute(
                    "UPDATE paths SET active = 0, last_seen_ms = ?1 WHERE file_id = ?2 AND path = ?3",
                    params![now, id, old_path],
                )?;
                transaction.execute(
                    "INSERT INTO paths(file_id, path, first_seen_ms, last_seen_ms, active)
                     VALUES(?1, ?2, ?3, ?3, 1)
                     ON CONFLICT(file_id, path) DO UPDATE SET last_seen_ms = excluded.last_seen_ms, active = 1",
                    params![id, path_text, now],
                )?;
                transaction.execute(
                    "INSERT INTO events(file_id, time_ms, kind, path, old_path, details, source)
                     VALUES(?1, ?2, 'moved', ?3, ?4, 'File identity observed at a new path', ?5)",
                    params![id, now, path_text, old_path, source],
                )?;
            }
            (id, Some(old_path), Some(before))
        } else {
            transaction.execute(
                "UPDATE paths SET active = 0, last_seen_ms = ?1 WHERE path = ?2 AND active = 1",
                params![now, path_text],
            )?;
            transaction.execute(
                "INSERT INTO files(identity, current_path, size, created_ms, modified_ms, accessed_ms, attributes, deleted)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                params![
                    identity,
                    path_text,
                    current.size as i64,
                    current.created_ms,
                    current.modified_ms,
                    current.accessed_ms,
                    current.attributes
                ],
            )?;
            let id = transaction.last_insert_rowid();
            transaction.execute(
                "INSERT INTO paths(file_id, path, first_seen_ms, last_seen_ms, active)
                 VALUES(?1, ?2, ?3, ?3, 1)",
                params![id, path_text, now],
            )?;
            transaction.execute(
                "INSERT INTO events(file_id, time_ms, kind, path, details, after_json, source)
                 VALUES(?1, ?2, ?3, ?4, 'First observed by Changeker; earlier history is unavailable', ?5, ?6)",
                params![id, now, first_seen_kind, path_text, serde_json::to_string(&current)?, source],
            )?;
            transaction.execute(
                "INSERT INTO snapshots(file_id, time_ms, size, created_ms, modified_ms, accessed_ms, attributes)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, now, current.size as i64, current.created_ms, current.modified_ms, current.accessed_ms, current.attributes],
            )?;
            transaction.commit()?;
            return Ok(());
        };

        if let Some(before) = before {
            if before.size != current.size
                || before.created_ms != current.created_ms
                || before.modified_ms != current.modified_ms
                || before.accessed_ms != current.accessed_ms
                || before.attributes != current.attributes
            {
                let kind =
                    if before.size != current.size || before.modified_ms != current.modified_ms {
                        "content_or_metadata_changed"
                    } else {
                        "metadata_changed"
                    };
                transaction.execute(
                    "INSERT INTO events(file_id, time_ms, kind, path, details, before_json, after_json, source)
                     VALUES(?1, ?2, ?3, ?4, 'Filesystem snapshot differs; content change is not confirmed without a hash', ?5, ?6, ?7)",
                    params![file_id, now, kind, path_text, serde_json::to_string(&before)?, serde_json::to_string(&current)?, source],
                )?;
                transaction.execute(
                    "INSERT INTO snapshots(file_id, time_ms, size, created_ms, modified_ms, accessed_ms, attributes)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![file_id, now, current.size as i64, current.created_ms, current.modified_ms, current.accessed_ms, current.attributes],
                )?;
            }
            transaction.execute(
                "UPDATE files SET current_path = ?1, size = ?2, created_ms = ?3, modified_ms = ?4,
                   accessed_ms = ?5, attributes = ?6, deleted = 0 WHERE id = ?7",
                params![
                    path_text,
                    current.size as i64,
                    current.created_ms,
                    current.modified_ms,
                    current.accessed_ms,
                    current.attributes,
                    file_id
                ],
            )?;
            transaction.execute(
                "UPDATE paths SET active = 1, last_seen_ms = ?1 WHERE file_id = ?2 AND path = ?3",
                params![now, file_id, path_text],
            )?;
        }
        transaction.commit()?;
        let _ = old_path;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_event(
        &self,
        kind: &str,
        path: &Path,
        old_path: Option<&Path>,
        details: &str,
        before: Option<&serde_json::Value>,
        after: Option<&serde_json::Value>,
        source: &str,
    ) -> Result<()> {
        let path_text = path.to_string_lossy().into_owned();
        let old_text = old_path.map(|value| value.to_string_lossy().into_owned());
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO events(file_id, time_ms, kind, path, old_path, details, before_json, after_json, source)
             VALUES((SELECT id FROM files WHERE current_path = ?1 LIMIT 1), ?2, ?3, ?1, ?4, ?5, ?6, ?7, ?8)",
            params![
                path_text,
                Utc::now().timestamp_millis(),
                kind,
                old_text,
                details,
                before.map(serde_json::Value::to_string),
                after.map(serde_json::Value::to_string),
                source
            ],
        )?;
        Ok(())
    }

    pub fn record_removal(&self, path: &Path, source: &str) -> Result<()> {
        let path_text = path.to_string_lossy().into_owned();
        let now = Utc::now().timestamp_millis();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "UPDATE paths SET active = 0, last_seen_ms = ?1 WHERE path = ?2 AND active = 1",
            params![now, path_text],
        )?;
        connection.execute(
            "UPDATE files SET deleted = 1 WHERE id = (SELECT file_id FROM paths WHERE path = ?1 ORDER BY id DESC LIMIT 1)",
            params![path_text],
        )?;
        connection.execute(
            "INSERT INTO events(file_id, time_ms, kind, path, details, source)
             VALUES((SELECT file_id FROM paths WHERE path = ?1 ORDER BY id DESC LIMIT 1), ?2, 'deleted', ?1,
                    'Path disappeared; content was not preserved by Changeker', ?3)",
            params![path_text, now, source],
        )?;
        Ok(())
    }

    pub fn save_hash(&self, path: &Path, algorithm: &str, value: &str) -> Result<Option<String>> {
        self.observe(path, "first_seen", "inspector")?;
        let path_text = path.to_string_lossy().into_owned();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let file_id: i64 = connection.query_row(
            "SELECT id FROM files WHERE current_path = ?1",
            params![path_text],
            |row| row.get(0),
        )?;
        let previous = connection
            .query_row(
                "SELECT value FROM hashes WHERE file_id = ?1 AND algorithm = ?2 ORDER BY time_ms DESC, id DESC LIMIT 1",
                params![file_id, algorithm],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if previous.as_deref() != Some(value) {
            connection.execute(
                "INSERT INTO hashes(file_id, algorithm, value, time_ms) VALUES(?1, ?2, ?3, ?4)",
                params![file_id, algorithm, value, Utc::now().timestamp_millis()],
            )?;
        }
        Ok(previous)
    }

    pub fn history(&self, path: &Path) -> Result<Vec<HistoryItem>> {
        let path_text = path.to_string_lossy().into_owned();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut statement = connection.prepare(
            "SELECT e.time_ms, e.kind, e.path, e.old_path, e.details,
                    e.before_json, e.after_json,
                    EXISTS(SELECT 1 FROM event_undos u WHERE u.event_id = e.id)
             FROM events e
             WHERE e.path = ?1 OR e.old_path = ?1
                OR e.file_id IN (SELECT file_id FROM paths WHERE path = ?1)
             ORDER BY e.time_ms DESC, e.id DESC LIMIT 100",
        )?;
        let rows = statement.query_map(params![path_text], |row| {
            Ok(HistoryItem {
                time_ms: row.get(0)?,
                kind: row.get(1)?,
                path: row.get(2)?,
                old_path: row.get(3)?,
                details: row.get(4)?,
                before_json: row.get(5)?,
                after_json: row.get(6)?,
                undone: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn latest_undoable_change(&self, path: &Path) -> Result<Option<UndoRecord>> {
        let path_text = path.to_string_lossy().into_owned();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut statement = connection.prepare(
            "SELECT e.id, e.kind, e.before_json, e.after_json
             FROM events e
             WHERE (e.path = ?1 OR e.old_path = ?1
                    OR e.file_id IN (SELECT file_id FROM paths WHERE path = ?1))
               AND e.kind IN ('metadata_changed', 'permissions_changed')
               AND e.before_json IS NOT NULL AND e.after_json IS NOT NULL
               AND NOT EXISTS(SELECT 1 FROM event_undos u WHERE u.event_id = e.id)
             ORDER BY e.time_ms DESC, e.id DESC LIMIT 100",
        )?;
        let rows = statement.query_map(params![path_text], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (id, kind, before, after) = row?;
            let before: serde_json::Value = serde_json::from_str(&before)?;
            let after: serde_json::Value = serde_json::from_str(&after)?;
            let supported = if kind == "metadata_changed" {
                matches!(
                    before.get("field").and_then(serde_json::Value::as_str),
                    Some("creation time" | "last-write time" | "last-access time")
                ) && before.get("value").is_some()
                    && after.get("value").is_some()
            } else {
                before
                    .get("readonly")
                    .and_then(serde_json::Value::as_bool)
                    .is_some()
                    && after
                        .get("readonly")
                        .and_then(serde_json::Value::as_bool)
                        .is_some()
            };
            if supported {
                return Ok(Some(UndoRecord {
                    id,
                    kind,
                    before,
                    after,
                }));
            }
        }
        Ok(None)
    }

    pub fn complete_undo(
        &self,
        record: &UndoRecord,
        path: &Path,
        before: &serde_json::Value,
        after: &serde_json::Value,
    ) -> Result<()> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut connection = connection;
        let transaction = connection.transaction()?;
        let now = Utc::now().timestamp_millis();
        let file_id: Option<i64> = transaction
            .query_row(
                "SELECT file_id FROM events WHERE id = ?1",
                params![record.id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        transaction.execute(
            "INSERT INTO events(file_id, time_ms, kind, path, details, before_json, after_json, source)
             VALUES(?1, ?2, 'undo_applied', ?3, ?4, ?5, ?6, 'undo')",
            params![
                file_id,
                now,
                path.to_string_lossy(),
                format!("Undo of event {}", record.id),
                before.to_string(),
                after.to_string()
            ],
        )?;
        let undo_event_id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO event_undos(event_id, undo_event_id) VALUES(?1, ?2)",
            params![record.id, undo_event_id],
        )?;
        transaction.execute(
            "INSERT INTO operations(time_ms, operation, path, result, before_json, after_json)
             VALUES(?1, 'undo metadata change', ?2, 'success', ?3, ?4)",
            params![
                now,
                path.to_string_lossy(),
                before.to_string(),
                after.to_string()
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn record_operation(
        &self,
        operation: &str,
        path: &Path,
        result: &str,
        before: Option<&serde_json::Value>,
        after: Option<&serde_json::Value>,
    ) -> Result<()> {
        let path_text = path.to_string_lossy().into_owned();
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO operations(time_ms, operation, path, result, before_json, after_json)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                Utc::now().timestamp_millis(),
                operation,
                path_text,
                result,
                before.map(serde_json::Value::to_string),
                after.map(serde_json::Value::to_string)
            ],
        )?;
        Ok(())
    }

    pub fn backup(&self) -> Result<PathBuf> {
        let backup_dir = self
            .path
            .parent()
            .context("Database path has no parent")?
            .join("backups");
        std::fs::create_dir_all(&backup_dir)?;
        let backup_path = backup_dir.join(format!(
            "changeker-{}.sqlite3",
            Utc::now().format("%Y%m%d-%H%M%S")
        ));
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute("VACUUM INTO ?1", params![backup_path.to_string_lossy()])?;
        Ok(backup_path)
    }

    pub fn restore_from(&self, source_path: &Path) -> Result<()> {
        let source_path = source_path
            .canonicalize()
            .with_context(|| format!("Cannot open backup {}", source_path.display()))?;
        if self.path.canonicalize().ok().as_deref() == Some(source_path.as_path()) {
            anyhow::bail!("The active database cannot be used as its own backup");
        }
        let source =
            Connection::open_with_flags(&source_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .with_context(|| format!("Cannot open backup {}", source_path.display()))?;
        let source_integrity: String =
            source.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if source_integrity != "ok" {
            anyhow::bail!("Backup failed its integrity check: {source_integrity}");
        }

        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        let mut connection = connection;
        {
            let backup = rusqlite::backup::Backup::new(&source, &mut connection)?;
            backup.run_to_completion(64, std::time::Duration::from_millis(25), None)?;
        }
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS preferences (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS event_undos (
                 event_id INTEGER PRIMARY KEY REFERENCES events(id),
                 undo_event_id INTEGER NOT NULL REFERENCES events(id)
             );
             CREATE TABLE IF NOT EXISTS folder_slots (
                 slot INTEGER PRIMARY KEY CHECK(slot BETWEEN 1 AND 5),
                 path TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS watch_roots (
                 path TEXT PRIMARY KEY,
                 added_ms INTEGER NOT NULL
             );",
        )?;
        let restored_integrity: String =
            connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if restored_integrity != "ok" {
            anyhow::bail!("Restored database failed its integrity check: {restored_integrity}");
        }
        connection.execute(
            "INSERT INTO events(time_ms, kind, path, details, source)
             VALUES(?1, 'database_restored', ?2, 'Database restored from a validated backup', 'database')",
            params![Utc::now().timestamp_millis(), self.path.to_string_lossy()],
        )?;
        Ok(())
    }

    pub fn integrity_check(&self) -> Result<String> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        Ok(connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?)
    }

    pub fn start_scan(&self, root: &Path) -> Result<i64> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "INSERT INTO scan_runs(root, started_ms, status) VALUES(?1, ?2, 'running')",
            params![root.to_string_lossy(), Utc::now().timestamp_millis()],
        )?;
        Ok(connection.last_insert_rowid())
    }

    pub fn finish_scan(&self, id: i64, files_seen: u64, errors: u64, status: &str) -> Result<()> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| anyhow::anyhow!("Database lock was poisoned"))?;
        connection.execute(
            "UPDATE scan_runs SET finished_ms = ?1, files_seen = ?2, errors = ?3, status = ?4 WHERE id = ?5",
            params![Utc::now().timestamp_millis(), files_seen as i64, errors as i64, status, id],
        )?;
        Ok(())
    }

    pub fn log_hash_comparison(
        &self,
        path: &Path,
        algorithm: &str,
        previous: &str,
        current: &str,
    ) -> Result<()> {
        self.record_event(
            "hash_compared",
            path,
            None,
            if previous == current {
                "Hash matches the previous recorded value"
            } else {
                "Hash differs from the previous recorded value"
            },
            Some(&json!({"algorithm": algorithm, "hash": previous})),
            Some(&json!({"algorithm": algorithm, "hash": current})),
            "inspector",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_observation_is_persisted_and_history_links_by_path() {
        let root = std::env::temp_dir().join(format!(
            "changeker-db-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let db_path = root.join("test.sqlite3");
        let file_path = root.join("sample.txt");
        std::fs::write(&file_path, "initial").unwrap();

        {
            let database = Database::open_at(db_path.clone()).unwrap();
            database.observe(&file_path, "first_seen", "test").unwrap();
            let history = database.history(&file_path).unwrap();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].kind, "first_seen");
            assert!(history[0]
                .details
                .contains("earlier history is unavailable"));

            std::fs::write(&file_path, "changed content").unwrap();
            database.observe(&file_path, "first_seen", "test").unwrap();
            let history = database.history(&file_path).unwrap();
            assert_eq!(history.len(), 2);
            assert_eq!(history[0].kind, "content_or_metadata_changed");
        }

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn restores_only_a_validated_backup() {
        let root = std::env::temp_dir().join(format!(
            "changeker-restore-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let database = Database::open_at(root.join("active.sqlite3")).unwrap();
        let original_file = root.join("original.txt");
        let later_file = root.join("later.txt");
        std::fs::write(&original_file, "original").unwrap();
        std::fs::write(&later_file, "later").unwrap();
        database
            .observe(&original_file, "first_seen", "test")
            .unwrap();
        let backup = database.backup().unwrap();
        database.observe(&later_file, "first_seen", "test").unwrap();

        database.restore_from(&backup).unwrap();
        assert_eq!(database.integrity_check().unwrap(), "ok");
        assert_eq!(database.history(&original_file).unwrap().len(), 1);
        assert!(database.history(&later_file).unwrap().is_empty());

        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn persists_language_preference() {
        let root = std::env::temp_dir().join(format!(
            "changeker-preference-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let database = Database::open_at(root.join("settings.sqlite3")).unwrap();
        assert_eq!(database.preference("language").unwrap(), None);
        database.set_preference("language", "ko").unwrap();
        assert_eq!(
            database.preference("language").unwrap().as_deref(),
            Some("ko")
        );
        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn persists_folder_slots_and_validates_the_slot_range() {
        let root = std::env::temp_dir().join(format!(
            "changeker-folder-slot-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let database = Database::open_at(root.join("settings.sqlite3")).unwrap();
        assert_eq!(database.folder_slot(1).unwrap(), None);
        database.set_folder_slot(1, &root).unwrap();
        assert_eq!(
            database.folder_slot(1).unwrap().as_deref(),
            Some(root.as_path())
        );
        assert!(database.set_folder_slot(6, &root).is_err());
        assert!(database.folder_slot(0).is_err());
        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn persists_multiple_watch_roots_and_removes_only_the_selected_root() {
        let root = std::env::temp_dir().join(format!(
            "changeker-watch-roots-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let first = root.join("first");
        let second = root.join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let database = Database::open_at(root.join("watch.sqlite3")).unwrap();

        database.add_watch_root(&first).unwrap();
        database.add_watch_root(&second).unwrap();
        assert_eq!(
            database.watch_roots().unwrap(),
            vec![first.clone(), second.clone()]
        );
        assert!(database.remove_watch_root(&first).unwrap());
        assert_eq!(database.watch_roots().unwrap(), vec![second]);

        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn hash_search_and_hash_change_event_use_current_file_paths() {
        let root = std::env::temp_dir().join(format!(
            "changeker-hash-search-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("sample.txt");
        std::fs::write(&path, "sample").unwrap();
        let database = Database::open_at(root.join("hashes.sqlite3")).unwrap();
        database.observe(&path, "first_seen", "test").unwrap();

        assert_eq!(
            database.save_hash(&path, "SHA-256", "aabbcc").unwrap(),
            None
        );
        assert!(database
            .paths_matching_hash("BBCC")
            .unwrap()
            .contains(&path.to_string_lossy().to_lowercase()));
        assert_eq!(
            database.save_hash(&path, "SHA-256", "aabbcc").unwrap(),
            Some("aabbcc".to_string())
        );
        assert_eq!(
            database.save_hash(&path, "SHA-256", "ddeeff").unwrap(),
            Some("aabbcc".to_string())
        );
        database
            .record_hash_change(&path, "aabbcc", "ddeeff")
            .unwrap();
        assert!(database
            .paths_with_event("HASH_CHANGED")
            .unwrap()
            .contains(&path.to_string_lossy().to_lowercase()));

        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn completes_undo_atomically_and_hides_the_original_from_future_undo() {
        let root = std::env::temp_dir().join(format!(
            "changeker-undo-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let file_path = root.join("sample.txt");
        std::fs::write(&file_path, "content").unwrap();
        let database = Database::open_at(root.join("history.sqlite3")).unwrap();
        database.observe(&file_path, "first_seen", "test").unwrap();
        let before = json!({
            "field": "last-write time",
            "value": "2026-01-01 10:00:00 +00:00"
        });
        let after = json!({
            "field": "last-write time",
            "value": "2026-02-01 10:00:00 +00:00"
        });
        database
            .record_event(
                "metadata_changed",
                &file_path,
                None,
                "last-write time",
                Some(&before),
                Some(&after),
                "test",
            )
            .unwrap();
        let record = database
            .latest_undoable_change(&file_path)
            .unwrap()
            .unwrap();
        database
            .complete_undo(&record, &file_path, &after, &before)
            .unwrap();

        assert!(database
            .latest_undoable_change(&file_path)
            .unwrap()
            .is_none());
        let history = database.history(&file_path).unwrap();
        assert!(history
            .iter()
            .any(|item| item.kind == "metadata_changed" && item.undone));
        assert!(history.iter().any(|item| item.kind == "undo_applied"));
        assert_eq!(database.integrity_check().unwrap(), "ok");
        drop(database);
        let _ = std::fs::remove_dir_all(root);
    }
}
