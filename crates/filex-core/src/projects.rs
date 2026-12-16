//! Project detection. Markers are the ground truth.

use crate::db;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::collections::HashSet;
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

// -------------------------------------------------------------- the Project screen ---

/// One card on the Projects screen.
#[derive(Debug, Clone)]
pub struct ProjectCard {
    pub id: i64,
    pub name: String,
    pub root: String,
    pub marker: Option<String>,
    pub last_alive: i64,
    pub files: usize,
    pub sessions: usize,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct ProjectFile {
    pub id: i64,
    pub path: String,
    pub last_seen: i64,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct ProjectSession {
    pub id: i64,
    pub start: i64,
    pub end: i64,
    pub label: String,
    pub events: i64,
    /// 1.0 with a real open, 0.5 when estimated from writes alone.
    pub confidence: f64,
}

/// Files written by one tool, with its share and the label's confidence.
#[derive(Debug, Clone)]
pub struct WriterGroup {
    pub writer: String,
    pub files: usize,
    pub share: f64,
    pub confidence: f64,
}

/// Everything the Project screen shows for one project.
#[derive(Debug, Clone)]
pub struct ProjectView {
    pub card: ProjectCard,
    pub files: Vec<ProjectFile>,
    pub sessions: Vec<ProjectSession>,
    pub continue_files: Vec<String>,
    pub notes: Vec<String>,
    /// Files grouped by their latest writer, largest group first.
    pub writers: Vec<WriterGroup>,
    /// Set when one tool wrote more than half of the project's files.
    pub majority_writer: Option<WriterGroup>,
}

/// The one card order: score, then the latest event, then the name.
fn sort_cards(cards: &mut [ProjectCard]) {
    cards.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.last_alive.cmp(&a.last_alive))
            .then(a.name.cmp(&b.name))
    });
}

/// Every project, ranked: score, then the latest event, then the name.
pub fn cards(conn: &Connection) -> Result<Vec<ProjectCard>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.root, p.marker,
                COALESCE((SELECT MAX(e.ts) FROM events e WHERE e.project_id = p.id), p.created_at),
                (SELECT COUNT(*) FROM files f WHERE f.project_id = p.id AND f.missing = 0),
                (SELECT COUNT(*) FROM sessions s WHERE s.project_id = p.id),
                COALESCE((SELECT r.score FROM rank r
                          WHERE r.target_kind = 'project' AND r.target_id = p.id), 0)
         FROM projects p",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ProjectCard {
            id: row.get(0)?,
            name: row.get(1)?,
            root: row.get(2)?,
            marker: row.get(3)?,
            last_alive: row.get(4)?,
            files: row.get::<_, i64>(5)? as usize,
            sessions: row.get::<_, i64>(6)? as usize,
            score: row.get(7)?,
        })
    })?;
    let mut cards = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    sort_cards(&mut cards);
    Ok(cards)
}

/// The Today bands in one pass: the top `continue_limit` projects, up to
/// `alive_limit` more whose latest event is at or after `alive_cutoff`, and
/// how many alive projects do not fit in the band. File and session counts
/// are read only for the cards shown, so hidden projects do not read them.
/// The project list still reads each project's last-alive and score.
pub fn today_cards(
    conn: &Connection,
    continue_limit: usize,
    alive_cutoff: i64,
    alive_limit: usize,
) -> Result<(Vec<ProjectCard>, Vec<ProjectCard>, usize)> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.root, p.marker,
                COALESCE((SELECT MAX(e.ts) FROM events e WHERE e.project_id = p.id), p.created_at),
                COALESCE((SELECT r.score FROM rank r
                          WHERE r.target_kind = 'project' AND r.target_id = p.id), 0)
         FROM projects p",
    )?;
    let mut cards: Vec<ProjectCard> = stmt
        .query_map([], |row| {
            Ok(ProjectCard {
                id: row.get(0)?,
                name: row.get(1)?,
                root: row.get(2)?,
                marker: row.get(3)?,
                last_alive: row.get(4)?,
                files: 0,
                sessions: 0,
                score: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    sort_cards(&mut cards);
    let mut continue_cards: Vec<ProjectCard> = cards.iter().take(continue_limit).cloned().collect();
    let taken: HashSet<i64> = continue_cards.iter().map(|card| card.id).collect();
    let mut alive: Vec<ProjectCard> = Vec::new();
    let mut alive_more = 0usize;
    for card in cards
        .into_iter()
        .filter(|card| card.last_alive >= alive_cutoff && !taken.contains(&card.id))
    {
        if alive.len() < alive_limit {
            alive.push(card);
        } else {
            alive_more += 1;
        }
    }
    let mut files_stmt =
        conn.prepare("SELECT COUNT(*) FROM files WHERE project_id = ?1 AND missing = 0")?;
    let mut sessions_stmt =
        conn.prepare("SELECT COUNT(*) FROM sessions WHERE project_id = ?1")?;
    for card in continue_cards.iter_mut().chain(alive.iter_mut()) {
        card.files = files_stmt.query_row([card.id], |r| r.get::<_, i64>(0))? as usize;
        card.sessions = sessions_stmt.query_row([card.id], |r| r.get::<_, i64>(0))? as usize;
    }
    Ok((continue_cards, alive, alive_more))
}

/// One project: its files, sessions, the last 3 files to continue, and its notes.
pub fn view(conn: &Connection, project_id: i64) -> Result<Option<ProjectView>> {
    let Some(card) = cards(conn)?.into_iter().find(|card| card.id == project_id) else {
        return Ok(None);
    };

    let files: Vec<ProjectFile> = {
        let mut stmt = conn.prepare(
            "SELECT f.id, f.path, f.last_seen, COALESCE(r.score, 0) AS score
             FROM files f
             LEFT JOIN rank r ON r.target_kind = 'file' AND r.target_id = f.id
             WHERE f.project_id = ?1 AND f.missing = 0
             ORDER BY score DESC, f.last_seen DESC, f.id DESC
             LIMIT 50",
        )?;
        let rows = stmt.query_map(params![project_id], |r| {
            Ok(ProjectFile {
                id: r.get(0)?,
                path: r.get(1)?,
                last_seen: r.get(2)?,
                score: r.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let sessions: Vec<ProjectSession> = {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.start, s.end, s.label,
                    (SELECT COUNT(*) FROM events e WHERE e.session_id = s.id),
                    s.confidence
             FROM sessions s
             WHERE s.project_id = ?1
             ORDER BY s.start DESC
             LIMIT 20",
        )?;
        let rows = stmt.query_map(params![project_id], |r| {
            Ok(ProjectSession {
                id: r.get(0)?,
                start: r.get(1)?,
                end: r.get(2)?,
                label: r.get(3)?,
                events: r.get(4)?,
                confidence: r.get(5)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let continue_files: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT e.path FROM events e
             JOIN files f ON f.path = e.path
             WHERE f.project_id = ?1 AND f.missing = 0 AND e.path IS NOT NULL
             GROUP BY e.path
             ORDER BY MAX(e.ts) DESC, MAX(e.id) DESC
             LIMIT 3",
        )?;
        let rows = stmt.query_map(params![project_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let notes: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT text FROM inbox WHERE project_id = ?1
             ORDER BY ts DESC, id DESC LIMIT 12",
        )?;
        let rows = stmt.query_map(params![project_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    // Group files by their latest writer. One tool over half the files is the
    // project's majority writer; the label carries its confidence.
    let writers: Vec<WriterGroup> = {
        let mut stmt = conn.prepare(
            "SELECT writer, COUNT(*) AS n FROM (
                 SELECT f.id,
                        (SELECT e.writer FROM events e
                         WHERE e.file_id = f.id AND e.writer IS NOT NULL
                         ORDER BY e.ts DESC, e.id DESC LIMIT 1) AS writer
                 FROM files f WHERE f.project_id = ?1 AND f.missing = 0
             ) WHERE writer IS NOT NULL
             GROUP BY writer ORDER BY n DESC, writer ASC",
        )?;
        let total = card.files.max(1) as f64;
        let rows = stmt.query_map(params![project_id], |r| {
            let writer: String = r.get(0)?;
            let count: i64 = r.get(1)?;
            Ok(WriterGroup {
                confidence: crate::writer::confidence(&writer),
                writer,
                files: count as usize,
                share: count as f64 / total,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let majority_writer = writers
        .iter()
        .find(|group| group.share > 0.5)
        .cloned();

    Ok(Some(ProjectView {
        card,
        files,
        sessions,
        continue_files,
        notes,
        writers,
        majority_writer,
    }))
}
