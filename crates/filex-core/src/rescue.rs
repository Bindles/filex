//! Rescue: what went missing, what has no copy, and the cards still waiting.
//!
//! The five cards here are the same cards Today shows. When a card is left
//! unanswered, its default answer is Let go: the card stays on disk and in
//! search, and it stops asking.

use crate::wake;
use anyhow::Result;
use rusqlite::Connection;

#[derive(Debug, Clone)]
pub struct MissingFile {
    pub path: String,
    pub project: Option<String>,
    pub last_seen: i64,
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct NoCopy {
    pub path: String,
    pub ts: i64,
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct RescueReport {
    pub missing: Vec<MissingFile>,
    pub no_copy: Vec<NoCopy>,
    pub next_cards: Vec<wake::Card>,
}

/// Everything the Rescue screen shows: files marked missing, ledger lines
/// that say `no copy`, and the next five Wake cards. The default answer for
/// an unanswered card is Let go.
pub fn report(conn: &Connection, ts: i64) -> Result<RescueReport> {
    let missing: Vec<MissingFile> = {
        let mut stmt = conn.prepare(
            "SELECT f.path, p.name, f.last_seen,
                    COALESCE(
                        (SELECT e.kind FROM events e WHERE e.file_id = f.id
                         ORDER BY e.ts DESC, e.id DESC LIMIT 1),
                        (SELECT e.kind FROM events e WHERE e.path = f.path
                         ORDER BY e.ts DESC, e.id DESC LIMIT 1),
                        'missing'
                    ) AS kind
             FROM files f
             LEFT JOIN projects p ON p.id = f.project_id
             WHERE f.missing = 1
             ORDER BY f.last_seen DESC, f.id DESC
             LIMIT 200",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MissingFile {
                path: row.get(0)?,
                project: row.get(1)?,
                last_seen: row.get(2)?,
                kind: row.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let no_copy: Vec<NoCopy> = {
        let mut stmt = conn.prepare(
            "SELECT COALESCE(path, ''), ts, kind FROM events
             WHERE kind = 'no_copy'
             ORDER BY ts DESC, id DESC
             LIMIT 50",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(NoCopy {
                path: row.get(0)?,
                ts: row.get(1)?,
                kind: row.get(2)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let next_cards = wake::review(conn, ts)?.cards;

    Ok(RescueReport {
        missing,
        no_copy,
        next_cards,
    })
}
