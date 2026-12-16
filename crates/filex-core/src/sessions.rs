//! Sessions: events grouped by a 20 minute gap. The timeline's unit.

use crate::db::now;
use crate::SESSION_GAP_SECS;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Session {
    pub id: i64,
    pub start: i64,
    pub end: i64,
    pub project_id: Option<i64>,
    pub label: String,
    pub events: i64,
    pub files: i64,
    /// 1.0 when a real open (foreground watcher) is in the session; 0.5 when
    /// the length is estimated from writes alone.
    pub confidence: f64,
}

struct Row {
    id: i64,
    ts: i64,
    project_id: Option<i64>,
    real_open: bool,
}

/// Rebuilds every session from the event log. Safe to run as often as you like.
pub fn rebuild(conn: &mut Connection, gap: i64) -> Result<usize> {
    let names: HashMap<i64, String> = {
        let mut stmt = conn.prepare("SELECT id, name FROM projects")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()?
    };

    let rows: Vec<Row> = {
        let mut stmt =
            conn.prepare(
                "SELECT id, ts, project_id, kind, source FROM events ORDER BY ts ASC, id ASC",
            )?;
        let rows = stmt.query_map([], |r| {
            let kind: String = r.get(3)?;
            let source: String = r.get(4)?;
            Ok(Row {
                id: r.get(0)?,
                ts: r.get(1)?,
                project_id: r.get(2)?,
                real_open: kind == "open" && (source == "foreground" || source == "recent"),
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let tx = conn.transaction()?;
    tx.execute("DELETE FROM sessions", [])?;
    tx.execute("UPDATE events SET session_id = NULL", [])?;

    let mut count = 0usize;
    let mut group: Vec<&Row> = Vec::new();
    let mut groups: Vec<Vec<&Row>> = Vec::new();
    for row in &rows {
        let new_group = match group.last() {
            Some(last) => {
                row.ts - last.ts > gap || row.project_id != group[0].project_id
            }
            None => true,
        };
        if new_group && !group.is_empty() {
            groups.push(std::mem::take(&mut group));
        }
        group.push(row);
    }
    if !group.is_empty() {
        groups.push(group);
    }

    for group in groups {
        let start = group.first().map(|r| r.ts).unwrap_or_else(now);
        let end = group.last().map(|r| r.ts).unwrap_or(start);
        let project_id = group.first().and_then(|r| r.project_id);
        let label = project_id
            .and_then(|id| names.get(&id).cloned())
            .unwrap_or_else(|| "loose files".to_string());

        // A session with no real open was measured from file writes alone.
        // Its length is an estimate, so it is marked as one (0.5).
        let confidence = if group.iter().any(|row| row.real_open) {
            1.0
        } else {
            0.5
        };
        tx.execute(
            "INSERT INTO sessions(start, end, project_id, label, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![start, end, project_id, label, confidence],
        )?;
        let session_id = tx.last_insert_rowid();
        for row in &group {
            tx.execute(
                "UPDATE events SET session_id = ?1 WHERE id = ?2",
                params![session_id, row.id],
            )?;
        }
        count += 1;
    }

    tx.commit()?;
    Ok(count)
}

/// The timeline, newest first.
pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<Session>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.start, s.end, s.project_id, s.label,
                (SELECT COUNT(*) FROM events e WHERE e.session_id = s.id) AS events,
                (SELECT COUNT(DISTINCT e.file_id) FROM events e WHERE e.session_id = s.id) AS files,
                s.confidence
         FROM sessions s
         ORDER BY s.start DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(Session {
            id: r.get(0)?,
            start: r.get(1)?,
            end: r.get(2)?,
            project_id: r.get(3)?,
            label: r.get(4)?,
            events: r.get(5)?,
            files: r.get(6)?,
            confidence: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// What was open in one session. This is what Resume puts back.
pub fn resume_payload(conn: &Connection, session_id: i64) -> Result<serde_json::Value> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT f.path, f.id FROM events e
         JOIN files f ON f.id = e.file_id
         WHERE e.session_id = ?1 AND f.missing = 0
         ORDER BY f.mtime DESC
         LIMIT 25",
    )?;
    let files = stmt
        .query_map(params![session_id], |r| {
            Ok(serde_json::json!({ "path": r.get::<_, String>(0)?, "id": r.get::<_, i64>(1)? }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let session = conn
        .query_row(
            "SELECT start, end, project_id, label FROM sessions WHERE id = ?1",
            params![session_id],
            |r| {
                Ok(serde_json::json!({
                    "start": r.get::<_, i64>(0)?,
                    "end": r.get::<_, i64>(1)?,
                    "project_id": r.get::<_, Option<i64>>(2)?,
                    "label": r.get::<_, Option<String>>(3)?,
                }))
            },
        )
        .ok();

    Ok(serde_json::json!({ "session": session, "files": files }))
}

pub fn rebuild_default(conn: &mut Connection) -> Result<usize> {
    rebuild(conn, SESSION_GAP_SECS)
}
