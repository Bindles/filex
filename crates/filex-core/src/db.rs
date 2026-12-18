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
    created_at  INTEGER NOT NULL,
    -- Latest event ts, kept by the event writers through db::touch_project.
    last_alive  INTEGER,
    -- Copy of the project's rank score, kept by rank::rescore.
    score       REAL NOT NULL DEFAULT 0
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
    live_count_cache(conn)?;
    project_activity(conn)?;
    project_scores(conn)?;
    search_index(conn)?;
    key_the_search_table(conn)?;
    Ok(())
}

/// Caches each project's newest event ts in `projects.last_alive`.
fn project_activity(conn: &Connection) -> Result<()> {
    let has_column = {
        let mut stmt = conn.prepare("PRAGMA table_info(projects)")?;
        let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
        let mut found = false;
        for name in names {
            if name? == "last_alive" {
                found = true;
            }
        }
        found
    };
    // Add the column and fill it in one transaction, and record that the fill
    // is done. If an earlier build stopped between the two statements (the
    // column exists, the marker does not), fill the NULL rows on this open.
    let tx = conn.unchecked_transaction()?;
    if !has_column {
        tx.execute_batch("ALTER TABLE projects ADD COLUMN last_alive INTEGER")?;
    }
    let filled: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM meta WHERE key = 'last_alive_filled')",
        [],
        |row| row.get(0),
    )?;
    if !filled {
        tx.execute_batch(
            "UPDATE projects SET last_alive = (
                 SELECT MAX(e.ts) FROM events e WHERE e.project_id = projects.id
             ) WHERE last_alive IS NULL;
             INSERT INTO meta(key, value) VALUES ('last_alive_filled', '1')
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Caches each project's rank score in `projects.score` and builds the small
/// indexes Today uses. The old Today query joined 20,000 projects to rank and
/// sorted them on every open; on the 1M index it touched the whole projects
/// table and about 10 MB stayed in memory. Today now walks
/// `projects_today(score, alive, name)` for the cards it shows, and
/// `projects_alive(alive)` counts the alive projects. `rank::rescore` writes
/// the copy with the project's rank row. An older database gets the column
/// and a one-time fill on open.
fn project_scores(conn: &Connection) -> Result<()> {
    let has_column = {
        let mut stmt = conn.prepare("PRAGMA table_info(projects)")?;
        let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
        let mut found = false;
        for name in names {
            if name? == "score" {
                found = true;
            }
        }
        found
    };
    let tx = conn.unchecked_transaction()?;
    if !has_column {
        tx.execute_batch("ALTER TABLE projects ADD COLUMN score REAL NOT NULL DEFAULT 0")?;
    }
    let filled: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM meta WHERE key = 'project_score_filled')",
        [],
        |row| row.get(0),
    )?;
    if !filled {
        tx.execute_batch(
            "UPDATE projects SET score = COALESCE(
                 (SELECT r.score FROM rank r WHERE r.target_kind = 'project' AND r.target_id = projects.id), 0);
             INSERT INTO meta(key, value) VALUES ('project_score_filled', '1')
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
        )?;
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS projects_today
             ON projects(score DESC, COALESCE(last_alive, created_at) DESC, name ASC);
         CREATE INDEX IF NOT EXISTS projects_alive
             ON projects(COALESCE(last_alive, created_at));",
    )?;
    tx.commit()?;
    Ok(())
}

/// Today and Projects need the newest event ts for every project. An older
/// database got it with one `MAX(ts)` index seek per project (about 40 ms for
/// 20,000 projects on the 1M index). The value is now cached in
/// `projects.last_alive`. The code that writes an event with a project id
/// moves it forward with `touch_project`; a trigger was tried and doubled the
/// 100,000-file cold scan (3.83-4.03 s to 7.33-7.34 s), so it was dropped.
/// An older database gets the column and a one-time fill on open.
///
/// The same shape is used for the live file count (`files.live_count`).
/// Counting 1,000,000 entries of `files_missing_seen` took 29 ms on the
/// rebuilt 1M index. An older database gets the value once on open; writers
/// move it by the rows they add, hide or bring back, and a full scan recounts
/// it exactly before its transaction commits.
fn live_count_cache(conn: &Connection) -> Result<()> {
    if get_meta(conn, "files.live_count")?.is_none() {
        recount_live(conn)?;
    }
    Ok(())
}

/// The number of files with `missing = 0`, from the cache in `meta`.
pub fn live_count(conn: &Connection) -> Result<i64> {
    if let Some(text) = get_meta(conn, "files.live_count")? {
        if let Ok(value) = text.parse::<i64>() {
            return Ok(value);
        }
    }
    recount_live(conn)
}

/// Moves the cached live file count by `delta`. Call it only for rows that
/// really changed state: a row already missing, or a miss, must not count
/// again. Clamped at zero; rebuilds the cache if the key is missing.
pub fn adjust_live(conn: &Connection, delta: i64) -> Result<()> {
    if delta == 0 {
        return Ok(());
    }
    let changed = conn.execute(
        "UPDATE meta SET value = CAST(MAX(CAST(value AS INTEGER) + ?1, 0) AS TEXT)
         WHERE key = 'files.live_count'",
        rusqlite::params![delta],
    )?;
    if changed == 0 {
        recount_live(conn)?;
    }
    Ok(())
}

/// Counts live files and stores the exact value in `meta`.
pub fn recount_live(conn: &Connection) -> Result<i64> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |row| {
        row.get(0)
    })?;
    set_meta(conn, "files.live_count", &count.to_string())?;
    Ok(count)
}

/// Moves a project's cached latest event ts forward. Call it after writing an
/// event that carries a project id. A lower or equal ts changes nothing.
pub(crate) fn touch_project(conn: &Connection, project_id: Option<i64>, ts: i64) -> Result<()> {
    if let Some(project_id) = project_id {
        conn.prepare_cached(
            "UPDATE projects SET last_alive = ?1
             WHERE id = ?2 AND (last_alive IS NULL OR last_alive < ?1)",
        )?
        .execute(rusqlite::params![ts, project_id])?;
    }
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
        assert_eq!(
            get_meta(&conn, "fts_key").unwrap().as_deref(),
            Some("file_id")
        );
        assert_eq!(get_meta(&conn, "fts_dirty").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn an_old_projects_table_gets_last_alive_and_a_fill() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE projects (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL UNIQUE,
                 marker TEXT, color TEXT, confidence REAL NOT NULL DEFAULT 1.0,
                 pinned INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
             CREATE TABLE events (
                 id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, kind TEXT NOT NULL,
                 source TEXT NOT NULL, file_id INTEGER, project_id INTEGER, path TEXT,
                 from_path TEXT, session_id INTEGER, writer TEXT);
             INSERT INTO projects(id, name, root, created_at) VALUES (1, 'a', 'C:/a', 10);
             INSERT INTO projects(id, name, root, created_at) VALUES (2, 'b', 'C:/b', 20);
             INSERT INTO projects(id, name, root, created_at) VALUES (3, 'c', 'C:/c', 30);
             INSERT INTO events(ts, kind, source, project_id) VALUES (100, 'write', 'test', 1);
             INSERT INTO events(ts, kind, source, project_id) VALUES (50, 'write', 'test', 1);
             INSERT INTO events(ts, kind, source, project_id) VALUES (70, 'write', 'test', 2);",
        )
        .unwrap();
        init(&conn).unwrap();
        let alive: Vec<Option<i64>> = conn
            .prepare("SELECT last_alive FROM projects ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(alive, vec![Some(100), Some(70), None]);
        let project_indexes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index'
                 AND name IN ('projects_today', 'projects_alive')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(project_indexes, 2, "an old database gets the Today indexes");
        let scores: Vec<f64> = conn
            .prepare("SELECT score FROM projects ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(scores, vec![0.0, 0.0, 0.0]);
        // A later open keeps the cached value instead of filling it again.
        conn.execute("UPDATE projects SET last_alive = 5 WHERE id = 1", [])
            .unwrap();
        init(&conn).unwrap();
        let one: Option<i64> = conn
            .query_row("SELECT last_alive FROM projects WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(one, Some(5));

        // A database left with the column but no fill marker (the old
        // two-statement migration stopped early) fills its NULL rows on open.
        conn.execute_batch(
            "DELETE FROM meta WHERE key = 'last_alive_filled';
             INSERT INTO projects(id, name, root, created_at) VALUES (4, 'd', 'C:/d', 40);
             INSERT INTO events(ts, kind, source, project_id) VALUES (80, 'write', 'test', 4);",
        )
        .unwrap();
        init(&conn).unwrap();
        let alive: Vec<Option<i64>> = conn
            .prepare("SELECT last_alive FROM projects ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(alive, vec![Some(5), Some(70), None, Some(80)]);
    }

    #[test]
    fn touch_project_moves_last_alive_forward_only() {
        let conn = open_memory().unwrap();
        conn.execute(
            "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'a', 'C:/a', 10)",
            [],
        )
        .unwrap();
        touch_project(&conn, Some(1), 100).unwrap();
        touch_project(&conn, None, 200).unwrap();
        touch_project(&conn, Some(1), 50).unwrap();
        let alive: Option<i64> = conn
            .query_row("SELECT last_alive FROM projects WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(alive, Some(100));
        touch_project(&conn, Some(1), 150).unwrap();
        let alive: Option<i64> = conn
            .query_row("SELECT last_alive FROM projects WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(alive, Some(150));
    }

    #[test]
    fn the_project_score_is_cached_and_filled_from_rank() {
        let conn = open_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO projects(id, name, root, created_at) VALUES
                 (1, 'a', 'C:/a', 10), (2, 'b', 'C:/b', 20), (3, 'c', 'C:/c', 30);
             INSERT INTO rank(target_kind, target_id, score, updated_at) VALUES
                 ('project', 1, 0.5, 10), ('project', 2, 0.8, 10);
             DELETE FROM meta WHERE key = 'project_score_filled';",
        )
        .unwrap();
        // An older database gets the score copy once on open.
        init(&conn).unwrap();
        let scores: Vec<f64> = conn
            .prepare("SELECT score FROM projects ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(scores, vec![0.5, 0.8, 0.0]);
        // A later open keeps the copy; rescore is what moves it.
        conn.execute("UPDATE projects SET score = 0.4 WHERE id = 1", [])
            .unwrap();
        init(&conn).unwrap();
        let one: f64 = conn
            .query_row("SELECT score FROM projects WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(one, 0.4);
    }

    #[test]
    fn the_live_file_count_is_cached_and_rebuilt_when_missing() {
        let conn = Connection::open_in_memory().unwrap();
        init(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, missing)
             VALUES ('a', 'C:/a.md', 1, 0, 0, 0, 0),
                    ('b', 'C:/b.md', 1, 0, 0, 0, 0),
                    ('c', 'C:/c.md', 1, 0, 0, 0, 1);
             DELETE FROM meta WHERE key = 'files.live_count';",
        )
        .unwrap();
        // An older database gets the value once on open.
        init(&conn).unwrap();
        assert_eq!(live_count(&conn).unwrap(), 2);
        assert_eq!(
            get_meta(&conn, "files.live_count").unwrap().as_deref(),
            Some("2")
        );
        // Writers move the cache by the rows they really change.
        adjust_live(&conn, 1).unwrap();
        assert_eq!(live_count(&conn).unwrap(), 3);
        adjust_live(&conn, -2).unwrap();
        assert_eq!(live_count(&conn).unwrap(), 1);
        // A missing key is rebuilt from the rows, not moved blindly.
        conn.execute("DELETE FROM meta WHERE key = 'files.live_count'", [])
            .unwrap();
        adjust_live(&conn, 1).unwrap();
        assert_eq!(live_count(&conn).unwrap(), 2);
        // A recount takes the exact table value.
        conn.execute("UPDATE files SET missing = 1 WHERE path = 'C:/a.md'", [])
            .unwrap();
        assert_eq!(recount_live(&conn).unwrap(), 1);
        // A corrupt value falls back to a recount.
        set_meta(&conn, "files.live_count", "not-a-number").unwrap();
        assert_eq!(live_count(&conn).unwrap(), 1);
    }
}
