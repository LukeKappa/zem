use std::path::PathBuf;
use rusqlite::{Connection, params};

use super::types::{EnvelopeSummary, PendingAction, Draft};

/// Local SQLite email cache.
pub struct EmailCache {
    conn: Connection,
}

impl EmailCache {
    /// Open a database at a specific path (for testing).
    pub fn open_path(path: &std::path::Path) -> Result<Self, String> {
        let conn = Connection::open(path)
            .map_err(|e| format!("Cannot open DB at {:?}: {}", path, e))?;
        conn.execute_batch(SCHEMA).map_err(|e| format!("Schema migration: {}", e))?;
        Self::run_migrations(&conn);
        Ok(Self { conn })
    }

    /// Open (or create) the cache database.
    pub fn open() -> Result<Self, String> {
        let path = Self::db_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create cache dir: {e}"))?;
        }

        let conn = Connection::open(&path)
            .map_err(|e| format!("Cannot open cache DB: {e}"))?;

        conn.execute_batch("PRAGMA journal_mode=WAL;")
            .map_err(|e| format!("PRAGMA: {e}"))?;

        // Run base schema
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("Schema migration: {e}"))?;

        // Run migrations for new columns (idempotent)
        Self::run_migrations(&conn);

        Ok(Self { conn })
    }

    /// Open an in-memory database (for testing).
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Cannot open in-memory DB: {e}"))?;

        conn.execute_batch("PRAGMA journal_mode=WAL;")
            .map_err(|e| format!("PRAGMA: {e}"))?;

        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("Schema migration: {e}"))?;

        Self::run_migrations(&conn);

        Ok(Self { conn })
    }

    fn db_path() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zem")
            .join("cache.db")
    }

    /// Idempotent column migrations — ALTER TABLE ADD COLUMN is no-op if column exists.
    fn run_migrations(conn: &Connection) {
        let migrations = [
            "ALTER TABLE envelopes ADD COLUMN recipient TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN cc TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN reply_to TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN message_id TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN raw_date TEXT NOT NULL DEFAULT ''",
            "CREATE INDEX IF NOT EXISTS idx_envelopes_folder_date ON envelopes(folder, raw_date DESC)",
        ];
        for sql in &migrations {
            // Ignore errors — "duplicate column name" means already migrated.
            let _ = conn.execute_batch(sql);
        }
    }

    // ── Folders ────────────────────────────────────────────────────

    pub fn save_folders(&self, folders: &[String]) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction()
            .map_err(|e| format!("tx: {e}"))?;

        tx.execute("DELETE FROM folders", [])
            .map_err(|e| format!("clear folders: {e}"))?;

        let mut stmt = tx
            .prepare("INSERT OR REPLACE INTO folders (name) VALUES (?1)")
            .map_err(|e| format!("prepare: {e}"))?;

        for name in folders {
            stmt.execute(params![name])
                .map_err(|e| format!("insert folder: {e}"))?;
        }
        drop(stmt);

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    pub fn load_folders(&self) -> Vec<String> {
        let mut stmt = match self.conn.prepare("SELECT name FROM folders ORDER BY name") {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut result = vec![];
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
            for r in rows.flatten() {
                result.push(r);
            }
        }
        result
    }

    // ── Envelopes ─────────────────────────────────────────────────

    pub fn save_envelopes(&self, folder: &str, envelopes: &[EnvelopeSummary]) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction()
            .map_err(|e| format!("tx: {e}"))?;

        tx.execute("DELETE FROM envelopes WHERE folder = ?1", params![folder])
            .map_err(|e| format!("clear envelopes: {e}"))?;

        let mut stmt = tx
            .prepare(
                "INSERT OR REPLACE INTO envelopes \
                 (uid, folder, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )
            .map_err(|e| format!("prepare: {e}"))?;

        for env in envelopes {
            stmt.execute(params![
                env.id,
                folder,
                env.from,
                env.subject,
                env.date,
                env.is_read as i32,
                env.to,
                env.cc,
                env.reply_to,
                env.message_id,
                env.raw_date,
            ])
            .map_err(|e| format!("insert envelope: {e}"))?;
        }
        drop(stmt);

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    pub fn load_envelopes(&self, folder: &str) -> Vec<EnvelopeSummary> {
        let mut stmt = match self.conn.prepare(
            "SELECT uid, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date \
             FROM envelopes WHERE folder = ?1 ORDER BY raw_date DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut result = vec![];
        if let Ok(rows) = stmt.query_map(params![folder], |row| {
            Ok(EnvelopeSummary {
                id: row.get(0)?,
                from: row.get(1)?,
                subject: row.get(2)?,
                date: row.get(3)?,
                is_read: row.get::<_, i32>(4)? != 0,
                to: row.get::<_, String>(5).unwrap_or_default(),
                cc: row.get::<_, String>(6).unwrap_or_default(),
                reply_to: row.get::<_, String>(7).unwrap_or_default(),
                message_id: row.get::<_, String>(8).unwrap_or_default(),
                raw_date: row.get::<_, String>(9).unwrap_or_default(),
            })
        }) {
            for r in rows.flatten() {
                result.push(r);
            }
        }
        result
    }

    /// Incrementally insert or update a page of envelopes without deleting older cached pages.
    pub fn upsert_envelopes(&self, folder: &str, envelopes: &[EnvelopeSummary]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("tx: {e}"))?;

        let mut stmt = tx
            .prepare(
                "INSERT OR REPLACE INTO envelopes \
                 (uid, folder, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )
            .map_err(|e| format!("prepare: {e}"))?;

        for env in envelopes {
            stmt.execute(params![
                env.id,
                folder,
                env.from,
                env.subject,
                env.date,
                env.is_read as i32,
                env.to,
                env.cc,
                env.reply_to,
                env.message_id,
                env.raw_date,
            ])
            .map_err(|e| format!("upsert envelope: {e}"))?;
        }
        drop(stmt);

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    /// Load a bounded page of envelopes ordered newest-first.
    pub fn load_envelopes_page(
        &self,
        folder: &str,
        limit: usize,
        offset: usize,
    ) -> Vec<EnvelopeSummary> {
        let mut stmt = match self.conn.prepare(
            "SELECT uid, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date \
             FROM envelopes WHERE folder = ?1 ORDER BY raw_date DESC LIMIT ?2 OFFSET ?3",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut result = Vec::with_capacity(limit.min(256));
        if let Ok(rows) = stmt.query_map(params![folder, limit as i64, offset as i64], |row| {
            Ok(EnvelopeSummary {
                id: row.get(0)?,
                from: row.get(1)?,
                subject: row.get(2)?,
                date: row.get(3)?,
                is_read: row.get::<_, i32>(4)? != 0,
                to: row.get::<_, String>(5).unwrap_or_default(),
                cc: row.get::<_, String>(6).unwrap_or_default(),
                reply_to: row.get::<_, String>(7).unwrap_or_default(),
                message_id: row.get::<_, String>(8).unwrap_or_default(),
                raw_date: row.get::<_, String>(9).unwrap_or_default(),
            })
        }) {
            for r in rows.flatten() {
                result.push(r);
            }
        }
        result
    }

    /// Search cached envelopes and message bodies across all folders.
    /// Every whitespace-separated token must match subject, sender, recipient, or cached body.
    pub fn search_envelopes(&self, query: &str, limit: usize) -> Vec<(String, EnvelopeSummary)> {
        let terms: Vec<String> = query
            .split_whitespace()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .take(6)
            .collect();
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }

        let mut sql = String::from(
            "SELECT e.folder, e.uid, e.sender, e.subject, e.date, e.is_read, \
             e.recipient, e.cc, e.reply_to, e.message_id, e.raw_date \
             FROM envelopes e \
             LEFT JOIN messages m ON m.uid = e.uid AND m.folder = e.folder \
             WHERE 1=1",
        );

        let mut patterns: Vec<String> = Vec::with_capacity(terms.len());
        for (i, term) in terms.iter().enumerate() {
            let p = i + 1;
            sql.push_str(&format!(
                " AND (LOWER(e.subject) LIKE ?{p} \
                 OR LOWER(e.sender) LIKE ?{p} \
                 OR LOWER(e.recipient) LIKE ?{p} \
                 OR LOWER(COALESCE(m.body, '')) LIKE ?{p})"
            ));
            let escaped = term
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            patterns.push(format!("%{escaped}%"));
        }

        let limit_idx = terms.len() + 1;
        sql.push_str(&format!(
            " ORDER BY e.raw_date DESC, e.uid DESC LIMIT ?{limit_idx}"
        ));

        let mut stmt = match self.conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };

        let mut param_values: Vec<rusqlite::types::Value> =
            patterns.into_iter().map(rusqlite::types::Value::Text).collect();
        param_values.push(rusqlite::types::Value::Integer(limit as i64));

        let mut result = Vec::with_capacity(limit.min(100));
        if let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(param_values), |row| {
            let folder: String = row.get(0)?;
            let env = EnvelopeSummary {
                id: row.get(1)?,
                from: row.get(2)?,
                subject: row.get(3)?,
                date: row.get(4)?,
                is_read: row.get::<_, i32>(5)? != 0,
                to: row.get::<_, String>(6).unwrap_or_default(),
                cc: row.get::<_, String>(7).unwrap_or_default(),
                reply_to: row.get::<_, String>(8).unwrap_or_default(),
                message_id: row.get::<_, String>(9).unwrap_or_default(),
                raw_date: row.get::<_, String>(10).unwrap_or_default(),
            };
            Ok((folder, env))
        }) {
            for r in rows.flatten() {
                result.push(r);
            }
        }
        result
    }

    // ── Messages ──────────────────────────────────────────────────

    pub fn save_message(&self, folder: &str, uid: &str, body: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO messages (uid, folder, body) VALUES (?1, ?2, ?3)",
                params![uid, folder, body],
            )
            .map_err(|e| format!("save message: {e}"))?;
        Ok(())
    }

    pub fn load_message(&self, folder: &str, uid: &str) -> Option<String> {
        self.conn
            .prepare("SELECT body FROM messages WHERE uid = ?1 AND folder = ?2")
            .ok()?
            .query_row(params![uid, folder], |row| row.get(0))
            .ok()
    }

    pub fn delete_message(&self, folder: &str, uid: &str) -> Result<(), String> {
        let tx = self.conn.unchecked_transaction().map_err(|e| format!("tx: {e}"))?;
        tx.execute("DELETE FROM messages WHERE uid = ?1 AND folder = ?2", params![uid, folder])
            .map_err(|e| format!("delete msg: {e}"))?;
        tx.execute("DELETE FROM envelopes WHERE uid = ?1 AND folder = ?2", params![uid, folder])
            .map_err(|e| format!("delete env: {e}"))?;
        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    pub fn set_envelope_read(&self, folder: &str, uid: &str, is_read: bool) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE envelopes SET is_read = ?1 WHERE uid = ?2 AND folder = ?3",
                params![is_read as i32, uid, folder],
            )
            .map_err(|e| format!("set read: {e}"))?;
        Ok(())
    }

    // ── Pending Actions ───────────────────────────────────────────

    pub fn save_pending_action(&self, action: &PendingAction) -> Result<(), String> {
        match action {
            PendingAction::Move { uid, folder, target_folder } => {
                self.conn.execute(
                    "INSERT INTO pending_actions (action, uid, folder, target_folder) VALUES (?1, ?2, ?3, ?4)",
                    params!["Move", uid, folder, target_folder],
                ).map_err(|e| format!("save move: {e}"))?;
            }
            PendingAction::Delete { uid, folder } => {
                self.conn.execute(
                    "INSERT INTO pending_actions (action, uid, folder) VALUES (?1, ?2, ?3)",
                    params!["Delete", uid, folder],
                ).map_err(|e| format!("save delete: {e}"))?;
            }
            PendingAction::SendEmail(draft) => {
                self.conn.execute(
                    "INSERT INTO drafts (sender, recipient, subject, body) VALUES (?1, ?2, ?3, ?4)",
                    params![draft.from, draft.to, draft.subject, draft.body],
                ).map_err(|e| format!("save draft: {e}"))?;
            }
        }
        Ok(())
    }

    pub fn load_pending_actions(&self) -> Vec<(i64, PendingAction)> {
        let mut stmt = match self.conn.prepare("SELECT id, action, uid, folder, target_folder FROM pending_actions ORDER BY id ASC") {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut results = vec![];
        if let Ok(rows) = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let action: String = row.get(1)?;
            let uid: String = row.get(2)?;
            let folder: String = row.get(3)?;
            let target_folder: Option<String> = row.get(4)?;

            let pending = match action.as_str() {
                "Move" => PendingAction::Move { uid, folder, target_folder: target_folder.unwrap_or_default() },
                "Delete" => PendingAction::Delete { uid, folder },
                _ => return Err(rusqlite::Error::InvalidQuery),
            };
            Ok((id, pending))
        }) {
            for r in rows.flatten() {
                results.push(r);
            }
        }
        results
    }

    pub fn delete_pending_action(&self, id: i64) -> Result<(), String> {
        self.conn.execute("DELETE FROM pending_actions WHERE id = ?1", params![id])
            .map_err(|e| format!("delete action: {e}"))?;
        Ok(())
    }

    // ── Drafts ────────────────────────────────────────────────────

    pub fn load_drafts(&self) -> Vec<(i64, Draft)> {
        let mut stmt = match self.conn.prepare("SELECT id, sender, recipient, subject, body FROM drafts ORDER BY id ASC") {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut results = vec![];
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                Draft {
                    from: row.get(1)?,
                    to: row.get(2)?,
                    subject: row.get(3)?,
                    body: row.get(4)?,
                },
            ))
        }) {
            for r in rows.flatten() {
                results.push(r);
            }
        }
        results
    }

    pub fn delete_draft(&self, id: i64) -> Result<(), String> {
        self.conn.execute("DELETE FROM drafts WHERE id = ?1", params![id])
            .map_err(|e| format!("delete draft: {e}"))?;
        Ok(())
    }

    // ── Maintenance ───────────────────────────────────────────────

    pub fn clear_all(&self) -> Result<(), String> {
        self.conn
            .execute_batch("DELETE FROM folders; DELETE FROM envelopes; DELETE FROM messages; DELETE FROM pending_actions; DELETE FROM drafts;")
            .map_err(|e| format!("clear cache: {e}"))
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS folders (
    name TEXT PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS envelopes (
    uid       TEXT NOT NULL,
    folder    TEXT NOT NULL,
    sender    TEXT NOT NULL DEFAULT '',
    subject   TEXT NOT NULL DEFAULT '',
    date      TEXT NOT NULL DEFAULT '',
    is_read   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (uid, folder)
);

CREATE TABLE IF NOT EXISTS messages (
    uid    TEXT NOT NULL,
    folder TEXT NOT NULL,
    body   TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (uid, folder)
);

CREATE TABLE IF NOT EXISTS pending_actions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    action        TEXT NOT NULL,
    uid           TEXT NOT NULL,
    folder        TEXT NOT NULL,
    target_folder TEXT
);

CREATE TABLE IF NOT EXISTS drafts (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    sender   TEXT NOT NULL,
    recipient TEXT NOT NULL,
    subject  TEXT NOT NULL DEFAULT '',
    body     TEXT NOT NULL DEFAULT ''
);
";
