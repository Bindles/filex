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
    /// All live files in the group; `files` can hold fewer (50 most recent).
    pub total: usize,
    pub files: Vec<DupFile>,
}

/// The one definition of a duplicate group, shared by `groups` and `totals`.
const DUP_GROUP: &str = "WHERE missing = 0 AND hash IS NOT NULL AND size > 0\n         GROUP BY hash HAVING n > 1";

/// Groups of two or more live files with the same bytes, largest first.
/// `limit` caps the number of groups; each group lists up to 50 files.
pub fn groups(conn: &Connection, limit: usize) -> Result<Vec<DuplicateGroup>> {
    let sql = format!(
        "SELECT hash, size, COUNT(*) AS n FROM files {DUP_GROUP}
         ORDER BY size DESC, n DESC, hash ASC
         LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let heads = stmt
        .query_map(params![limit.max(1) as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    if heads.is_empty() {
        return Ok(Vec::new());
    }
    // One query reads the files for all groups on the page, not one query
    // per group. Each group keeps its 50 most recent files.
    let marks = vec!["?"; heads.len()].join(",");
    let sql = format!(
        "SELECT hash, id, path, last_seen FROM files
         WHERE missing = 0 AND hash IN ({marks})
         ORDER BY hash, last_seen DESC, id DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        rusqlite::params_from_iter(heads.iter().map(|(hash, _, _)| hash)),
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                DupFile {
                    id: r.get(1)?,
                    path: r.get(2)?,
                    last_seen: r.get(3)?,
                },
            ))
        },
    )?;
    let mut by_hash: std::collections::HashMap<String, Vec<DupFile>> = std::collections::HashMap::new();
    for row in rows {
        let (hash, file) = row?;
        let list = by_hash.entry(hash).or_default();
        if list.len() < 50 {
            list.push(file);
        }
    }
    let mut out = Vec::with_capacity(heads.len());
    for (hash, size, total) in heads {
        let files = by_hash.remove(&hash).unwrap_or_default();
        out.push(DuplicateGroup {
            hash,
            size,
            total: total as usize,
            files,
        });
    }
    Ok(out)
}

/// How many groups and files the duplicate view would show in total.
pub fn totals(conn: &Connection) -> Result<(usize, usize)> {
    let sql = format!("SELECT COUNT(*), COALESCE(SUM(n), 0) FROM (SELECT COUNT(*) AS n FROM files {DUP_GROUP})");
    let (groups, files): (i64, i64) = conn.query_row(&sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok((groups as usize, files as usize))
}
