//! SQLite persistence with versioned migrations.

use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

use crate::error::AppResult;

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE settings (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL);
    CREATE TABLE matches (
        id TEXT PRIMARY KEY,            -- sha256 of the demo file (content-hash de-dup)
        path TEXT NOT NULL,
        file_name TEXT NOT NULL,
        source TEXT NOT NULL,
        map TEXT NOT NULL,
        imported_at TEXT NOT NULL,
        demo_date TEXT,
        summary_json TEXT NOT NULL,     -- MatchSummary fields that are derived from parsing
        data_json TEXT NOT NULL         -- cached normalized MatchData (parse cache)
    );
    CREATE TABLE jobs (
        id TEXT PRIMARY KEY,
        match_id TEXT NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        json TEXT NOT NULL,             -- Job (state, progress, error)
        request_json TEXT NOT NULL,     -- player + plan + render settings, for retry/resume
        plan_json TEXT NOT NULL,        -- ClipPlan snapshot
        done_clip_ids TEXT NOT NULL DEFAULT '[]' -- checkpoint: planned clip ids already rendered
    );
    CREATE TABLE clips (
        id TEXT PRIMARY KEY,
        match_id TEXT NOT NULL,
        job_id TEXT NOT NULL,
        created_at TEXT NOT NULL,
        json TEXT NOT NULL
    );
    CREATE INDEX clips_match ON clips(match_id);
    "#,
];

pub struct Db(pub Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        migrate(&conn)?;
        Ok(Self(Mutex::new(conn)))
    }

    #[cfg(test)]
    pub fn memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        migrate(&conn)?;
        Ok(Self(Mutex::new(conn)))
    }

    pub fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get_json(&self, sql: &str, id: &str) -> AppResult<Option<String>> {
        Ok(self.conn().query_row(sql, params![id], |r| r.get(0)).optional()?)
    }
}

fn migrate(conn: &Connection) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once_and_are_idempotent() {
        let db = Db::memory().unwrap();
        let v: i64 = db.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        migrate(&db.conn()).unwrap();
        db.conn().execute("INSERT INTO settings (id, json) VALUES (1, '{}')", []).unwrap();
        assert_eq!(db.get_json("SELECT json FROM settings WHERE id = ?1", "1").unwrap().as_deref(), Some("{}"));
    }
}
