//! Inbox: one line, anywhere, saved before you can forget it.

use crate::db::now;
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn notes_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("notes")
}

/// Saves one line as a note and as an event. Returns the note file path.
pub fn capture(
    conn: &Connection,
    data_dir: &Path,
    text: &str,
    project_id: Option<i64>,
) -> Result<PathBuf> {
    let ts = now();
    let stamp = chrono::Local::now();
    let month = stamp.format("%Y-%m").to_string();
    let line = format!("- {}  {}\n", stamp.format("%Y-%m-%d %H:%M"), text.trim());

    let dir = notes_dir(data_dir);
    std::fs::create_dir_all(&dir).with_context(|| format!("make {}", dir.display()))?;
    let path = dir.join(format!("{month}.md"));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("open {}", path.display()))?;
    file.write_all(line.as_bytes())?;

    conn.execute(
        "INSERT INTO inbox(ts, text, project_id, note_path) VALUES (?1, ?2, ?3, ?4)",
        params![ts, text.trim(), project_id, path.to_string_lossy()],
    )?;
    conn.execute(
        "INSERT INTO events(ts, kind, source, project_id, path)
         VALUES (?1, 'note', 'user', ?2, ?3)",
        params![ts, project_id, path.to_string_lossy()],
    )?;
    conn.execute("DELETE FROM files_fts WHERE path = ?1", params![path.to_string_lossy()])?;
    let body = std::fs::read_to_string(&path).unwrap_or_default();
    conn.execute(
        "INSERT INTO files_fts(path, body) VALUES (?1, ?2)",
        params![path.to_string_lossy(), body],
    )?;

    Ok(path)
}

pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<(i64, String)>> {
    let mut stmt =
        conn.prepare("SELECT ts, text FROM inbox ORDER BY ts DESC LIMIT ?1")?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
