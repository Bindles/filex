//! Project detection. Markers are the ground truth.

use crate::db;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

/// Folders that never hold a project root we care about.
const SKIP: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "AppData",
    "$Recycle.Bin",
    "System Volume Information",
    "Windows",
    "Program Files",
    "Program Files (x86)",
];

/// The markers that make a folder a project.
pub const MARKERS: &[&str] = &[
    ".git",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "go.mod",
    "requirements.txt",
];

#[derive(Debug, Clone)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub root: PathBuf,
    pub marker: Option<String>,
}

/// Returns the marker that makes this folder a project, if any.
pub fn marker_of(dir: &Path) -> Option<String> {
    for marker in MARKERS {
        if dir.join(marker).exists() {
            return Some((*marker).to_string());
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".sln") || name.ends_with(".code-workspace") {
                return Some(name);
            }
        }
    }
    None
}

/// Walks down from `root` and stops at each project it finds.
pub fn detect(root: &Path, max_depth: usize) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];

    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth {
            continue;
        }
        if let Some(marker) = marker_of(&dir) {
            found.push((dir, marker));
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || SKIP.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                continue;
            }
            stack.push((path, depth + 1));
        }
    }

    found.sort();
    found
}

/// Stores every project found under `root`. Returns how many are new.
pub fn resolve(conn: &Connection, root: &Path, max_depth: usize) -> Result<usize> {
    let mut added = 0;
    let ts = db::now();

    for (dir, marker) in detect(root, max_depth) {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| dir.to_string_lossy().to_string());
        let changed = conn.execute(
            "INSERT INTO projects(name, root, marker, confidence, created_at)
             VALUES (?1, ?2, ?3, 1.0, ?4)
             ON CONFLICT(root) DO UPDATE SET marker = excluded.marker, name = excluded.name",
            params![name, dir.to_string_lossy(), marker, ts],
        )?;
        if changed > 0 {
            added += 1;
        }
    }
    Ok(added)
}

pub fn all(conn: &Connection) -> Result<Vec<Project>> {
    let mut stmt = conn.prepare("SELECT id, name, root, marker FROM projects ORDER BY name")?;
    let rows = stmt.query_map([], |row| {
        Ok(Project {
            id: row.get(0)?,
            name: row.get(1)?,
            root: PathBuf::from(row.get::<_, String>(2)?),
            marker: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The deepest project root that holds this path.
pub fn for_path(conn: &Connection, path: &Path) -> Result<Option<i64>> {
    let target = path.to_string_lossy().to_lowercase();
    let mut best: Option<(usize, i64)> = None;
    for project in all(conn)? {
        let root = project.root.to_string_lossy().to_lowercase();
        if target.starts_with(&root) && best.map(|(len, _)| root.len() > len).unwrap_or(true) {
            best = Some((root.len(), project.id));
        }
    }
    Ok(best.map(|(_, id)| id))
}
