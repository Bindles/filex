//! Wake: finds the work that went quiet and asks the person about it.

use crate::{db, QUIET_DAYS};
use anyhow::Result;
use rusqlite::{params, Connection};
use std::path::PathBuf;

const DAY: i64 = 86_400;
const SNOOZE_DAYS: i64 = 30;
const MAX_SNOOZES: i64 = 3;
pub const WEEKLY_CARDS: usize = 5;

#[derive(Debug, Clone)]
pub struct Card {
    pub id: i64,
    pub path: PathBuf,
    pub project: Option<String>,
    pub last_open: i64,
    pub snoozes: i64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Keep,
    Snooze,
    Drop,
}

impl Answer {
    pub fn parse(text: &str) -> Option<Answer> {
        match text.to_ascii_lowercase().as_str() {
            "keep" => Some(Answer::Keep),
            "snooze" => Some(Answer::Snooze),
            "drop" | "letgo" | "let go" => Some(Answer::Drop),
            _ => None,
        }
    }
}

/// Adds quiet work to the queue. Returns how many cards are new.
pub fn enroll(conn: &Connection, ts: i64) -> Result<usize> {
    let cutoff = ts - QUIET_DAYS * DAY;
    let changed = conn.execute(
        "INSERT INTO wake(path, due_at, state, reason)
         SELECT f.path, ?1, 'new', 'quiet'
         FROM files f
         JOIN (SELECT file_id, COUNT(*) AS opens, MAX(ts) AS last_open
               FROM events WHERE kind = 'open' GROUP BY file_id) o ON o.file_id = f.id
         WHERE o.opens >= 2
           AND o.last_open < ?2
           AND f.missing = 0
           AND f.pinned = 0
           AND (f.project_id IS NULL OR f.project_id NOT IN (
                 SELECT f2.project_id FROM events e2
                 JOIN files f2 ON f2.id = e2.file_id
                 WHERE e2.ts >= ?2 AND f2.project_id IS NOT NULL))
           AND f.path NOT IN (SELECT path FROM wake)",
        params![ts, cutoff],
    )?;
    // An app unused for 30 days becomes a card too.
    let apps = crate::apps::enroll_unused(conn, ts)?;
    Ok(changed + apps)
}

/// The cards to show now. Five a week, no more.
pub fn queue(conn: &Connection, limit: usize) -> Result<Vec<Card>> {
    cards_where(conn, "w.state = 'new'", limit)
}

/// The cards to show at `ts`: new cards, plus snoozed ones that are due again.
pub fn due(conn: &Connection, ts: i64, limit: usize) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(
        "SELECT w.id, w.path, p.name, w.snoozes, w.reason,
                COALESCE((SELECT MAX(e.ts) FROM events e
                          JOIN files f ON f.id = e.file_id
                          WHERE f.path = w.path AND e.kind = 'open'),
                         (SELECT a.last_run FROM apps a WHERE 'app:' || a.name = w.path), 0)
         FROM wake w
         LEFT JOIN files f ON f.path = w.path
         LEFT JOIN projects p ON p.id = f.project_id
         WHERE w.state = 'new' OR (w.state = 'snoozed' AND w.due_at <= ?1)
         ORDER BY w.due_at ASC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![ts, limit as i64], card_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Cards kept for Today's Keep band.
pub fn kept(conn: &Connection, limit: usize) -> Result<Vec<Card>> {
    cards_where(conn, "w.state = 'kept'", limit)
}

/// A decided card, for the history under the Wake queue.
#[derive(Debug, Clone)]
pub struct HistoryCard {
    pub id: i64,
    pub path: String,
    pub state: String,
    pub snoozes: i64,
    pub decided_at: Option<i64>,
    pub reason: Option<String>,
}

/// The whole review: this week's cards (five answers a week), the history of
/// past decisions, and how many answers are left this week.
#[derive(Debug, Clone)]
pub struct WakeReview {
    pub cards: Vec<Card>,
    pub history: Vec<HistoryCard>,
    pub answered_this_week: usize,
    pub remaining: usize,
}

/// The cards to review at `ts`. An answer counts for the rolling seven days
/// after it, whether it was Keep, Let go or Snooze. Five answers fill the week;
/// the remaining cards wait for the next one.
pub fn review(conn: &Connection, ts: i64) -> Result<WakeReview> {
    let since = ts - 7 * DAY;
    let answered: i64 = conn.query_row(
        "SELECT COUNT(*) FROM wake WHERE decided_at IS NOT NULL AND decided_at >= ?1",
        params![since],
        |r| r.get(0),
    )?;
    let answered_this_week = answered.max(0) as usize;
    let remaining = WEEKLY_CARDS.saturating_sub(answered_this_week);
    let cards = if remaining > 0 {
        due(conn, ts, remaining)?
    } else {
        Vec::new()
    };
    let past = history(conn, 50)?;
    Ok(WakeReview {
        cards,
        history: past,
        answered_this_week,
        remaining,
    })
}

/// Past decisions, newest first: kept, dropped by hand, dropped by a third snooze.
pub fn history(conn: &Connection, limit: usize) -> Result<Vec<HistoryCard>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, state, snoozes, decided_at, reason FROM wake
         WHERE state NOT IN ('new', 'snoozed')
         ORDER BY COALESCE(decided_at, 0) DESC, id DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(HistoryCard {
            id: r.get(0)?,
            path: r.get(1)?,
            state: r.get(2)?,
            snoozes: r.get(3)?,
            decided_at: r.get(4)?,
            reason: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn card_row(r: &rusqlite::Row) -> rusqlite::Result<Card> {
    Ok(Card {
        id: r.get(0)?,
        path: PathBuf::from(r.get::<_, String>(1)?),
        project: r.get(2)?,
        snoozes: r.get(3)?,
        reason: r.get(4)?,
        last_open: r.get(5)?,
    })
}

fn cards_where(conn: &Connection, condition: &str, limit: usize) -> Result<Vec<Card>> {
    let sql = format!(
        "SELECT w.id, w.path, p.name, w.snoozes, w.reason,
                COALESCE((SELECT MAX(e.ts) FROM events e
                          JOIN files f ON f.id = e.file_id
                          WHERE f.path = w.path AND e.kind = 'open'),
                         (SELECT a.last_run FROM apps a WHERE 'app:' || a.name = w.path), 0)
         FROM wake w
         LEFT JOIN files f ON f.path = w.path
         LEFT JOIN projects p ON p.id = f.project_id
         WHERE {condition}
         ORDER BY w.due_at ASC
         LIMIT ?1"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![limit as i64], card_row)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Stores the answer. A third snooze becomes a Let go.
pub fn answer(conn: &Connection, id: i64, answer: Answer, ts: i64) -> Result<String> {
    let snoozes: i64 = conn.query_row(
        "SELECT snoozes FROM wake WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?;

    let message = match answer {
        Answer::Keep => {
            conn.execute(
                "UPDATE wake SET state = 'kept', decided_at = ?1 WHERE id = ?2",
                params![ts, id],
            )?;
            "kept. It comes back to Today.".to_string()
        }
        Answer::Drop => {
            conn.execute(
                "UPDATE wake SET state = 'dropped', decided_at = ?1 WHERE id = ?2",
                params![ts, id],
            )?;
            "let go. It stays on disk and stays in search.".to_string()
        }
        Answer::Snooze => {
            if snoozes + 1 >= MAX_SNOOZES {
                conn.execute(
                    "UPDATE wake SET state = 'dropped', snoozes = ?1, decided_at = ?2 WHERE id = ?3",
                    params![snoozes + 1, ts, id],
                )?;
                "third snooze. Let go, as agreed.".to_string()
            } else {
                conn.execute(
                    "UPDATE wake SET state = 'snoozed', snoozes = ?1, due_at = ?2, decided_at = ?3 WHERE id = ?4",
                    params![snoozes + 1, ts + SNOOZE_DAYS * DAY, ts, id],
                )?;
                "snoozed for 30 days.".to_string()
            }
        }
    };

    db::set_meta(conn, "last_wake_answer", &ts.to_string())?;
    Ok(message)
}
