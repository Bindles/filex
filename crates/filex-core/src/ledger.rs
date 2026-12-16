//! Ledger: what happened, and one-click undo for the last move.

use crate::db;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub source: String,
    pub path: Option<String>,
    pub from_path: Option<String>,
}

pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT id, ts, kind, source, path, from_path FROM events
         ORDER BY ts DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(Entry {
            id: r.get(0)?,
            ts: r.get(1)?,
            kind: r.get(2)?,
            source: r.get(3)?,
            path: r.get(4)?,
            from_path: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Undoes the newest ledger line of any kind. Returns what it did, or `None`.
pub fn undo_last(conn: &mut Connection, limit: usize) -> Result<Option<String>> {
    let _ = limit;
    Ok(crate::undo::undo_last(conn, &crate::data_dir())?.map(|outcome| outcome.message))
}

/// Moves the last recorded move back. Kept for older callers; undo_last covers every kind.
#[allow(dead_code)]
pub fn undo_last_move(conn: &mut Connection, limit: usize) -> Result<Option<String>> {
    let last_undo: i64 = db::get_meta(conn, "last_undo")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let found: Option<(i64, String, String)> = conn
        .query_row(
            "SELECT id, path, from_path FROM events
             WHERE kind = 'move' AND from_path IS NOT NULL AND id > ?1
             ORDER BY id DESC LIMIT 1",
            params![last_undo],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((event_id, now_path, old_path)) = found else {
        return Ok(None);
    };

    let from = Path::new(&now_path);
    let to = Path::new(&old_path);
    if !from.exists() {
        db::set_meta(conn, "last_undo", &event_id.to_string())?;
        return Ok(Some(format!(
            "Cannot undo: the file is not at {now_path} any more."
        )));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::rename(from, to)
        .with_context(|| format!("move back to {}", to.display()))?;

    conn.execute(
        "UPDATE files SET path = ?1 WHERE path = ?2",
        params![old_path, now_path],
    )?;
    let ts = db::now();
    conn.execute(
        "INSERT INTO events(ts, kind, source, path, from_path)
         VALUES (?1, 'rename', 'user', ?2, ?3)",
        params![ts, old_path, now_path],
    )?;
    db::set_meta(conn, "last_undo", &event_id.to_string())?;

    let _ = limit;
    Ok(Some(format!("Moved back: {now_path} -> {old_path}")))
}
