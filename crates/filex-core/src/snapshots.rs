//! Snapshots: copies of old bytes, stored once per content.
//!
//! Copies live inside a budget: 2% of the volume, capped at 20 GB. Old copies
//! leave first, oldest first, but a restore point from the last seven days is
//! never pruned. When a copy cannot fit, the ledger gets an honest `no_copy`
//! line.

use crate::db::now;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Files bigger than this get a ledger line and no copy.
const MAX_COPY_BYTES: i64 = 256 * 1024 * 1024;

/// Restore points younger than this are never pruned.
pub const KEEP_RECENT_SECS: i64 = 7 * 86_400;

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub id: i64,
    pub path: String,
    pub ts: i64,
    pub blob_hash: Option<String>,
    pub reason: Option<String>,
}

/// What a restore would change, shown before the copy is written.
#[derive(Debug, Clone)]
pub struct RestorePreview {
    pub snapshot_id: i64,
    pub snapshot_path: String,
    pub saved_bytes: u64,
    pub current_bytes: Option<u64>,
    pub identical: bool,
    pub added_lines: usize,
    pub removed_lines: usize,
    /// False when the files were too big for an exact line diff.
    pub exact: bool,
}

impl RestorePreview {
    /// One plain sentence: what you get back if you restore this snapshot.
    pub fn summary(&self) -> String {
        if self.identical {
            return format!(
                "snapshot {}: {} matches the current file ({} bytes); nothing to restore",
                self.snapshot_id, self.snapshot_path, self.saved_bytes
            );
        }
        match self.current_bytes {
            None => format!(
                "snapshot {}: creates {} ({} bytes, {} lines)",
                self.snapshot_id,
                self.snapshot_path,
                self.saved_bytes,
                self.added_lines
            ),
            Some(current) if self.exact => format!(
                "snapshot {}: {} changes from {} to {} bytes (+{} -{} lines); this is what you get back",
                self.snapshot_id,
                self.snapshot_path,
                current,
                self.saved_bytes,
                self.added_lines,
                self.removed_lines
            ),
            Some(current) => format!(
                "snapshot {}: {} changes from {} to {} bytes (large file, line diff skipped); this is what you get back",
                self.snapshot_id, self.snapshot_path, current, self.saved_bytes
            ),
        }
    }
}

pub fn blob_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("blobs")
}

fn blob_path(data_dir: &Path, hash: &str) -> PathBuf {
    blob_dir(data_dir).join(&hash[0..2]).join(hash)
}

/// A copy that cannot be kept leaves an honest mark: a snapshot row with no
/// blob and one `no_copy` ledger line. Nothing is lost in silence.
fn no_copy(conn: &Connection, file_id: i64, path: &Path, reason: &str) -> Result<()> {
    let path_text = path.to_string_lossy().to_string();
    conn.execute(
        "INSERT INTO snapshots(file_id, path, ts, blob_hash, reason)
         VALUES (?1, ?2, ?3, NULL, 'no copy')",
        params![file_id, &path_text, now()],
    )?;
    crate::index::add_event(
        conn,
        now(),
        "no_copy",
        "scan",
        Some(file_id),
        None,
        &path_text,
        None,
    )?;
    let _ = reason;
    Ok(())
}

/// Keeps a copy of the bytes a file has right now. One copy per content.
/// Returns `None` when the file is too big to copy.
pub fn checkpoint(
    conn: &Connection,
    data_dir: &Path,
    file_id: i64,
    path: &Path,
    size: i64,
    reason: &str,
) -> Result<Option<String>> {
    checkpoint_with_budget(conn, data_dir, file_id, path, size, reason, i64::MAX)
}

/// The same checkpoint, with the disk budget enforced. When a copy cannot fit,
/// old copies leave first (oldest first), except restore points from the last
/// seven days. When it still cannot fit, the ledger keeps the change and says
/// "no copy".
pub fn checkpoint_with_budget(
    conn: &Connection,
    data_dir: &Path,
    file_id: i64,
    path: &Path,
    size: i64,
    reason: &str,
    budget: i64,
) -> Result<Option<String>> {
    if size > MAX_COPY_BYTES {
        no_copy(conn, file_id, path, reason)?;
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => {
            no_copy(conn, file_id, path, reason)?;
            return Ok(None);
        }
    };
    let bytes_len = bytes.len() as i64;
    if bytes_len > budget {
        no_copy(conn, file_id, path, reason)?;
        return Ok(None);
    }
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let hash = format!("{:x}", hasher.finalize());
    let ts = now();

    let known: Option<i64> = conn
        .query_row("SELECT 1 FROM blobs WHERE hash = ?1", params![hash], |r| {
            r.get(0)
        })
        .optional()?;

    if known.is_none() {
        // Make room first: oldest copies go until the new one fits, but keep
        // every restore point from the last seven days.
        let total: i64 = conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM blobs", [], |r| {
            r.get(0)
        })?;
        if total.saturating_add(bytes_len) > budget {
            prune_at(conn, data_dir, budget.saturating_sub(bytes_len).max(0), ts)?;
            let left: i64 =
                conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM blobs", [], |r| r.get(0))?;
            if left.saturating_add(bytes_len) > budget {
                no_copy(conn, file_id, path, reason)?;
                return Ok(None);
            }
        }
        let dest = blob_path(data_dir, &hash);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).context("make blob folder")?;
        }
        std::fs::write(&dest, &bytes).context("write blob")?;
        conn.execute(
            "INSERT INTO blobs(hash, bytes, path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![hash, bytes_len, dest.to_string_lossy(), ts],
        )?;
    }

    conn.execute(
        "INSERT INTO snapshots(file_id, path, ts, blob_hash, reason)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![file_id, path.to_string_lossy(), ts, hash, reason],
    )?;
    Ok(Some(hash))
}

pub fn list(conn: &Connection, file_id: Option<i64>, limit: usize) -> Result<Vec<Snapshot>> {
    let (sql, param): (&str, Option<i64>) = match file_id {
        Some(_) => (
            "SELECT id, path, ts, blob_hash, reason FROM snapshots
             WHERE file_id = ?1 ORDER BY ts DESC LIMIT 100",
            file_id,
        ),
        None => (
            "SELECT id, path, ts, blob_hash, reason FROM snapshots
             ORDER BY ts DESC LIMIT 100",
            None,
        ),
    };
    let mut stmt = conn.prepare(sql)?;
    let map = |row: &rusqlite::Row| {
        Ok(Snapshot {
            id: row.get(0)?,
            path: row.get(1)?,
            ts: row.get(2)?,
            blob_hash: row.get(3)?,
            reason: row.get(4)?,
        })
    };
    let rows = match param {
        Some(id) => stmt.query_map(params![id], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
        None => stmt.query_map([], map)?.collect::<rusqlite::Result<Vec<_>>>()?,
    };
    Ok(rows.into_iter().take(limit).collect())
}

/// Puts a saved copy back on disk. The only write this crate does on purpose.
pub fn restore(conn: &Connection, data_dir: &Path, snapshot_id: i64, dest: &Path) -> Result<u64> {
    let hash: String = conn
        .query_row(
            "SELECT blob_hash FROM snapshots WHERE id = ?1",
            params![snapshot_id],
            |r| r.get(0),
        )
        .context("no such snapshot")?;
    let src = blob_path(data_dir, &hash);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(&src, dest).with_context(|| format!("copy to {}", dest.display()))?;
    Ok(std::fs::metadata(dest)?.len())
}

fn line_changes(old: &str, new: &str) -> (usize, usize, bool) {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    if old_lines.len().saturating_mul(new_lines.len()) > 4_000_000 {
        return (new_lines.len(), old_lines.len(), false);
    }
    let mut previous = vec![0usize; new_lines.len() + 1];
    for old_line in &old_lines {
        let mut current = vec![0usize; new_lines.len() + 1];
        for (index, new_line) in new_lines.iter().enumerate() {
            current[index + 1] = if old_line == new_line {
                previous[index] + 1
            } else {
                current[index].max(previous[index + 1])
            };
        }
        previous = current;
    }
    let common = previous[new_lines.len()];
    (
        new_lines.len().saturating_sub(common),
        old_lines.len().saturating_sub(common),
        true,
    )
}

/// Describes what a restore would change before anything is written.
pub fn preview(
    conn: &Connection,
    data_dir: &Path,
    snapshot_id: i64,
    dest: &Path,
) -> Result<RestorePreview> {
    let (path, blob_hash): (String, Option<String>) = conn
        .query_row(
            "SELECT path, blob_hash FROM snapshots WHERE id = ?1",
            params![snapshot_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .context("no such snapshot")?;
    let hash = blob_hash.context("this snapshot has no copy")?;
    let saved = std::fs::read(blob_path(data_dir, &hash))
        .with_context(|| format!("read saved copy for snapshot {snapshot_id}"))?;
    let current = std::fs::read(dest).ok();
    let identical = current.as_deref() == Some(saved.as_slice());

    let (added_lines, removed_lines, exact) = if identical {
        (0, 0, true)
    } else {
        let old_text = current
            .as_deref()
            .map(String::from_utf8_lossy)
            .unwrap_or_default();
        let new_text = String::from_utf8_lossy(&saved);
        line_changes(&old_text, &new_text)
    };

    Ok(RestorePreview {
        snapshot_id,
        snapshot_path: path,
        saved_bytes: saved.len() as u64,
        current_bytes: current.map(|bytes| bytes.len() as u64),
        identical,
        added_lines,
        removed_lines,
        exact,
    })
}

/// Drops the oldest copies until the total fits the budget, protecting every
/// restore point from the last seven days.
pub fn prune(conn: &Connection, data_dir: &Path, budget: i64) -> Result<u64> {
    prune_at(conn, data_dir, budget, now())
}

/// The same prune with an explicit clock, for the nightly job and for tests.
pub fn prune_at(conn: &Connection, data_dir: &Path, budget: i64, ts: i64) -> Result<u64> {
    let mut total: i64 = conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM blobs", [], |r| {
        r.get(0)
    })?;
    if total <= budget {
        return Ok(0);
    }

    let cutoff = ts.saturating_sub(KEEP_RECENT_SECS);
    let protected: HashSet<String> = {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT blob_hash FROM snapshots
             WHERE blob_hash IS NOT NULL AND ts >= ?1",
        )?;
        let rows = stmt.query_map(params![cutoff], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<HashSet<_>>>()?
    };

    let mut stmt = conn.prepare(
        "SELECT hash, bytes FROM blobs ORDER BY created_at ASC, hash",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut freed = 0u64;
    for (hash, bytes) in rows {
        if total <= budget {
            break;
        }
        if protected.contains(&hash) {
            continue;
        }
        let path = blob_path(data_dir, &hash);
        let _ = std::fs::remove_file(path);
        conn.execute("DELETE FROM blobs WHERE hash = ?1", params![hash])?;
        conn.execute(
            "UPDATE snapshots SET blob_hash = NULL, reason = 'no copy' WHERE blob_hash = ?1",
            params![hash],
        )?;
        total -= bytes;
        freed += bytes as u64;
    }
    Ok(freed)
}
