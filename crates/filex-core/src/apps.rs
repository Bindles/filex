//! Apps: which programs ran, when they last ran, and how often.
//!
//! The foreground watcher writes one row per process. This is a table, not a
//! process: it costs no memory until a row is read. An app unused for 30 days
//! becomes a Wake card, so a tool you stopped opening comes back to you.

use anyhow::Result;
use rusqlite::{params, Connection};

/// A gap of this size starts a new run of the same app.
pub const RUN_GAP_SECS: i64 = 5 * 60;
/// An app unused for this many days becomes a Wake card.
pub const UNUSED_DAYS: i64 = 30;
const DAY: i64 = 86_400;

#[derive(Debug, Clone, PartialEq)]
pub struct AppRun {
    pub name: String,
    pub first_run: i64,
    pub last_run: i64,
    pub runs: i64,
    pub title: Option<String>,
}

/// Records one foreground sighting. Filex itself is not an app to remember.
pub fn record(conn: &Connection, ts: i64, process: &str, title: &str) -> Result<()> {
    let name = process.trim().to_lowercase();
    if name.is_empty() || name == "filex" {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO apps(name, first_run, last_run, runs, title)
         VALUES (?1, ?2, ?2, 1, ?3)
         ON CONFLICT(name) DO UPDATE SET
             runs = apps.runs + CASE WHEN excluded.last_run - apps.last_run >= ?4 THEN 1 ELSE 0 END,
             last_run = excluded.last_run,
             title = excluded.title",
        params![name, ts, title.trim(), RUN_GAP_SECS],
    )?;
    Ok(())
}

/// Every app seen, most recent first.
pub fn list(conn: &Connection, limit: usize) -> Result<Vec<AppRun>> {
    let mut stmt = conn.prepare(
        "SELECT name, first_run, last_run, runs, title FROM apps
         ORDER BY last_run DESC, name ASC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(AppRun {
            name: r.get(0)?,
            first_run: r.get(1)?,
            last_run: r.get(2)?,
            runs: r.get(3)?,
            title: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Apps not seen for `UNUSED_DAYS` days.
pub fn unused(conn: &Connection, ts: i64) -> Result<Vec<AppRun>> {
    let cutoff = ts - UNUSED_DAYS * DAY;
    let mut stmt = conn.prepare(
        "SELECT name, first_run, last_run, runs, title FROM apps
         WHERE last_run < ?1 ORDER BY last_run ASC",
    )?;
    let rows = stmt.query_map(params![cutoff], |r| {
        Ok(AppRun {
            name: r.get(0)?,
            first_run: r.get(1)?,
            last_run: r.get(2)?,
            runs: r.get(3)?,
            title: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Adds one Wake card for each unused app that has no card yet. The card path
/// is `app:<name>`, so the Wake rules and the history work without a new table.
pub fn enroll_unused(conn: &Connection, ts: i64) -> Result<usize> {
    let mut added = 0usize;
    for app in unused(conn, ts)? {
        let path = format!("app:{}", app.name);
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM wake WHERE path = ?1",
            params![path],
            |r| r.get(0),
        )?;
        if exists > 0 {
            continue;
        }
        conn.execute(
            "INSERT INTO wake(path, due_at, state, reason) VALUES (?1, ?2, 'new', 'unused app')",
            params![path, ts],
        )?;
        added += 1;
    }
    Ok(added)
}

