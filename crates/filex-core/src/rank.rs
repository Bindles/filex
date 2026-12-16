//! Rank: one number from 0 to 1 decides order. The person never sees it.

use anyhow::Result;
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use std::collections::HashMap;

const HALF_LIFE_DAYS: f64 = 14.0;
const FREQUENCY_CAP: f64 = 10.0;
const DAY: i64 = 86_400;

#[derive(Debug, Clone)]
pub struct Item {
    pub kind: String,
    pub id: i64,
    pub score: f64,
}

pub fn score(recency: f64, frequency: f64, pulse: f64) -> f64 {
    (0.5 * recency + 0.3 * frequency + pulse).clamp(0.0, 1.0)
}

/// Recency: a 14 day half-life.
pub fn recency(days_since: f64) -> f64 {
    2f64.powf(-days_since.max(0.0) / HALF_LIFE_DAYS)
}

/// Frequency: ten opens in a month is "regular use", and more does not count.
pub fn frequency(opens_30d: i64) -> f64 {
    (opens_30d as f64 / FREQUENCY_CAP).clamp(0.0, 1.0)
}

fn upsert(conn: &Connection, kind: &str, id: i64, value: f64, ts: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO rank(target_kind, target_id, score, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(target_kind, target_id)
         DO UPDATE SET score = excluded.score, updated_at = excluded.updated_at",
        params![kind, id, value, ts],
    )?;
    Ok(())
}

/// Rewrites the scores. Run once an hour, and after a scan.
pub fn rescore(conn: &Connection, ts: i64) -> Result<usize> {
    let since_30 = ts - 30 * DAY;
    let alive = ts - 3 * DAY;
    let quiet = ts - 21 * DAY;

    // Where each project stands: last event, and whether it is alive this week.
    let mut project_pulse: HashMap<i64, bool> = HashMap::new();
    let mut project_last: HashMap<i64, i64> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT project_id, MAX(ts) FROM events WHERE project_id IS NOT NULL GROUP BY project_id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (id, last) = row?;
            project_pulse.insert(id, last >= alive);
            project_last.insert(id, last);
        }
    }

    let mut written = 0usize;
    let files: Vec<(i64, Option<i64>, i64, i64, i64)> = {
        let mut stmt = conn.prepare(
            "SELECT f.id, f.project_id, f.pinned,
                    COALESCE(MAX(CASE WHEN e.kind IN ('open','write') THEN e.ts END), f.last_seen) AS last_touch,
                    COALESCE(SUM(CASE WHEN e.kind = 'open' AND e.ts >= ?1 THEN 1 ELSE 0 END), 0) AS opens
             FROM files f LEFT JOIN events e ON e.file_id = f.id
             WHERE f.missing = 0
             GROUP BY f.id",
        )?;
        let rows = stmt.query_map(params![since_30], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (id, project_id, pinned, last_touch, opens) in files {
        let mut value = if pinned == 1 {
            1.0
        } else {
            let days = (ts - last_touch) as f64 / DAY as f64;
            let pulse = match project_id {
                Some(pid) if project_pulse.get(&pid).copied().unwrap_or(false) => 0.2,
                _ => 0.0,
            };
            score(recency(days), frequency(opens), pulse)
        };
        if value > 1.0 {
            value = 1.0;
        }
        upsert(conn, "file", id, value, ts)?;
        written += 1;
    }

    // Keep the copy on the file row in step: search orders through the index
    // files(missing, score DESC, last_seen DESC, id DESC) and reads f.score.
    conn.execute(
        "UPDATE files SET score = COALESCE(
             (SELECT r.score FROM rank r WHERE r.target_kind = 'file' AND r.target_id = files.id), 0)",
        [],
    )?;

    for (project_id, last) in &project_last {
        let best: f64 = conn.query_row(
            "SELECT COALESCE(MAX(score), 0) FROM rank
             WHERE target_kind = 'file' AND target_id IN (SELECT id FROM files WHERE project_id = ?1)",
            params![project_id],
            |r| r.get(0),
        )?;
        let days = (ts - last) as f64 / DAY as f64;
        let pulse = if *last >= alive { 0.2 } else { 0.0 };
        let mut value = score(recency(days), best, pulse);
        if *last >= quiet {
            value = value.max(0.6); // an open session keeps a project up
        }
        value = value.max(best);
        upsert(conn, "project", *project_id, value, ts)?;
        written += 1;
    }

    Ok(written)
}

fn explain_parts(
    pinned: i64,
    last_seen: i64,
    project: Option<String>,
    opens: i64,
    last_change: Option<i64>,
    ts: i64,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if pinned == 1 {
        parts.push("pinned".to_string());
    }
    if opens > 0 {
        parts.push(format!("opened {opens} time{} in 30 days", if opens == 1 { "" } else { "s" }));
    }
    if let Some(changed) = last_change {
        let days = (ts - changed).max(0) / DAY;
        parts.push(match days {
            0 => "changed today".to_string(),
            1 => "changed yesterday".to_string(),
            n => format!("changed {n} days ago"),
        });
    } else if last_seen > 0 {
        let days = (ts - last_seen).max(0) / DAY;
        parts.push(match days {
            0 => "seen today".to_string(),
            1 => "seen yesterday".to_string(),
            n => format!("seen {n} days ago"),
        });
    }
    if let Some(name) = project {
        parts.push(format!("in project {name}"));
    }
    if parts.is_empty() {
        parts.push("in the index".to_string());
    }
    parts.join("; ")
}

/// "Why this is here": one short line from the same inputs as the score.
/// Pinned, opens in the last 30 days, the last change, and the project.
pub fn explain(conn: &Connection, file_id: i64, ts: i64) -> Result<String> {
    let since_30 = ts - 30 * DAY;
    let (pinned, last_seen, project): (i64, i64, Option<String>) = conn.query_row(
        "SELECT f.pinned, f.last_seen, p.name FROM files f
         LEFT JOIN projects p ON p.id = f.project_id WHERE f.id = ?1",
        params![file_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let opens: i64 = conn.query_row(
        "SELECT COUNT(*) FROM events WHERE file_id = ?1 AND kind = 'open' AND ts >= ?2",
        params![file_id, since_30],
        |r| r.get(0),
    )?;
    let last_change: Option<i64> = conn.query_row(
        "SELECT MAX(ts) FROM events WHERE file_id = ?1 AND kind = 'write'",
        params![file_id],
        |r| r.get(0),
    )?;
    Ok(explain_parts(pinned, last_seen, project, opens, last_change, ts))
}

/// The same why lines for one page of hits in a single query. Search calls
/// this once per page instead of three queries per hit.
pub fn explain_many(conn: &Connection, ids: &[i64], ts: i64) -> Result<HashMap<i64, String>> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let since_30 = ts - 30 * DAY;
    let marks = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT f.id, f.pinned, f.last_seen, p.name,
                (SELECT COUNT(*) FROM events e
                 WHERE e.file_id = f.id AND e.kind = 'open' AND e.ts >= ?1),
                (SELECT MAX(e.ts) FROM events e
                 WHERE e.file_id = f.id AND e.kind = 'write')
         FROM files f LEFT JOIN projects p ON p.id = f.project_id
         WHERE f.id IN ({marks})"
    );
    let mut values: Vec<Value> = vec![Value::Integer(since_30)];
    values.extend(ids.iter().map(|id| Value::Integer(*id)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<i64>>(5)?,
        ))
    })?;
    for row in rows {
        let (id, pinned, last_seen, project, opens, last_change) = row?;
        out.insert(
            id,
            explain_parts(pinned, last_seen, project, opens, last_change, ts),
        );
    }
    Ok(out)
}

/// The Continue list: projects, highest first.
pub fn top_projects(conn: &Connection, limit: usize) -> Result<Vec<Item>> {
    let mut stmt = conn.prepare(
        "SELECT r.target_id, r.score FROM rank r
         WHERE r.target_kind = 'project'
         ORDER BY r.score DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(Item {
            kind: "project".into(),
            id: r.get(0)?,
            score: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn top_files(conn: &Connection, limit: usize) -> Result<Vec<Item>> {
    let mut stmt = conn.prepare(
        "SELECT r.target_id, r.score FROM rank r
         JOIN files f ON f.id = r.target_id
         WHERE r.target_kind = 'file' AND f.missing = 0
         ORDER BY r.score DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(Item {
            kind: "file".into(),
            id: r.get(0)?,
            score: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
