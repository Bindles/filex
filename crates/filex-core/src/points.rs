//! Pause points: the room you were in when you stopped.
//!
//! Pause writes one row: the project, the files that were open, and one line
//! of intent. Resume reads it back, or the last session when no point exists.

use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone)]
pub struct Point {
    pub id: i64,
    pub ts: i64,
    pub session_id: Option<i64>,
    pub project_id: Option<i64>,
    pub project: Option<String>,
    pub label: String,
    pub note: Option<String>,
    pub files: Vec<String>,
}

fn parse(
    id: i64,
    ts: i64,
    session_id: Option<i64>,
    project_id: Option<i64>,
    payload: &str,
) -> Point {
    let value: serde_json::Value = serde_json::from_str(payload).unwrap_or_default();

    let mut files = Vec::new();
    if let Some(list) = value["files"].as_array() {
        for item in list {
            if let Some(path) = item.as_str() {
                files.push(path.to_string());
            } else if let Some(path) = item["path"].as_str() {
                files.push(path.to_string());
            }
        }
    }

    let session_label = value["session"]["label"].as_str().map(str::to_string);
    let label = value["label"]
        .as_str()
        .map(str::to_string)
        .or(session_label)
        .unwrap_or_else(|| "loose files".to_string());
    let project = value["project"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            if project_id.is_some() && label != "loose files" {
                Some(label.clone())
            } else {
                None
            }
        });
    let note = value["note"].as_str().map(str::to_string);

    Point {
        id,
        ts,
        session_id,
        project_id,
        project,
        label,
        note,
        files,
    }
}

/// Saves this moment: the latest session's project and open files, plus one
/// line of intent. Sessions are rebuilt first so a pause never saves a stale one.
pub fn pause(conn: &mut Connection, ts: i64, intent: Option<&str>) -> Result<Point> {
    crate::sessions::rebuild_default(conn)?;
    let last = crate::sessions::recent(conn, 1)?.into_iter().next();

    let mut project: Option<String> = None;
    let mut label = "loose files".to_string();
    let mut files: Vec<String> = Vec::new();
    let mut session_id: Option<i64> = None;
    let mut project_id: Option<i64> = None;

    if let Some(session) = last {
        session_id = Some(session.id);
        project_id = session.project_id;
        label = session.label.clone();
        if let Some(pid) = session.project_id {
            project = conn
                .query_row("SELECT name FROM projects WHERE id = ?1", params![pid], |r| {
                    r.get::<_, String>(0)
                })
                .ok();
        }
        let payload = crate::sessions::resume_payload(conn, session.id)?;
        if let Some(list) = payload["files"].as_array() {
            for item in list {
                if let Some(path) = item["path"].as_str() {
                    files.push(path.to_string());
                }
            }
        }
    }

    let note = intent.map(str::trim).filter(|text| !text.is_empty());
    let payload = serde_json::json!({
        "project": project,
        "label": label,
        "note": note,
        "files": files,
    });
    conn.execute(
        "INSERT INTO resume_points(ts, session_id, project_id, payload) VALUES (?1, ?2, ?3, ?4)",
        params![ts, session_id, project_id, payload.to_string()],
    )?;
    let id = conn.last_insert_rowid();

    Ok(Point {
        id,
        ts,
        session_id,
        project_id,
        project,
        label,
        note: note.map(str::to_string),
        files,
    })
}

/// Saved moments, newest first.
pub fn list(conn: &Connection, limit: usize) -> Result<Vec<Point>> {
    let mut stmt = conn.prepare(
        "SELECT id, ts, session_id, project_id, payload FROM resume_points
         ORDER BY ts DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |row| {
        let id: i64 = row.get(0)?;
        let ts: i64 = row.get(1)?;
        let session_id: Option<i64> = row.get(2)?;
        let project_id: Option<i64> = row.get(3)?;
        let payload: String = row.get(4)?;
        Ok(parse(id, ts, session_id, project_id, &payload))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn last(conn: &Connection) -> Result<Option<Point>> {
    Ok(list(conn, 1)?.into_iter().next())
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Point>> {
    let mut stmt = conn.prepare(
        "SELECT id, ts, session_id, project_id, payload FROM resume_points WHERE id = ?1",
    )?;
    let mut rows = stmt.query(params![id])?;
    match rows.next()? {
        Some(row) => {
            let id: i64 = row.get(0)?;
            let ts: i64 = row.get(1)?;
            let session_id: Option<i64> = row.get(2)?;
            let project_id: Option<i64> = row.get(3)?;
            let payload: String = row.get(4)?;
            Ok(Some(parse(id, ts, session_id, project_id, &payload)))
        }
        None => Ok(None),
    }
}
