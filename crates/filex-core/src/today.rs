//! Today: three bands (Continue, Alive, Changed today) and the next Wake cards.

use crate::{apps, projects, wake};
use anyhow::Result;
use rusqlite::{params, Connection};
use std::collections::HashSet;

const DAY: i64 = 86_400;
const CONTINUE_CARDS: usize = 6;
const ALIVE_DAYS: i64 = 3;
const CHANGED_LIMIT: usize = 20;

#[derive(Debug, Clone)]
pub struct TodayFile {
    pub path: String,
    pub project: Option<String>,
    pub kind: String,
    pub ts: i64,
}

#[derive(Debug, Clone)]
pub struct Today {
    pub continue_cards: Vec<projects::ProjectCard>,
    pub alive: Vec<projects::ProjectCard>,
    pub changed_today: Vec<TodayFile>,
    pub wake: Vec<wake::Card>,
    /// The small apps seen most recently (W14). A table, not a process.
    pub apps: Vec<apps::AppRun>,
}

/// Reads what Today shows in one pass: the top six projects to continue, the
/// other projects alive in the last three days, files changed in the last day,
/// and the next Wake cards (the weekly cap still applies).
pub fn snapshot(conn: &Connection, ts: i64) -> Result<Today> {
    let cards = projects::cards(conn)?;
    let continue_cards: Vec<projects::ProjectCard> =
        cards.iter().take(CONTINUE_CARDS).cloned().collect();
    let taken: HashSet<i64> = continue_cards.iter().map(|card| card.id).collect();
    let alive_cutoff = ts - ALIVE_DAYS * DAY;
    let alive: Vec<projects::ProjectCard> = cards
        .into_iter()
        .filter(|card| card.last_alive >= alive_cutoff && !taken.contains(&card.id))
        .collect();

    let changed_today: Vec<TodayFile> = {
        let since = ts - DAY;
        // events_seen holds rows in (ts DESC, path ASC) order, so the newest
        // row for a path comes first and the scan stops after 20 paths. The
        // old GROUP BY read every event in the last day and built a temp tree.
        let mut stmt = conn.prepare(
            "SELECT e.path, p.name, e.kind, e.ts
             FROM events e INDEXED BY events_seen
             LEFT JOIN files f ON f.path = e.path
             LEFT JOIN projects p ON p.id = COALESCE(e.project_id, f.project_id)
             WHERE e.ts >= ?1
               AND e.path IS NOT NULL
               AND e.kind IN ('write', 'create', 'move', 'rename', 'delete', 'missing')
             ORDER BY e.ts DESC, e.path ASC",
        )?;
        let mut rows = stmt.query(params![since])?;
        let mut seen = HashSet::new();
        let mut list = Vec::new();
        while list.len() < CHANGED_LIMIT {
            let Some(row) = rows.next()? else {
                break;
            };
            let path: String = row.get(0)?;
            if !seen.insert(path.clone()) {
                continue;
            }
            list.push(TodayFile {
                path,
                project: row.get(1)?,
                kind: row.get(2)?,
                ts: row.get(3)?,
            });
        }
        list
    };

    let wake = wake::review(conn, ts)?.cards;
    let recent_apps = apps::list(conn, 6)?;

    Ok(Today {
        continue_cards,
        alive,
        changed_today,
        wake,
        apps: recent_apps,
    })
}
