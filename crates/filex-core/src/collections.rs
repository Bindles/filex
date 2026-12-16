//! Collections: a named, live set of files. Never a copy.
//!
//! A collection stores a search query and an optional project. Every time it
//! is opened, the query runs again, so the set follows the files on disk.

use crate::timeline;
use anyhow::{bail, Result};
use rusqlite::{params, Connection};

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub query: String,
    pub project_id: Option<i64>,
    pub created_at: i64,
}

/// Adds a collection, or replaces the query of one with the same name.
pub fn add(
    conn: &Connection,
    name: &str,
    query: &str,
    project_id: Option<i64>,
    ts: i64,
) -> Result<i64> {
    let name = name.trim();
    let query = query.trim();
    if name.is_empty() {
        bail!("a collection needs a name");
    }
    if query.is_empty() {
        bail!("a collection needs a search query");
    }
    conn.execute(
        "INSERT INTO collections(name, query, project_id, created_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(name) DO UPDATE SET query = excluded.query, project_id = excluded.project_id",
        params![name, query, project_id, ts],
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM collections WHERE name = ?1",
        params![name],
        |r| r.get(0),
    )?;
    Ok(id)
}

pub fn list(conn: &Connection) -> Result<Vec<Collection>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, query, project_id, created_at FROM collections
         ORDER BY name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Collection {
            id: r.get(0)?,
            name: r.get(1)?,
            query: r.get(2)?,
            project_id: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn get(conn: &Connection, name_or_id: &str) -> Result<Option<Collection>> {
    let by_id: Option<i64> = name_or_id.parse().ok();
    let mut stmt = conn.prepare(
        "SELECT id, name, query, project_id, created_at FROM collections
         WHERE name = ?1 OR id = ?2 LIMIT 1",
    )?;
    let mut rows = stmt.query(params![name_or_id, by_id])?;
    match rows.next()? {
        Some(r) => Ok(Some(Collection {
            id: r.get(0)?,
            name: r.get(1)?,
            query: r.get(2)?,
            project_id: r.get(3)?,
            created_at: r.get(4)?,
        })),
        None => Ok(None),
    }
}

pub fn remove(conn: &Connection, name: &str) -> Result<bool> {
    let changed = conn.execute("DELETE FROM collections WHERE name = ?1", params![name])?;
    Ok(changed > 0)
}

/// Runs the collection's query now. The set is live: no file list is stored.
pub fn resolve(conn: &Connection, name: &str, limit: usize) -> Result<Vec<timeline::Hit>> {
    let Some(collection) = get(conn, name)? else {
        bail!("no collection named {name}");
    };
    let limit = limit.max(1);
    let project_name: Option<String> = match collection.project_id {
        Some(id) => conn
            .query_row("SELECT name FROM projects WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .ok(),
        None => None,
    };
    // A project filter runs after the search page, so ask for a larger page
    // when a project is set and then cut back to the requested limit.
    let fetch = if project_name.is_some() {
        limit.saturating_mul(10).min(500)
    } else {
        limit
    };
    let page = timeline::search_page(conn, &collection.query, fetch, None)?;
    let hits = page
        .hits
        .into_iter()
        .filter(|hit| match &project_name {
            Some(name) => hit.project.as_deref() == Some(name.as_str()),
            None => true,
        })
        .take(limit)
        .collect();
    Ok(hits)
}
