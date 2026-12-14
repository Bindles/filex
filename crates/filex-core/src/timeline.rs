//! Timeline and search: the two ways a person reaches the past.

use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone)]
pub struct Hit {
    pub path: String,
    pub size: i64,
    pub score: f64,
}

/// Turns plain words into a safe FTS5 query: every word, prefix match, any word.
fn fts_query(text: &str) -> Option<String> {
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" OR "))
    }
}

/// Search inside text and in the path. Order comes from Rank, not from the path.
pub fn search(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    let Some(query) = fts_query(text) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(
        "SELECT f.path, f.size, COALESCE(r.score, 0) AS score
         FROM files_fts x
         JOIN files f ON f.id = x.rowid
         LEFT JOIN rank r ON r.target_kind = 'file' AND r.target_id = f.id
         WHERE files_fts MATCH ?1 AND f.missing = 0
         ORDER BY score DESC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![query, limit as i64], |r| {
        Ok(Hit {
            path: r.get(0)?,
            size: r.get(1)?,
            score: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Files seen in the last `days`, newest first.
pub fn recent_files(conn: &Connection, days: i64, limit: usize) -> Result<Vec<String>> {
    let since = crate::db::now() - days * 86_400;
    let mut stmt = conn.prepare(
        "SELECT path FROM files WHERE last_seen >= ?1 AND missing = 0
         ORDER BY last_seen DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![since, limit as i64], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn counts(conn: &Connection) -> Result<(i64, i64, i64, i64)> {
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| r.get(0))?;
    let projects: i64 = conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))?;
    let sessions: i64 = conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
    let events: i64 = conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))?;
    Ok((files, projects, sessions, events))
}
