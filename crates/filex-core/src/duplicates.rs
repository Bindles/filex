//! Duplicates: files with the same content hash. Shown, never merged.
//!
//! The scan stores a SHA-256 hash for every file up to 64 MB. This module
//! groups live files by that hash. Nothing is deleted, moved or merged here.

use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone, PartialEq)]
pub struct DupFile {
    pub id: i64,
    pub path: String,
    pub last_seen: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DuplicateGroup {
    pub hash: String,
    pub size: i64,
    pub files: Vec<DupFile>,
}

/// Groups of two or more live files with the same bytes, largest first.
/// `limit` caps the number of groups; each group lists up to 50 files.
pub fn groups(conn: &Connection, limit: usize) -> Result<Vec<DuplicateGroup>> {
    let mut stmt = conn.prepare(
        "SELECT hash, size, COUNT(*) AS n FROM files
         WHERE missing = 0 AND hash IS NOT NULL AND size > 0
         GROUP BY hash HAVING n > 1
         ORDER BY size DESC, n DESC, hash ASC
         LIMIT ?1",
    )?;
    let heads = stmt
        .query_map(params![limit.max(1) as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut out = Vec::with_capacity(heads.len());
    let mut files_stmt = conn.prepare(
        "SELECT id, path, last_seen FROM files
         WHERE hash = ?1 AND missing = 0
         ORDER BY last_seen DESC, id DESC LIMIT 50",
    )?;
    for (hash, size) in heads {
        let files = files_stmt
            .query_map(params![hash], |r| {
                Ok(DupFile {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    last_seen: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out.push(DuplicateGroup { hash, size, files });
    }
    Ok(out)
}

/// How many groups and files the duplicate view would show in total.
pub fn totals(conn: &Connection) -> Result<(usize, usize)> {
    let groups: i64 = conn.query_row(
        "SELECT COUNT(*) FROM (
             SELECT hash FROM files WHERE missing = 0 AND hash IS NOT NULL AND size > 0
             GROUP BY hash HAVING COUNT(*) > 1)",
        [],
        |r| r.get(0),
    )?;
    let files: i64 = conn.query_row(
        "SELECT COALESCE(SUM(n), 0) FROM (
             SELECT COUNT(*) AS n FROM files WHERE missing = 0 AND hash IS NOT NULL AND size > 0
             GROUP BY hash HAVING n > 1)",
        [],
        |r| r.get(0),
    )?;
    Ok((groups as usize, files as usize))
}
