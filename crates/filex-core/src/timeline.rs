//! Timeline and search: the two ways a person reaches the past.

use anyhow::Result;
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use std::collections::HashMap;

/// Markers around the matched words in a snippet.
pub const SNIPPET_OPEN: &str = "<mark>";
pub const SNIPPET_CLOSE: &str = "</mark>";

#[derive(Debug, Clone)]
pub struct Hit {
    pub id: i64,
    pub path: String,
    pub size: i64,
    pub score: f64,
    pub project: Option<String>,
    pub last_seen: i64,
    pub snippet: String,
    /// One short line: why this result is here (same inputs as the score).
    pub why: String,
}

/// Where the last page stopped: the keyset cursor on (score, last_seen, id).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchCursor {
    pub score: f64,
    pub last_seen: i64,
    pub id: i64,
}

#[derive(Debug, Clone)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    pub next: Option<SearchCursor>,
}

/// Turns plain words into a safe FTS5 query: every word, prefix match, any word.
fn fts_query(text: &str) -> Option<String> {
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" OR "))
    }
}

/// One page of results. Order is Rank, then recency, then id. Page two starts
/// after the last row of page one; no OFFSET is ever used.
pub fn search_page(
    conn: &Connection,
    text: &str,
    limit: usize,
    after: Option<&SearchCursor>,
) -> Result<SearchPage> {
    let Some(query) = fts_query(text) else {
        return Ok(SearchPage {
            hits: Vec::new(),
            next: None,
        });
    };
    let limit = limit.max(1) as i64;

    // Drive from the ordered index files_ranked(missing, score DESC,
    // last_seen DESC, id DESC) and test FTS5 membership per row. The planner
    // materialises the matches once, then walks the index in order and stops
    // at 50 hits. The old shape (scan every FTS match, probe files and rank,
    // sort them) read and sorted tens of thousands of rows per query.
    let sql = if after.is_some() {
        "SELECT f.id, f.score, f.last_seen
         FROM files f INDEXED BY files_ranked
         WHERE f.missing = 0
           AND (f.score < ?2
                OR (f.score = ?2
                    AND (f.last_seen < ?3 OR (f.last_seen = ?3 AND f.id < ?4))))
           AND f.id IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?1)
         ORDER BY f.score DESC, f.last_seen DESC, f.id DESC
         LIMIT ?5"
    } else {
        "SELECT f.id, f.score, f.last_seen
         FROM files f INDEXED BY files_ranked
         WHERE f.missing = 0
           AND f.id IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?1)
         ORDER BY f.score DESC, f.last_seen DESC, f.id DESC
         LIMIT ?2"
    };

    let mut values: Vec<Value> = vec![Value::Text(query.clone())];
    if let Some(cursor) = after {
        values.push(Value::Real(cursor.score));
        values.push(Value::Integer(cursor.last_seen));
        values.push(Value::Integer(cursor.id));
        values.push(Value::Integer(limit));
    } else {
        values.push(Value::Integer(limit));
    }

    // A fresh prepare is faster here than prepare_cached: rusqlite's cached
    // statement path measured slower on this FTS5 join (qtime probe, 16 Dec).
    let mut stmt = conn.prepare(sql)?;
    let order = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut hits = Vec::with_capacity(order.len());
    if !order.is_empty() {
        let now = crate::db::now();
        let since_30 = now - 30 * 86_400;
        let tokens: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|t| !t.is_empty())
            .map(|t| t.to_lowercase())
            .collect();
        let mut details = page_details(conn, &order, since_30)?;
        for (id, score, _) in order {
            let Some(row) = details.remove(&id) else {
                continue;
            };
            let why = crate::rank::explain_parts(
                row.pinned,
                row.last_seen,
                row.project.clone(),
                row.opens,
                row.last_change,
                now,
            );
            let snippet = make_snippet(row.body.as_deref().unwrap_or(""), &row.path, &tokens);
            hits.push(Hit {
                id,
                path: row.path,
                size: row.size,
                score,
                project: row.project,
                last_seen: row.last_seen,
                snippet,
                why,
            });
        }
    }

    let next = if hits.len() as i64 == limit {
        hits.last().map(|hit| SearchCursor {
            score: hit.score,
            last_seen: hit.last_seen,
            id: hit.id,
        })
    } else {
        None
    };

    Ok(SearchPage { hits, next })
}

/// The fields search needs for one page of hits, read in one query.
struct PageRow {
    path: String,
    size: i64,
    project: Option<String>,
    pinned: i64,
    last_seen: i64,
    body: Option<String>,
    opens: i64,
    last_change: Option<i64>,
}

/// Read path, project, body and why-line inputs for all hits on one page.
/// Search runs this one query per page; before it, search ran one detail
/// query and one body query per hit, and one why query per page.
fn page_details(
    conn: &Connection,
    order: &[(i64, f64, i64)],
    since_30: i64,
) -> Result<HashMap<i64, PageRow>> {
    let marks = vec!["?"; order.len()].join(",");
    let sql = format!(
        "SELECT f.id, f.path, f.size, p.name, f.pinned, f.last_seen,
                (SELECT body FROM files_fts WHERE rowid = f.id),
                (SELECT COUNT(*) FROM events e
                 WHERE e.file_id = f.id AND e.kind = 'open' AND e.ts >= ?1),
                (SELECT MAX(e.ts) FROM events e
                 WHERE e.file_id = f.id AND e.kind = 'write')
         FROM files f LEFT JOIN projects p ON p.id = f.project_id
         WHERE f.id IN ({marks})"
    );
    let mut values: Vec<Value> = vec![Value::Integer(since_30)];
    values.extend(order.iter().map(|(id, _, _)| Value::Integer(*id)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            PageRow {
                path: r.get(1)?,
                size: r.get(2)?,
                project: r.get(3)?,
                pinned: r.get(4)?,
                last_seen: r.get(5)?,
                body: r.get(6)?,
                opens: r.get(7)?,
                last_change: r.get(8)?,
            },
        ))
    })?;
    let mut out = HashMap::with_capacity(order.len());
    for row in rows {
        let (id, row) = row?;
        out.insert(id, row);
    }
    Ok(out)
}

/// Search inside text and in the path. Order comes from Rank, not from the path.
pub fn search(conn: &Connection, text: &str, limit: usize) -> Result<Vec<Hit>> {
    Ok(search_page(conn, text, limit, None)?.hits)
}

/// One short line around the first matched word, with the match wrapped in the
/// markers. The body is tried first, then the path. No match gives an empty
/// snippet.
fn make_snippet(body: &str, path: &str, tokens: &[String]) -> String {
    fn around(text: &str, tokens: &[String]) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let lower = text.to_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for token in tokens {
            if token.is_empty() {
                continue;
            }
            if let Some(at) = lower.find(token.as_str()) {
                let end = at + token.len();
                if best.map(|(b, _)| at < b).unwrap_or(true) {
                    best = Some((at, end));
                }
            }
        }
        let (at, end) = best?;
        // Offsets from the lower copy can differ for a few non-ASCII letters.
        // Fall back to the exact bytes when they do not line up.
        let (at, end) = if text.is_char_boundary(at) && text.is_char_boundary(end) {
            (at, end)
        } else {
            return None;
        };
        let start = text[..at]
            .char_indices()
            .rev()
            .nth(40)
            .map(|(ix, _)| ix)
            .unwrap_or(0);
        let tail = &text[end..];
        let stop = tail
            .char_indices()
            .nth(60)
            .map(|(ix, _)| end + ix)
            .unwrap_or(text.len());
        let mut out = String::new();
        if start > 0 {
            out.push_str("...");
        }
        out.push_str(text[start..at].trim_start());
        out.push_str(SNIPPET_OPEN);
        out.push_str(&text[at..end]);
        out.push_str(SNIPPET_CLOSE);
        out.push_str(text[end..stop].trim_end());
        if stop < text.len() {
            out.push_str("...");
        }
        Some(out.replace('\n', " ").replace('\r', " "))
    }
    around(body, tokens)
        .or_else(|| around(path, tokens))
        .unwrap_or_default()
}

/// One line of the Timeline: an event, with the project and session it sits in.
#[derive(Debug, Clone)]
pub struct EventRow {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub path: Option<String>,
    pub from_path: Option<String>,
    pub project_id: Option<i64>,
    pub project: Option<String>,
    pub writer: Option<String>,
    pub session_id: Option<i64>,
    pub session_label: Option<String>,
    pub session_start: Option<i64>,
    pub session_end: Option<i64>,
}

/// Where the last page of the Timeline stopped: the keyset cursor on (ts, id).
#[derive(Debug, Clone, PartialEq)]
pub struct EventCursor {
    pub ts: i64,
    pub id: i64,
}

#[derive(Debug, Clone)]
pub struct EventPage {
    pub rows: Vec<EventRow>,
    pub next: Option<EventCursor>,
}

/// One page of events, newest first. The page starts after the cursor, so no
/// row is read twice and none is skipped, and no OFFSET is ever used.
pub fn events_page(
    conn: &Connection,
    limit: usize,
    after: Option<&EventCursor>,
) -> Result<EventPage> {
    let limit = limit.max(1) as i64;
    let columns = "SELECT e.id, e.ts, e.kind, e.path, e.from_path, e.project_id, p.name, e.writer,
                           e.session_id, s.label, s.start, s.end
                    FROM events e
                    LEFT JOIN projects p ON p.id = e.project_id
                    LEFT JOIN sessions s ON s.id = e.session_id";
    let map = |r: &rusqlite::Row| {
        Ok(EventRow {
            id: r.get(0)?,
            ts: r.get(1)?,
            kind: r.get(2)?,
            path: r.get(3)?,
            from_path: r.get(4)?,
            project_id: r.get(5)?,
            project: r.get(6)?,
            writer: r.get(7)?,
            session_id: r.get(8)?,
            session_label: r.get(9)?,
            session_start: r.get(10)?,
            session_end: r.get(11)?,
        })
    };

    let rows = match after {
        Some(cursor) => {
            let sql = format!(
                "{columns}
                 WHERE e.ts < ?1 OR (e.ts = ?1 AND e.id < ?2)
                 ORDER BY e.ts DESC, e.id DESC LIMIT ?3"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mapped = stmt.query_map(params![cursor.ts, cursor.id, limit], map)?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        }
        None => {
            let sql = format!(
                "{columns}
                 ORDER BY e.ts DESC, e.id DESC LIMIT ?1"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mapped = stmt.query_map(params![limit], map)?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        }
    };

    let next = if rows.len() as i64 == limit {
        rows.last().map(|row| EventCursor {
            ts: row.ts,
            id: row.id,
        })
    } else {
        None
    };
    Ok(EventPage { rows, next })
}

/// Files seen in the last `days`, newest first.
pub fn recent_files(conn: &Connection, days: i64, limit: usize) -> Result<Vec<String>> {
    let since = crate::db::now() - days * 86_400;
    let mut stmt = conn.prepare(
        "SELECT path FROM files WHERE last_seen >= ?1 AND missing = 0
         ORDER BY last_seen DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![since, limit as i64], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn counts(conn: &Connection) -> Result<(i64, i64, i64, i64)> {
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| r.get(0))?;
    let projects: i64 = conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))?;
    let sessions: i64 = conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
    let events: i64 = conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))?;
    Ok((files, projects, sessions, events))
}
