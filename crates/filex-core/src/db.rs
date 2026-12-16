//! Database open, schema, and two small helpers.

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    root        TEXT NOT NULL UNIQUE,
    marker      TEXT,
    color       TEXT,
    confidence  REAL NOT NULL DEFAULT 1.0,
    pinned      INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS files (
    id          INTEGER PRIMARY KEY,
    fid         TEXT,
    volume      TEXT,
    path        TEXT NOT NULL UNIQUE,
    size        INTEGER NOT NULL DEFAULT 0,
    mtime       INTEGER NOT NULL DEFAULT 0,
    ext         TEXT,
    hash        TEXT,
    project_id  INTEGER REFERENCES projects(id),
    pinned      INTEGER NOT NULL DEFAULT 0,
    first_seen  INTEGER NOT NULL,
    last_seen   INTEGER NOT NULL,
    missing     INTEGER NOT NULL DEFAULT 0,
    score       REAL NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS files_fid ON files(fid);
-- Today and the Projects screen count files and find the newest event for
-- each project. Without these two indexes the cards query scanned every
-- event and every file once per project (100,000 rows x 300 projects).
-- They cover files(project_id) and files(missing) too; those older single
-- column indexes are dropped on open.
CREATE INDEX IF NOT EXISTS files_project_missing ON files(project_id, missing);
CREATE INDEX IF NOT EXISTS files_missing_seen ON files(missing, last_seen DESC);

CREATE TABLE IF NOT EXISTS events (
    id          INTEGER PRIMARY KEY,
    ts          INTEGER NOT NULL,
    kind        TEXT NOT NULL,
    source      TEXT NOT NULL,
    file_id     INTEGER,
    project_id  INTEGER,
    path        TEXT,
    from_path   TEXT,
    session_id  INTEGER,
    writer      TEXT
);
CREATE INDEX IF NOT EXISTS events_ts ON events(ts);
CREATE INDEX IF NOT EXISTS events_file ON events(file_id);
CREATE INDEX IF NOT EXISTS events_kind ON events(kind);
-- The newest event per project, and the newest changed paths in order.
CREATE INDEX IF NOT EXISTS events_project ON events(project_id, ts);
CREATE INDEX IF NOT EXISTS events_seen ON events(ts DESC, path ASC, kind, project_id);

CREATE TABLE IF NOT EXISTS sessions (
    id          INTEGER PRIMARY KEY,
    start       INTEGER NOT NULL,
    end         INTEGER NOT NULL,
    project_id  INTEGER,
    label       TEXT,
    note        TEXT,
    confidence  REAL NOT NULL DEFAULT 1.0
);
CREATE INDEX IF NOT EXISTS sessions_start ON sessions(start);
CREATE INDEX IF NOT EXISTS sessions_project ON sessions(project_id);

CREATE TABLE IF NOT EXISTS resume_points (
    id          INTEGER PRIMARY KEY,
    ts          INTEGER NOT NULL,
    session_id  INTEGER,
    project_id  INTEGER,
    payload     TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS blobs (
    hash        TEXT PRIMARY KEY,
    bytes       INTEGER NOT NULL,
    path        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS snapshots (
    id          INTEGER PRIMARY KEY,
    file_id     INTEGER,
    path        TEXT NOT NULL,
    ts          INTEGER NOT NULL,
    blob_hash   TEXT,
    reason      TEXT
);
CREATE INDEX IF NOT EXISTS snapshots_file ON snapshots(file_id);

CREATE TABLE IF NOT EXISTS wake (
    id          INTEGER PRIMARY KEY,
    path        TEXT NOT NULL,
    due_at      INTEGER NOT NULL,
    state       TEXT NOT NULL DEFAULT 'new',
    snoozes     INTEGER NOT NULL DEFAULT 0,
    decided_at  INTEGER,
    reason      TEXT
);

CREATE TABLE IF NOT EXISTS rank (
    target_kind TEXT NOT NULL,
    target_id   INTEGER NOT NULL,
    score       REAL NOT NULL,
    updated_at  INTEGER NOT NULL,
    PRIMARY KEY (target_kind, target_id)
);

CREATE TABLE IF NOT EXISTS inbox (
    id          INTEGER PRIMARY KEY,
    ts          INTEGER NOT NULL,
    text        TEXT NOT NULL,
    project_id  INTEGER,
    note_path   TEXT
);

CREATE TABLE IF NOT EXISTS meta (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS apps (
    name        TEXT PRIMARY KEY,
    first_run   INTEGER NOT NULL,
    last_run    INTEGER NOT NULL,
    runs        INTEGER NOT NULL DEFAULT 1,
    title       TEXT
);

CREATE TABLE IF NOT EXISTS collections (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    query       TEXT NOT NULL,
    project_id  INTEGER,
    created_at  INTEGER NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(path, body, tokenize='unicode61');
"#;

/// Tuning for speed without a memory bill:
/// - `mmap_size` reads pages straight from the file. The mapped range is
///   virtual, so it costs no memory until a page is touched.
/// - `cache_size` is 8 MB, not SQLite's 2 MB default. Search gets faster and
///   the cost is small and fixed.
/// - `synchronous=NORMAL` with WAL is safe for this app: a crash can lose the
///   last few milliseconds of index writes, and the next scan finds them again.
fn tune(conn: &Connection) {
    // Wait first: an old database can be busy while another process builds
    // the indexes, and the journal-mode change needs a lock of its own.
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    let _ = conn.pragma_update(None, "synchronous", "NORMAL");
    let _ = conn.pragma_update(None, "mmap_size", 128i64 * 1024 * 1024);
    let _ = conn.pragma_update(None, "cache_size", -8192);
    let _ = conn.pragma_update(None, "temp_store", "MEMORY");
}

pub fn init(conn: &Connection) -> Result<()> {
    tune(conn);
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.execute_batch(SCHEMA).context("create schema")?;
    search_index(conn)?;
    key_the_search_table(conn)?;
    Ok(())
}

/// The search index: `files(missing, score DESC, last_seen DESC, id DESC)`.
/// Search drives from this index in order and checks FTS5 membership, so it
/// stops after 50 hits instead of sorting every match. An older database gets
/// the `score` column here, filled from rank when rank has rows.
fn search_index(conn: &Connection) -> Result<()> {
    let has_score = {
        let mut stmt = conn.prepare("PRAGMA table_info(files)")?;
        let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
        let mut found = false;
        for name in names {
            if name? == "score" {
                found = true;
            }
        }
        found
    };
    if !has_score {
        conn.execute_batch("ALTER TABLE files ADD COLUMN score REAL NOT NULL DEFAULT 0")?;
        conn.execute_batch(
            "UPDATE files SET score = COALESCE(
                 (SELECT r.score FROM rank r WHERE r.target_kind = 'file' AND r.target_id = files.id), 0)",
        )?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS files_ranked
             ON files(missing, score DESC, last_seen DESC, id DESC);
         CREATE INDEX IF NOT EXISTS files_hash ON files(hash) WHERE hash IS NOT NULL;
         DROP INDEX IF EXISTS files_order;
         DROP INDEX IF EXISTS files_project;
         DROP INDEX IF EXISTS files_missing;",
    )?;
    Ok(())
}

/// The search table is keyed by `files.id`. An older table used its own rowids,
/// so a row cannot be found or replaced by file. Such a table is dropped once.
/// The bodies are gone with it, so the next scan refills them and clears the
/// `fts_dirty` mark. A full scan of 100,000 files pays this one time.
fn key_the_search_table(conn: &Connection) -> Result<()> {
    if get_meta(conn, "fts_key")?.as_deref() == Some("file_id") {
        return Ok(());
    }
    let stale: i64 = conn.query_row("SELECT COUNT(*) FROM files_fts", [], |row| row.get(0))?;
    if stale > 0 {
        // The mark goes in with the drop, in one step. A crash can then never
        // leave an empty table with no mark on it, which would lose search
        // without saying so.
        let tx = conn.unchecked_transaction()?;
        set_meta(&tx, "fts_dirty", "1")?;
        tx.execute_batch(
            "DROP TABLE files_fts;
             CREATE VIRTUAL TABLE files_fts USING fts5(path, body, tokenize='unicode61');",
        )?;
        set_meta(&tx, "fts_key", "file_id")?;
        tx.commit()?;
        return Ok(());
    }
    set_meta(conn, "fts_key", "file_id")?;
    Ok(())
}

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("make {}", parent.display()))?;
    }
    let conn = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
    init(&conn)?;
    Ok(conn)
}

pub fn open_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    init(&conn)?;
    Ok(conn)
}

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
    let mut rows = stmt.query(rusqlite::params![key])?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_search_table_is_rebuilt_once() {
        let conn = Connection::open_in_memory().unwrap();
        init(&conn).unwrap();
        conn.execute_batch(
            "DROP TABLE files_fts;
             CREATE VIRTUAL TABLE files_fts USING fts5(path, body, tokenize='unicode61');
             INSERT INTO files_fts(path, body) VALUES ('C:/old.md', 'old words');
             DELETE FROM meta WHERE key = 'fts_key';",
        )
        .unwrap();

        init(&conn).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM files_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 0, "an old table holds rows that no file can match");
        assert_eq!(get_meta(&conn, "fts_dirty").unwrap().as_deref(), Some("1"));

        // A second start must not throw the refilled table away again.
        init(&conn).unwrap();
        assert_eq!(get_meta(&conn, "fts_key").unwrap().as_deref(), Some("file_id"));
        assert_eq!(get_meta(&conn, "fts_dirty").unwrap().as_deref(), Some("1"));
    }
}
