use std::path::PathBuf;
use rusqlite::{Connection, params};

use super::types::EnvelopeSummary;

/// Local SQLite email cache.
pub struct EmailCache {
    conn: Connection,
}

impl EmailCache {
    /// Open (or create) the cache database.
    pub fn open() -> Result<Self, String> {
        let path = Self::db_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create cache dir: {e}"))?;
        }

        let conn = Connection::open(&path)
            .map_err(|e| format!("Cannot open cache DB: {e}"))?;

        // Enable WAL mode for better concurrent read performance
        conn.execute_batch("PRAGMA journal_mode=WAL;")
            .map_err(|e| format!("PRAGMA: {e}"))?;

        // Run migrations
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("Schema migration: {e}"))?;

        Ok(Self { conn })
    }

    fn db_path() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("zem")
            .join("cache.db")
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
                "INSERT OR REPLACE INTO envelopes (uid, folder, sender, subject, date, is_read) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
            ])
            .map_err(|e| format!("insert envelope: {e}"))?;
        }
        drop(stmt);

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    pub fn load_envelopes(&self, folder: &str) -> Vec<EnvelopeSummary> {
        let mut stmt = match self.conn.prepare(
            "SELECT uid, sender, subject, date, is_read FROM envelopes WHERE folder = ?1",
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
            })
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

    // ── Maintenance ───────────────────────────────────────────────

    /// Clear all cached data (e.g. on sign-out or account switch).
    pub fn clear_all(&self) -> Result<(), String> {
        self.conn
            .execute_batch("DELETE FROM folders; DELETE FROM envelopes; DELETE FROM messages;")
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
";
