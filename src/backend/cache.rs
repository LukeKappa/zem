use std::path::PathBuf;
use rusqlite::{Connection, params};

use super::types::{
    Draft, EmailTemplate, EnvelopeSummary, InboxCategory, LocalFilter, PendingAction, ScheduledEmail,
    SnoozedItem, StarType, UserLabel,
};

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
            "ALTER TABLE envelopes ADD COLUMN thread_id TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN labels_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE envelopes ADD COLUMN star_type TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE envelopes ADD COLUMN is_important INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE envelopes ADD COLUMN is_muted INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE envelopes ADD COLUMN has_attachment INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE envelopes ADD COLUMN size_bytes INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE envelopes ADD COLUMN category TEXT NOT NULL DEFAULT 'Primary'",
            "ALTER TABLE envelopes ADD COLUMN snooze_until INTEGER",
            "ALTER TABLE envelopes ADD COLUMN snippet TEXT NOT NULL DEFAULT ''",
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
                 (uid, folder, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date, \
                  thread_id, labels_json, star_type, is_important, is_muted, has_attachment, size_bytes, category, snooze_until, snippet) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            )
            .map_err(|e| format!("prepare: {e}"))?;

        for env in envelopes {
            let labels_json = serde_json::to_string(&env.labels).unwrap_or_else(|_| "[]".into());
            let star_slug = env.star_type.map(|s| s.slug()).unwrap_or("");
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
                env.thread_id,
                labels_json,
                star_slug,
                env.is_important as i32,
                env.is_muted as i32,
                env.has_attachment as i32,
                env.size_bytes as i64,
                env.category.label(),
                env.snooze_until,
                env.snippet,
            ])
            .map_err(|e| format!("insert envelope: {e}"))?;
        }
        drop(stmt);

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    fn row_to_envelope(row: &rusqlite::Row<'_>, offset: usize) -> rusqlite::Result<EnvelopeSummary> {
        let labels_json: String = row.get(offset + 11).unwrap_or_else(|_| "[]".into());
        let star_slug: String = row.get(offset + 12).unwrap_or_default();
        let cat_str: String = row.get(offset + 17).unwrap_or_else(|_| "Primary".into());
        Ok(EnvelopeSummary {
            id: row.get(offset)?,
            from: row.get(offset + 1)?,
            subject: row.get(offset + 2)?,
            date: row.get(offset + 3)?,
            is_read: row.get::<_, i32>(offset + 4)? != 0,
            to: row.get::<_, String>(offset + 5).unwrap_or_default(),
            cc: row.get::<_, String>(offset + 6).unwrap_or_default(),
            reply_to: row.get::<_, String>(offset + 7).unwrap_or_default(),
            message_id: row.get::<_, String>(offset + 8).unwrap_or_default(),
            raw_date: row.get::<_, String>(offset + 9).unwrap_or_default(),
            thread_id: row.get::<_, String>(offset + 10).unwrap_or_default(),
            labels: serde_json::from_str(&labels_json).unwrap_or_default(),
            star_type: StarType::from_slug(&star_slug),
            is_important: row.get::<_, i32>(offset + 13).unwrap_or(0) != 0,
            is_muted: row.get::<_, i32>(offset + 14).unwrap_or(0) != 0,
            has_attachment: row.get::<_, i32>(offset + 15).unwrap_or(0) != 0,
            size_bytes: row.get::<_, i64>(offset + 16).unwrap_or(0).max(0) as usize,
            category: InboxCategory::from_label_or_name(&cat_str).unwrap_or_default(),
            snooze_until: row.get::<_, Option<i64>>(offset + 18).unwrap_or(None),
            snippet: row.get::<_, String>(offset + 19).unwrap_or_default(),
        })
    }

    pub fn load_envelopes(&self, folder: &str) -> Vec<EnvelopeSummary> {
        let mut stmt = match self.conn.prepare(
            "SELECT uid, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date, \
             thread_id, labels_json, star_type, is_important, is_muted, has_attachment, size_bytes, category, snooze_until, snippet \
             FROM envelopes WHERE folder = ?1 ORDER BY raw_date DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut result = vec![];
        if let Ok(rows) = stmt.query_map(params![folder], |row| Self::row_to_envelope(row, 0)) {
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
                 (uid, folder, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date, \
                  thread_id, labels_json, star_type, is_important, is_muted, has_attachment, size_bytes, category, snooze_until, snippet) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
            )
            .map_err(|e| format!("prepare: {e}"))?;

        for env in envelopes {
            let labels_json = serde_json::to_string(&env.labels).unwrap_or_else(|_| "[]".into());
            let star_slug = env.star_type.map(|s| s.slug()).unwrap_or("");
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
                env.thread_id,
                labels_json,
                star_slug,
                env.is_important as i32,
                env.is_muted as i32,
                env.has_attachment as i32,
                env.size_bytes as i64,
                env.category.label(),
                env.snooze_until,
                env.snippet,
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
            "SELECT uid, sender, subject, date, is_read, recipient, cc, reply_to, message_id, raw_date, \
             thread_id, labels_json, star_type, is_important, is_muted, has_attachment, size_bytes, category, snooze_until, snippet \
             FROM envelopes WHERE folder = ?1 ORDER BY raw_date DESC LIMIT ?2 OFFSET ?3",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };

        let mut result = Vec::with_capacity(limit.min(256));
        if let Ok(rows) = stmt.query_map(params![folder, limit as i64, offset as i64], |row| {
            Self::row_to_envelope(row, 0)
        }) {
            for r in rows.flatten() {
                result.push(r);
            }
        }
        result
    }

    /// Search cached envelopes and message bodies across all folders.
    /// Supports full Gmail query grammar (`from:`, `is:`, `has:`, `OR`, `-`, quotes, dates, etc.)
    /// as well as fast SQL `LIKE` for plain multi-word queries.
    pub fn search_envelopes(&self, query: &str, limit: usize) -> Vec<(String, EnvelopeSummary)> {
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Vec::new();
        }

        let has_gmail_ops = trimmed.contains(':')
            || trimmed.contains('"')
            || trimmed.contains('(')
            || trimmed.contains('{')
            || trimmed.contains(" OR ")
            || trimmed.contains(" AND ")
            || trimmed.contains(" AROUND ")
            || trimmed.split_whitespace().any(|w| w.starts_with('-') || w.starts_with('+'));

        if has_gmail_ops {
            let expr = super::search_query::parse_gmail_query(trimmed);
            let mut stmt = match self.conn.prepare(
                "SELECT e.folder, e.uid, e.sender, e.subject, e.date, e.is_read, \
                 e.recipient, e.cc, e.reply_to, e.message_id, e.raw_date, \
                 e.thread_id, e.labels_json, e.star_type, e.is_important, e.is_muted, \
                 e.has_attachment, e.size_bytes, e.category, e.snooze_until, e.snippet, \
                 COALESCE(m.body, '') \
                 FROM envelopes e \
                 LEFT JOIN messages m ON m.uid = e.uid AND m.folder = e.folder \
                 ORDER BY e.raw_date DESC, e.uid DESC LIMIT 2000",
            ) {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            let mut out = Vec::with_capacity(limit.min(100));
            if let Ok(rows) = stmt.query_map([], |row| {
                let folder: String = row.get(0)?;
                let env = Self::row_to_envelope(row, 1)?;
                let body: String = row.get(21).unwrap_or_default();
                Ok((folder, env, body))
            }) {
                for (folder, env, body) in rows.flatten() {
                    let msg = super::search_query::SearchableMessage::new(
                        &folder,
                        &env,
                        if body.is_empty() { None } else { Some(body.as_str()) },
                        env.star_type.is_some(),
                    );
                    if expr.matches(&msg) {
                        out.push((folder, env));
                        if out.len() >= limit {
                            break;
                        }
                    }
                }
            }
            return out;
        }

        let terms: Vec<String> = trimmed
            .split_whitespace()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .take(6)
            .collect();
        if terms.is_empty() {
            return Vec::new();
        }

        let mut sql = String::from(
            "SELECT e.folder, e.uid, e.sender, e.subject, e.date, e.is_read, \
             e.recipient, e.cc, e.reply_to, e.message_id, e.raw_date, \
             e.thread_id, e.labels_json, e.star_type, e.is_important, e.is_muted, \
             e.has_attachment, e.size_bytes, e.category, e.snooze_until, e.snippet \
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
            let env = Self::row_to_envelope(row, 1)?;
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

    // ── Gmail Parity Tables (Labels, Snooze, Schedule, Templates, Filters, Raw, SyncState) ──

    pub fn set_sync_state(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| format!("set_sync_state: {e}"))?;
        Ok(())
    }

    pub fn get_sync_state(&self, key: &str) -> Option<String> {
        self.conn
            .prepare("SELECT value FROM sync_state WHERE key = ?1")
            .ok()?
            .query_row(params![key], |r| r.get(0))
            .ok()
    }

    pub fn save_raw_source(&self, folder: &str, uid: &str, raw: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO raw_sources (uid, folder, raw) VALUES (?1, ?2, ?3)",
                params![uid, folder, raw],
            )
            .map_err(|e| format!("save_raw_source: {e}"))?;
        Ok(())
    }

    pub fn load_raw_source(&self, folder: &str, uid: &str) -> Option<String> {
        self.conn
            .prepare("SELECT raw FROM raw_sources WHERE uid = ?1 AND folder = ?2")
            .ok()?
            .query_row(params![uid, folder], |r| r.get(0))
            .ok()
    }

    pub fn save_label(&self, label: &UserLabel) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO labels (id, name, bg_color, text_color, is_system) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![label.id, label.name, label.bg_color, label.text_color, label.is_system as i32],
            )
            .map_err(|e| format!("save_label: {e}"))?;
        Ok(())
    }

    pub fn load_labels(&self) -> Vec<UserLabel> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, name, bg_color, text_color, is_system FROM labels ORDER BY is_system DESC, name ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(UserLabel {
                id: r.get(0)?,
                name: r.get(1)?,
                bg_color: r.get(2)?,
                text_color: r.get(3)?,
                is_system: r.get::<_, i32>(4)? != 0,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
        out
    }

    pub fn delete_label(&self, id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM labels WHERE id = ?1", params![id])
            .map_err(|e| format!("delete_label: {e}"))?;
        Ok(())
    }

    pub fn save_snoozed(&self, item: &SnoozedItem) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO snoozed (folder, uid, wake_at_epoch) VALUES (?1, ?2, ?3)",
                params![item.folder, item.uid, item.wake_at_epoch],
            )
            .map_err(|e| format!("save_snoozed: {e}"))?;
        Ok(())
    }

    pub fn load_snoozed(&self) -> Vec<SnoozedItem> {
        let mut stmt = match self
            .conn
            .prepare("SELECT folder, uid, wake_at_epoch FROM snoozed ORDER BY wake_at_epoch ASC")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(SnoozedItem {
                folder: r.get(0)?,
                uid: r.get(1)?,
                wake_at_epoch: r.get(2)?,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
        out
    }

    pub fn delete_snoozed(&self, folder: &str, uid: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM snoozed WHERE folder = ?1 AND uid = ?2",
                params![folder, uid],
            )
            .map_err(|e| format!("delete_snoozed: {e}"))?;
        Ok(())
    }

    pub fn save_scheduled_send(&self, item: &ScheduledEmail) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO scheduled_sends (sender, recipient, cc, bcc, subject, body, send_at_epoch, in_reply_to, refs) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    item.from,
                    item.to,
                    item.cc,
                    item.bcc,
                    item.subject,
                    item.body,
                    item.send_at_epoch,
                    item.in_reply_to,
                    item.references,
                ],
            )
            .map_err(|e| format!("save_scheduled_send: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn load_scheduled_sends(&self) -> Vec<ScheduledEmail> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, sender, recipient, cc, bcc, subject, body, send_at_epoch, in_reply_to, refs \
             FROM scheduled_sends ORDER BY send_at_epoch ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(ScheduledEmail {
                id: r.get(0)?,
                from: r.get(1)?,
                to: r.get(2)?,
                cc: r.get(3)?,
                bcc: r.get(4)?,
                subject: r.get(5)?,
                body: r.get(6)?,
                send_at_epoch: r.get(7)?,
                in_reply_to: r.get(8)?,
                references: r.get(9)?,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
        out
    }

    pub fn delete_scheduled_send(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM scheduled_sends WHERE id = ?1", params![id])
            .map_err(|e| format!("delete_scheduled_send: {e}"))?;
        Ok(())
    }

    pub fn save_template(&self, name: &str, subject: &str, body: &str) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO templates (name, subject, body) VALUES (?1, ?2, ?3)",
                params![name, subject, body],
            )
            .map_err(|e| format!("save_template: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn load_templates(&self) -> Vec<EmailTemplate> {
        let mut stmt = match self
            .conn
            .prepare("SELECT id, name, subject, body FROM templates ORDER BY name ASC")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(EmailTemplate {
                id: r.get(0)?,
                name: r.get(1)?,
                subject: r.get(2)?,
                body: r.get(3)?,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
        out
    }

    pub fn delete_template(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM templates WHERE id = ?1", params![id])
            .map_err(|e| format!("delete_template: {e}"))?;
        Ok(())
    }

    pub fn save_local_filter(&self, filter: &LocalFilter) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO local_filters (query, add_label, archive, mark_read, star) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    filter.query,
                    filter.add_label,
                    filter.archive as i32,
                    filter.mark_read as i32,
                    filter.star as i32,
                ],
            )
            .map_err(|e| format!("save_local_filter: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn load_local_filters(&self) -> Vec<LocalFilter> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, query, add_label, archive, mark_read, star FROM local_filters ORDER BY id ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(LocalFilter {
                id: r.get(0)?,
                query: r.get(1)?,
                add_label: r.get(2)?,
                archive: r.get::<_, i32>(3)? != 0,
                mark_read: r.get::<_, i32>(4)? != 0,
                star: r.get::<_, i32>(5)? != 0,
            })
        }) {
            for item in rows.flatten() {
                out.push(item);
            }
        }
        out
    }

    pub fn delete_local_filter(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM local_filters WHERE id = ?1", params![id])
            .map_err(|e| format!("delete_local_filter: {e}"))?;
        Ok(())
    }

    // ── Compose Drafts ────────────────────────────────────────────

    pub fn save_compose_draft(&self, draft: &super::types::ComposeDraft) -> Result<i64, String> {
        let att_json = serde_json::to_string(&draft.attachments).unwrap_or_else(|_| "[]".into());
        if draft.id > 0 {
            self.conn
                .execute(
                    "INSERT OR REPLACE INTO compose_drafts \
                     (id, recipient, cc, bcc, subject, body, plain_text, in_reply_to, refs, attachments, updated_at_epoch) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        draft.id,
                        draft.to,
                        draft.cc,
                        draft.bcc,
                        draft.subject,
                        draft.body,
                        i64::from(draft.plain_text),
                        draft.in_reply_to,
                        draft.references,
                        att_json,
                        draft.updated_at_epoch,
                    ],
                )
                .map_err(|e| format!("save_compose_draft: {e}"))?;
            Ok(draft.id)
        } else {
            self.conn
                .execute(
                    "INSERT INTO compose_drafts \
                     (recipient, cc, bcc, subject, body, plain_text, in_reply_to, refs, attachments, updated_at_epoch) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        draft.to,
                        draft.cc,
                        draft.bcc,
                        draft.subject,
                        draft.body,
                        i64::from(draft.plain_text),
                        draft.in_reply_to,
                        draft.references,
                        att_json,
                        draft.updated_at_epoch,
                    ],
                )
                .map_err(|e| format!("save_compose_draft: {e}"))?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    pub fn load_compose_drafts(&self) -> Vec<super::types::ComposeDraft> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, recipient, cc, bcc, subject, body, plain_text, in_reply_to, refs, attachments, updated_at_epoch \
             FROM compose_drafts ORDER BY updated_at_epoch DESC, id DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let mut out = vec![];
        if let Ok(rows) = stmt.query_map([], |row| {
            let att_raw: String = row.get(9)?;
            let attachments: Vec<String> = serde_json::from_str(&att_raw).unwrap_or_default();
            Ok(super::types::ComposeDraft {
                id: row.get(0)?,
                to: row.get(1)?,
                cc: row.get(2)?,
                bcc: row.get(3)?,
                subject: row.get(4)?,
                body: row.get(5)?,
                plain_text: row.get::<_, i64>(6)? != 0,
                in_reply_to: row.get(7)?,
                references: row.get(8)?,
                attachments,
                updated_at_epoch: row.get(10)?,
            })
        }) {
            for d in rows.flatten() {
                out.push(d);
            }
        }
        out
    }

    pub fn delete_compose_draft(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM compose_drafts WHERE id = ?1", params![id])
            .map_err(|e| format!("delete_compose_draft: {e}"))?;
        Ok(())
    }

    // ── Maintenance ───────────────────────────────────────────────

    pub fn clear_all(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "DELETE FROM folders; DELETE FROM envelopes; DELETE FROM messages; \
                 DELETE FROM pending_actions; DELETE FROM drafts; DELETE FROM sync_state; \
                 DELETE FROM labels; DELETE FROM snoozed; DELETE FROM scheduled_sends; \
                 DELETE FROM templates; DELETE FROM local_filters; DELETE FROM raw_sources; \
                 DELETE FROM compose_drafts;",
            )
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

CREATE TABLE IF NOT EXISTS sync_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS labels (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    bg_color   TEXT,
    text_color TEXT,
    is_system  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS snoozed (
    folder        TEXT NOT NULL,
    uid           TEXT NOT NULL,
    wake_at_epoch INTEGER NOT NULL,
    PRIMARY KEY (folder, uid)
);

CREATE TABLE IF NOT EXISTS scheduled_sends (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    sender        TEXT NOT NULL,
    recipient     TEXT NOT NULL,
    cc            TEXT NOT NULL DEFAULT '',
    bcc           TEXT NOT NULL DEFAULT '',
    subject       TEXT NOT NULL DEFAULT '',
    body          TEXT NOT NULL DEFAULT '',
    send_at_epoch INTEGER NOT NULL,
    in_reply_to   TEXT,
    refs          TEXT
);

CREATE TABLE IF NOT EXISTS templates (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    name    TEXT NOT NULL UNIQUE,
    subject TEXT NOT NULL DEFAULT '',
    body    TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS local_filters (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    query     TEXT NOT NULL,
    add_label TEXT,
    archive   INTEGER NOT NULL DEFAULT 0,
    mark_read INTEGER NOT NULL DEFAULT 0,
    star      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS raw_sources (
    uid    TEXT NOT NULL,
    folder TEXT NOT NULL,
    raw    TEXT NOT NULL,
    PRIMARY KEY (uid, folder)
);

CREATE TABLE IF NOT EXISTS compose_drafts (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    recipient        TEXT NOT NULL DEFAULT '',
    cc               TEXT NOT NULL DEFAULT '',
    bcc              TEXT NOT NULL DEFAULT '',
    subject          TEXT NOT NULL DEFAULT '',
    body             TEXT NOT NULL DEFAULT '',
    plain_text       INTEGER NOT NULL DEFAULT 0,
    in_reply_to      TEXT,
    refs             TEXT,
    attachments      TEXT NOT NULL DEFAULT '[]',
    updated_at_epoch INTEGER NOT NULL DEFAULT 0
);
";
