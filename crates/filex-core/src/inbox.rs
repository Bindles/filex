//! Inbox: one line, anywhere, saved before you can forget it.

use crate::db::now;
use crate::index;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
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

    // The note row, its event, the cached project time and the search row go
    // in one transaction.
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO inbox(ts, text, project_id, note_path) VALUES (?1, ?2, ?3, ?4)",
        params![ts, text.trim(), project_id, path.to_string_lossy()],
    )?;
    tx.execute(
        "INSERT INTO events(ts, kind, source, project_id, path)
         VALUES (?1, 'note', 'user', ?2, ?3)",
        params![ts, project_id, path.to_string_lossy()],
    )?;
    crate::db::touch_project(&tx, project_id, ts)?;

    // The note file is a row of the index, so search finds it at once and the
    // search row stays keyed by the file id like every other row.
    let path_text = path.to_string_lossy().to_string();
    let body = std::fs::read_to_string(&path).unwrap_or_default();
    let size = body.len() as i64;
    // The note file is not under a project root, so its row has no project;
    // the inbox table keeps the project link for the Project screen.
    let was_missing: Option<i64> = tx
        .query_row(
            "SELECT missing FROM files WHERE path = ?1",
            params![&path_text],
            |r| r.get(0),
        )
        .optional()?;
    tx.execute(
        "INSERT INTO files(fid, path, size, mtime, ext, first_seen, last_seen, missing)
         VALUES (?1, ?2, ?3, ?4, 'md', ?4, ?4, 0)
         ON CONFLICT(path) DO UPDATE SET
             size = excluded.size,
             mtime = excluded.mtime,
             last_seen = excluded.last_seen,
             missing = 0",
        params![format!("note:{month}"), path_text, size, ts],
    )?;
    if was_missing != Some(0) {
        crate::db::adjust_live(&tx, 1)?;
    }
    let file_id: i64 = tx.query_row(
        "SELECT id FROM files WHERE path = ?1",
        params![path_text],
        |r| r.get(0),
    )?;
    index::index_fts(&tx, file_id, &path_text, &body)?;
    tx.commit()?;

    Ok(path)
}

pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare("SELECT ts, text FROM inbox ORDER BY ts DESC LIMIT ?1")?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
