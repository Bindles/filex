//! Snapshots: copies of old bytes, stored once per content.

use crate::db::now;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Files bigger than this get a ledger line and no copy.
const MAX_COPY_BYTES: i64 = 256 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub id: i64,
    pub path: String,
    pub ts: i64,
    pub blob_hash: Option<String>,
    pub reason: Option<String>,
}

pub fn blob_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("blobs")
}

fn blob_path(data_dir: &Path, hash: &str) -> PathBuf {
    blob_dir(data_dir).join(&hash[0..2]).join(hash)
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
    if size > MAX_COPY_BYTES {
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let hash = format!("{:x}", hasher.finalize());

    let known: Option<i64> = conn
        .query_row("SELECT 1 FROM blobs WHERE hash = ?1", params![hash], |r| {
            r.get(0)
        })
        .optional()?;

    if known.is_none() {
        let dest = blob_path(data_dir, &hash);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).context("make blob folder")?;
        }
        std::fs::write(&dest, &bytes).context("write blob")?;
        conn.execute(
            "INSERT INTO blobs(hash, bytes, path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![hash, bytes.len() as i64, dest.to_string_lossy(), now()],
        )?;
    }

    conn.execute(
        "INSERT INTO snapshots(file_id, path, ts, blob_hash, reason)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![file_id, path.to_string_lossy(), now(), hash, reason],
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

/// Drops the oldest copies until the total fits the budget.
pub fn prune(conn: &Connection, data_dir: &Path, budget: i64) -> Result<u64> {
    let mut total: i64 = conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM blobs", [], |r| {
        r.get(0)
    })?;
    if total <= budget {
        return Ok(0);
    }

    let mut stmt =
        conn.prepare("SELECT hash, bytes FROM blobs ORDER BY created_at ASC, hash")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut freed = 0u64;
    for (hash, bytes) in rows {
        if total <= budget {
            break;
        }
        let path = blob_path(data_dir, &hash);
        let _ = std::fs::remove_file(path);
        conn.execute("DELETE FROM blobs WHERE hash = ?1", params![hash])?;
        conn.execute(
            "UPDATE snapshots SET blob_hash = NULL WHERE blob_hash = ?1",
            params![hash],
        )?;
        total -= bytes;
        freed += bytes as u64;
    }
    Ok(freed)
}
