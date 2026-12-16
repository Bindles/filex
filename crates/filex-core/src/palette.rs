//! The palette: one input, four groups of results.

use crate::timeline;
use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone)]
pub struct FileHit {
    pub id: i64,
    pub path: String,
    pub project: Option<String>,
    pub last_seen: i64,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct ProjectHit {
    pub id: i64,
    pub name: String,
    pub root: String,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct NoteHit {
    pub id: i64,
    pub ts: i64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ActionHit {
    pub label: String,
    pub key: String,
}

#[derive(Debug, Clone, Default)]
pub struct Groups {
    pub files: Vec<FileHit>,
    pub projects: Vec<ProjectHit>,
    pub notes: Vec<NoteHit>,
    pub actions: Vec<ActionHit>,
}

/// Every action the palette offers, with the key the window acts on.
pub const ACTIONS: &[(&str, &str)] = &[
    ("Today", "go:today"),
    ("Timeline", "go:timeline"),
    ("Projects", "go:projects"),
    ("Search", "go:search"),
    ("Rescue", "go:rescue"),
    ("Inbox", "go:inbox"),
    ("Pause", "action:pause"),
    ("Resume last", "action:resume"),
    ("Undo last", "action:undo"),
    ("Add watched folder", "action:add-root"),
    ("Collections", "action:collections"),
    ("Duplicates", "action:duplicates"),
    ("Keys", "action:keys"),
    ("About speed", "action:about"),
    ("Quit", "action:quit"),
];

fn like(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('%');
    for ch in text.chars() {
        if ch == '%' || ch == '_' || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

fn projects(conn: &Connection, pattern: Option<&str>, limit: usize) -> Result<Vec<ProjectHit>> {
    let map = |r: &rusqlite::Row| {
        Ok(ProjectHit {
            id: r.get(0)?,
            name: r.get(1)?,
            root: r.get(2)?,
            score: r.get(3)?,
        })
    };
    match pattern {
        Some(pattern) => {
            let mut stmt = conn.prepare(
                "SELECT p.id, p.name, p.root, COALESCE(r.score, 0) AS score
                 FROM projects p
                 LEFT JOIN rank r ON r.target_kind = 'project' AND r.target_id = p.id
                 WHERE p.name LIKE ?1 ESCAPE '\\' OR p.root LIKE ?1 ESCAPE '\\'
                 ORDER BY score DESC, p.name ASC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, limit as i64], map)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        }
        None => {
            let mut stmt = conn.prepare(
                "SELECT p.id, p.name, p.root, COALESCE(r.score, 0) AS score
                 FROM projects p
                 LEFT JOIN rank r ON r.target_kind = 'project' AND r.target_id = p.id
                 ORDER BY score DESC, p.name ASC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], map)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        }
    }
}

/// Groups for the palette. With no text it shows the actions and the top
/// projects; files and notes need something to search for.
pub fn query(conn: &Connection, text: &str, limit: usize) -> Result<Groups> {
    let text = text.trim();
    let limit = limit.max(1);
    let needle = text.to_lowercase();

    let actions: Vec<ActionHit> = ACTIONS
        .iter()
        .filter(|(label, _)| needle.is_empty() || label.to_lowercase().contains(&needle))
        .map(|(label, key)| ActionHit {
            label: (*label).to_string(),
            key: (*key).to_string(),
        })
        .collect();

    if text.is_empty() {
        return Ok(Groups {
            files: Vec::new(),
            projects: projects(conn, None, limit)?,
            notes: Vec::new(),
            actions,
        });
    }

    let page = timeline::search_page(conn, text, limit, None)?;
    let files = page
        .hits
        .into_iter()
        .map(|hit| FileHit {
            id: hit.id,
            path: hit.path,
            project: hit.project,
            last_seen: hit.last_seen,
            snippet: hit.snippet,
        })
        .collect();

    let pattern = like(text);
    let found_projects = projects(conn, Some(&pattern), limit)?;

    let notes = {
        let mut stmt = conn.prepare(
            "SELECT id, ts, text FROM inbox
             WHERE text LIKE ?1 ESCAPE '\\'
             ORDER BY ts DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, limit as i64], |r| {
            Ok(NoteHit {
                id: r.get(0)?,
                ts: r.get(1)?,
                text: r.get(2)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    Ok(Groups {
        files,
        projects: found_projects,
        notes,
        actions,
    })
}
