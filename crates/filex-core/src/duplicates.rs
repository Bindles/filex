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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateRowKind {
    Head,
    Path,
    More,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateRow {
    pub kind: DuplicateRowKind,
    pub text: String,
}

/// Flatten duplicate groups into display rows. Shared by the app view and
/// the release bench, so the timed load includes the real row formatting.
pub fn view_rows(groups: &[DuplicateGroup], files_per_group: usize) -> Vec<DuplicateRow> {
    let per_group = files_per_group.max(1);
    let mut rows = Vec::new();
    for group in groups {
        let short = &group.hash[..group.hash.len().min(12)];
        rows.push(DuplicateRow {
            kind: DuplicateRowKind::Head,
            text: format!(
                "{} files  \u{b7}  {} bytes  \u{b7}  hash {}...",
                group.total, group.size, short
            ),
        });
        let shown = group.files.len().min(per_group);
        for file in &group.files[..shown] {
            rows.push(DuplicateRow {
                kind: DuplicateRowKind::Path,
                text: file.path.clone(),
            });
        }
        if group.total > shown {
            rows.push(DuplicateRow {
                kind: DuplicateRowKind::More,
                text: format!("and {} more files", group.total - shown),
            });
        }
    }
    rows
}

/// The one definition of a duplicate group, shared by `groups` and `totals`.
const DUP_GROUP: &str = "WHERE missing = 0 AND hash IS NOT NULL AND size > 0\n         GROUP BY hash HAVING n > 1";

/// Groups of two or more live files with the same bytes, largest first.
/// `limit` caps the number of groups; each group lists up to 50 files.
pub fn groups(conn: &Connection, limit: usize) -> Result<Vec<DuplicateGroup>> {
    groups_with(conn, limit, 50)
}

/// Like `groups`, but each group keeps at most `files_per_group` paths.
/// The app asks for 8 paths per group over up to 10,000 groups and draws the
/// flat rows through a virtual list.
pub fn groups_with(
    conn: &Connection,
    limit: usize,
    files_per_group: usize,
) -> Result<Vec<DuplicateGroup>> {
    let per_group = files_per_group.max(1);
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
    // per group. A window number keeps only the newest paths per group so a
    // group with hundreds of copies does not flood the app view.
    let marks = vec!["?"; heads.len()].join(",");
    let sql = format!(
        "SELECT hash, id, path, last_seen FROM (
             SELECT hash, id, path, last_seen,
                    ROW_NUMBER() OVER (
                        PARTITION BY hash ORDER BY last_seen DESC, id DESC
                    ) AS rn
               FROM files
              WHERE missing = 0 AND hash IN ({marks})
         )
         WHERE rn <= {per_group}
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
        if list.len() < per_group {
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
