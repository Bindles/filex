//! Undo: every ledger line can be taken back in one call.
//!
//! - a delete comes back from the Windows Recycle Bin first, then from a
//!   saved copy; when neither exists the ledger gets a `no copy` mark.
//! - a move or a rename goes back to its old path, matched by `fid`.
//! - a write puts the newest saved copy of the old bytes back.
//!
//! Lines written by an undo carry source `undo`, so they are never undone.

use crate::{db, index, snapshots};
use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct UndoOutcome {
    pub message: String,
    pub kind: String,
    pub ok: bool,
    pub no_copy: bool,
}

struct Row {
    id: i64,
    kind: String,
    file_id: Option<i64>,
    project_id: Option<i64>,
    path: Option<String>,
    from_path: Option<String>,
}

// ------------------------------------------------------------- done set ---

fn load_done(conn: &Connection) -> Result<Vec<i64>> {
    let Some(text) = db::get_meta(conn, "undo.done")? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn save_done(conn: &Connection, mut done: Vec<i64>, id: i64) -> Result<()> {
    if !done.contains(&id) {
        done.push(id);
    }
    db::set_meta(conn, "undo.done", &serde_json::to_string(&done)?)?;
    db::set_meta(conn, "last_undo", &id.to_string())?;
    Ok(())
}

fn next_candidate(conn: &Connection) -> Result<Option<Row>> {
    let done = load_done(conn)?;
    let mut sql = String::from(
        "SELECT id, kind, file_id, project_id, path, from_path FROM events
         WHERE kind IN ('delete', 'move', 'rename', 'write')
           AND source NOT IN ('undo', 'user')",
    );
    if !done.is_empty() {
        sql.push_str(" AND id NOT IN (");
        for at in 0..done.len() {
            if at > 0 {
                sql.push(',');
            }
            sql.push('?');
        }
        sql.push(')');
    }
    sql.push_str(" ORDER BY id DESC LIMIT 1");

    let mut stmt = conn.prepare(&sql)?;
    let values: Vec<i64> = done;
    let mut rows = stmt.query(rusqlite::params_from_iter(values.iter()))?;
    match rows.next()? {
        Some(row) => Ok(Some(Row {
            id: row.get(0)?,
            kind: row.get(1)?,
            file_id: row.get(2)?,
            project_id: row.get(3)?,
            path: row.get(4)?,
            from_path: row.get(5)?,
        })),
        None => Ok(None),
    }
}

fn log_line(
    conn: &Connection,
    kind: &str,
    row: &Row,
    path: &str,
    from: Option<&str>,
) -> Result<()> {
    index::add_event(
        conn,
        db::now(),
        kind,
        "undo",
        row.file_id,
        row.project_id,
        path,
        from,
    )
}

fn mark_no_copy(conn: &Connection, row: &Row, path: &str, why: &str) -> Result<UndoOutcome> {
    log_line(conn, "no_copy", row, path, None)?;
    Ok(UndoOutcome {
        message: format!("No copy: {path} cannot be brought back ({why})."),
        kind: row.kind.clone(),
        ok: false,
        no_copy: true,
    })
}

fn newest_snapshot(conn: &Connection, file_id: Option<i64>, path: &str) -> Result<Option<i64>> {
    let found: Option<i64> = match file_id {
        Some(id) => conn
            .query_row(
                "SELECT id FROM snapshots
                 WHERE (file_id = ?1 OR lower(path) = lower(?2)) AND blob_hash IS NOT NULL
                 ORDER BY ts DESC, id DESC LIMIT 1",
                params![id, path],
                |r| r.get(0),
            )
            .ok(),
        None => conn
            .query_row(
                "SELECT id FROM snapshots
                 WHERE lower(path) = lower(?1) AND blob_hash IS NOT NULL
                 ORDER BY ts DESC, id DESC LIMIT 1",
                params![path],
                |r| r.get(0),
            )
            .ok(),
    };
    Ok(found)
}

fn try_snapshot(conn: &Connection, data_dir: &Path, row: &Row, path: &str) -> Result<bool> {
    let Some(snap) = newest_snapshot(conn, row.file_id, path)? else {
        return Ok(false);
    };
    let dest = Path::new(path);
    match snapshots::restore(conn, data_dir, snap, dest) {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

fn unmiss(conn: &Connection, path: &str) -> Result<()> {
    let was_missing: i64 = conn.query_row(
        "SELECT COUNT(*) FROM files WHERE lower(path) = lower(?1) AND missing <> 0",
        params![path],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE files SET missing = 0, last_seen = ?1 WHERE lower(path) = lower(?2)",
        params![db::now(), path],
    )?;
    db::adjust_live(conn, was_missing)?;
    Ok(())
}

// -------------------------------------------------------- recycle bin ---

/// Reads a `$I` metadata file: deletion time and the original path.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_recycle_info(bytes: &[u8]) -> Option<(u64, String)> {
    if bytes.len() < 26 || &bytes[0..2] != b"$I" {
        return None;
    }
    let stamp = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
    // Windows 10 writes the path length at offset 24 and the path at 28.
    // Older versions put the path straight at 24.
    let v2 = bytes.len() >= 28 && {
        let field = u32::from_le_bytes(bytes[24..28].try_into().ok()?);
        field as usize == (bytes.len() - 28) / 2 || field as usize == bytes.len() - 28
    };
    let start = if v2 { 28 } else { 24 };
    let mut units = Vec::new();
    for chunk in bytes[start..].chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let path = String::from_utf16_lossy(&units);
    if path.is_empty() {
        None
    } else {
        Some((stamp, path))
    }
}

#[cfg(windows)]
fn restore_from_recycle_bin(original: &str) -> bool {
    let bytes = original.as_bytes();
    if original.len() < 3 || bytes[1] != b':' {
        return false;
    }
    let bin = format!("{}:\\$Recycle.Bin", &original[..1]);
    let Ok(users) = std::fs::read_dir(&bin) else {
        return false;
    };
    let mut hits: Vec<(u64, std::path::PathBuf, std::path::PathBuf)> = Vec::new();
    for user in users.flatten() {
        let Ok(entries) = std::fs::read_dir(user.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.to_uppercase().starts_with("$I") {
                continue;
            }
            let Ok(info) = std::fs::read(entry.path()) else {
                continue;
            };
            let Some((stamp, path)) = parse_recycle_info(&info) else {
                continue;
            };
            if path
                .replace('/', "\\")
                .eq_ignore_ascii_case(&original.replace('/', "\\"))
            {
                let data_name = format!("$R{}", &name[2..]);
                let data = entry.path().with_file_name(data_name);
                if data.exists() {
                    hits.push((stamp, data, entry.path()));
                }
            }
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    let Some((_, data, info)) = hits.into_iter().next() else {
        return false;
    };
    let dest = Path::new(original);
    if dest.exists() {
        return false;
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::rename(&data, dest).is_err() {
        return false;
    }
    let _ = std::fs::remove_file(info);
    true
}

#[cfg(not(windows))]
fn restore_from_recycle_bin(_original: &str) -> bool {
    false
}

// -------------------------------------------------------------- actions ---

fn undo_delete(conn: &Connection, data_dir: &Path, row: &Row) -> Result<UndoOutcome> {
    let path = row.path.clone().unwrap_or_default();
    if path.is_empty() {
        return mark_no_copy(conn, row, "(unknown path)", "no path on the ledger line");
    }

    let mut restored = restore_from_recycle_bin(&path);
    if !restored {
        restored = try_snapshot(conn, data_dir, row, &path)?;
    }
    if !restored {
        return mark_no_copy(conn, row, &path, "not in the Recycle Bin and no saved copy");
    }
    unmiss(conn, &path)?;
    log_line(conn, "create", row, &path, None)?;
    Ok(UndoOutcome {
        message: format!("Restored: {path}"),
        kind: "delete".to_string(),
        ok: true,
        no_copy: false,
    })
}

fn undo_move(conn: &Connection, row: &Row) -> Result<UndoOutcome> {
    let new_path = row.path.clone().unwrap_or_default();
    let Some(old_path) = row.from_path.clone() else {
        return Ok(UndoOutcome {
            message: format!("Cannot undo: no old path is recorded for {new_path}."),
            kind: row.kind.clone(),
            ok: false,
            no_copy: false,
        });
    };
    if new_path.is_empty() || !Path::new(&new_path).exists() {
        return Ok(UndoOutcome {
            message: format!("Cannot undo: the file is not at {new_path} any more."),
            kind: row.kind.clone(),
            ok: false,
            no_copy: false,
        });
    }
    let dest = Path::new(&old_path);
    if dest.exists() {
        return Ok(UndoOutcome {
            message: format!("Cannot undo: {old_path} already exists."),
            kind: row.kind.clone(),
            ok: false,
            no_copy: false,
        });
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::rename(&new_path, &old_path) {
        return Ok(UndoOutcome {
            message: format!("Cannot undo {new_path}: {error}"),
            kind: row.kind.clone(),
            ok: false,
            no_copy: false,
        });
    }

    // One file row, or every row below a moved folder.
    let folder_move = row.file_id.is_none() && Path::new(&old_path).is_dir();
    if folder_move {
        let old_prefix = format!("{}\\", old_path.trim_end_matches('\\'));
        let new_prefix = format!("{}\\", new_path.trim_end_matches('\\'));
        let rows: Vec<(i64, String)> = {
            let mut stmt = conn.prepare("SELECT id, path FROM files")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, path) in rows {
            if path.len() >= new_prefix.len()
                && path[..new_prefix.len()].eq_ignore_ascii_case(&new_prefix)
            {
                let updated = format!("{old_prefix}{}", &path[new_prefix.len()..]);
                let _ = conn.execute(
                    "UPDATE files SET path = ?1 WHERE id = ?2",
                    params![updated, id],
                );
                let _ = conn.execute(
                    "UPDATE files_fts SET path = ?1 WHERE rowid = ?2",
                    params![updated, id],
                );
            }
        }
    } else {
        let was_missing: i64 = conn.query_row(
            "SELECT COUNT(*) FROM files WHERE lower(path) = lower(?1) AND missing <> 0",
            params![new_path],
            |r| r.get(0),
        )?;
        conn.execute(
            "UPDATE files SET path = ?1, missing = 0, last_seen = ?2 WHERE lower(path) = lower(?3)",
            params![old_path, db::now(), new_path],
        )?;
        db::adjust_live(conn, was_missing)?;
        if let Some(id) = row.file_id {
            let _ = conn.execute(
                "UPDATE files_fts SET path = ?1 WHERE rowid = ?2",
                params![old_path, id],
            );
        }
    }
    log_line(conn, "move", row, &old_path, Some(&new_path))?;
    Ok(UndoOutcome {
        message: format!("Moved back: {new_path} -> {old_path}"),
        kind: row.kind.clone(),
        ok: true,
        no_copy: false,
    })
}

fn undo_write(conn: &Connection, data_dir: &Path, row: &Row) -> Result<UndoOutcome> {
    let path = row.path.clone().unwrap_or_default();
    if path.is_empty() {
        return mark_no_copy(conn, row, "(unknown path)", "no path on the ledger line");
    }
    if !try_snapshot(conn, data_dir, row, &path)? {
        return mark_no_copy(conn, row, &path, "no saved copy of the old bytes");
    }
    let meta = std::fs::metadata(&path).ok();
    let size = meta.as_ref().map(|m| m.len() as i64).unwrap_or(0);
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(db::now);
    let ext = Path::new(&path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let was_missing: i64 = conn.query_row(
        "SELECT COUNT(*) FROM files WHERE lower(path) = lower(?1) AND missing <> 0",
        params![path],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE files SET size = ?1, mtime = ?2, last_seen = ?3, missing = 0
         WHERE lower(path) = lower(?4)",
        params![size, mtime, db::now(), path],
    )?;
    db::adjust_live(conn, was_missing)?;
    if let Some(id) = row.file_id {
        if index::is_text(&ext) {
            if let Some(body) = index::read_body(Path::new(&path)) {
                let _ = index::index_fts(conn, id, &path, &body);
            }
        }
    }
    log_line(conn, "write", row, &path, None)?;
    Ok(UndoOutcome {
        message: format!("Restored the old bytes: {path}"),
        kind: "write".to_string(),
        ok: true,
        no_copy: false,
    })
}

/// Takes back the newest ledger line that has not been undone yet.
/// Returns `None` when there is nothing left to undo.
pub fn undo_last(conn: &mut Connection, data_dir: &Path) -> Result<Option<UndoOutcome>> {
    // The file-row change, its live-count delta, the undo ledger line and the
    // done marker all commit together or roll back together. A half-done undo
    // must not leave the cached live count out of step with `files`.
    let tx = conn.transaction()?;
    let Some(row) = next_candidate(&tx)? else {
        return Ok(None);
    };

    let outcome = match row.kind.as_str() {
        "delete" => undo_delete(&tx, data_dir, &row)?,
        "move" | "rename" => undo_move(&tx, &row)?,
        "write" => undo_write(&tx, data_dir, &row)?,
        other => UndoOutcome {
            message: format!("Nothing to undo for a {other} line."),
            kind: other.to_string(),
            ok: false,
            no_copy: false,
        },
    };

    let done = load_done(&tx)?;
    save_done(&tx, done, row.id)?;
    tx.commit()?;
    Ok(Some(outcome))
}
