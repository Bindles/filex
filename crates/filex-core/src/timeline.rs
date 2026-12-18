//! Timeline and search: the two ways a person reaches the past.

use anyhow::Result;
use rusqlite::types::Value;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};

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

/// Splits plain words into lowercase search tokens: the same split for the
/// FTS5 query and for the fast ASCII walk.
fn query_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// Turns tokens into a safe FTS5 query: every word, prefix match, any word.
fn fts_query(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|t| format!("\"{}\"*", t))
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// How many ranked files one walk reads per batch, and how far it reads before
/// it hands the query to the match-list path. A dense word stops at 50 hits far
/// below the cap; a rare word has few FTS matches and takes the match-list path.
const WALK_BATCH: i64 = 256;
const WALK_CAP: usize = 2048;
/// Match sets up to this size are sorted directly: FTS5 gives their rowids and
/// a primary-key join sorts at most 8,192 rows. Larger sets use the walk, or
/// the exact FTS5 query when the walk is not allowed (non-ASCII/underscore).
const MATCH_LIMIT: usize = 8192;
/// Match sets at least this large try a walk of `files_ranked` in page order
/// and a hash lookup per row, instead of sorting every match by primary key.
/// This is the medium set: dense enough that 50 hits are found in a few
/// thousand ranked rows, and too large for a direct sort to be cheap.
const MATCH_WALK_MIN: usize = 512;
const MATCH_WALK_CAP: usize = 16_384;

/// Shared order and keyset clause for the ranked paths. The `?` placeholders in
/// `AFTER_ROW` bind score twice, last_seen twice and id once.
const RANK_ORDER: &str = "ORDER BY f.score DESC, f.last_seen DESC, f.id DESC";
const AFTER_ROW: &str =
    "AND (f.score < ? OR (f.score = ? AND (f.last_seen < ? OR (f.last_seen = ? AND f.id < ?))))";

fn ranked_values(query: Option<&str>, after: Option<&SearchCursor>, limit: i64) -> Vec<Value> {
    let mut values = Vec::new();
    if let Some(query) = query {
        values.push(Value::Text(query.to_string()));
    }
    if let Some(cursor) = after {
        values.push(Value::Real(cursor.score));
        values.push(Value::Real(cursor.score));
        values.push(Value::Integer(cursor.last_seen));
        values.push(Value::Integer(cursor.last_seen));
        values.push(Value::Integer(cursor.id));
    }
    values.push(Value::Integer(limit));
    values
}

/// True when `text` has a token that starts with any ASCII query token. None
/// when `text` has a non-ASCII byte: unicode61 folds case and removes
/// diacritics, so the caller asks FTS5 through `probe_matches` instead.
fn ascii_token_prefix(text: &str, tokens: &[String]) -> Option<bool> {
    if !text.is_ascii() {
        return None;
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let word = &bytes[start..i];
        for token in tokens {
            let t = token.as_bytes();
            if word.len() >= t.len() && word[..t.len()].eq_ignore_ascii_case(t) {
                return Some(true);
            }
        }
    }
    Some(false)
}

/// Whether one ASCII row matches the query tokens. None means FTS5 must decide.
/// A file with no FTS row has no text and cannot match.
fn row_matches(path: Option<&str>, body: Option<&str>, tokens: &[String]) -> Option<bool> {
    for text in [path, body].into_iter().flatten() {
        match ascii_token_prefix(text, tokens) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => return None,
        }
    }
    Some(false)
}

/// Ask SQLite's own FTS5 tokenizer about rows that hold non-ASCII text: put
/// just those rows into a small temporary FTS5 table and run the real query
/// over it. Returns the ids that match; the main index is never scanned.
fn probe_matches(
    conn: &Connection,
    query: &str,
    rows: &[(i64, Option<&str>, Option<&str>)],
) -> Result<HashSet<i64>> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS temp.fx_search_probe
             USING fts5(path, body, tokenize='unicode61');
         DELETE FROM temp.fx_search_probe;",
    )?;
    {
        let mut insert = conn.prepare(
            "INSERT INTO temp.fx_search_probe(rowid, path, body) VALUES (?1, ?2, ?3)",
        )?;
        for (id, path, body) in rows {
            insert.execute(params![id, path.unwrap_or(""), body.unwrap_or("")])?;
        }
    }
    let matched: HashSet<i64> = {
        let mut stmt =
            conn.prepare("SELECT rowid FROM temp.fx_search_probe WHERE fx_search_probe MATCH ?1")?;
        let found = stmt
            .query_map(params![query], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<HashSet<_>>>()?;
        found
    };
    conn.execute("DELETE FROM temp.fx_search_probe", [])?;
    Ok(matched)
}

/// Bounded fast path: walks files_ranked in order, reads a batch of rows with
/// their stored path and body, and stops at the limit or the walk cap. ASCII
/// rows are tested in Rust; rows with non-ASCII text are tested by FTS5 through
/// `probe_matches`, so the rule stays SQLite's. With `probe_all` (non-ASCII or
/// underscore query tokens) every row goes through the probe. Returns None when
/// the limit is not reached within WALK_CAP candidates.
fn walk_ranked(
    conn: &Connection,
    query: &str,
    tokens: &[String],
    limit: i64,
    after: Option<&SearchCursor>,
    probe_all: bool,
) -> Result<Option<Vec<(i64, f64, i64)>>> {
    let mut order: Vec<(i64, f64, i64)> = Vec::with_capacity(limit as usize);
    let mut cursor = after.cloned();
    let mut scanned = 0usize;
    while scanned < WALK_CAP {
        let sql = format!(
            "SELECT f.id, f.score, f.last_seen, files_fts.path, files_fts.body
             FROM files f INDEXED BY files_ranked
             LEFT JOIN files_fts ON files_fts.rowid = f.id
             WHERE f.missing = 0 {after}
             {order_by} LIMIT ?",
            after = if cursor.is_some() { AFTER_ROW } else { "" },
            order_by = RANK_ORDER,
        );
        let values = ranked_values(None, cursor.as_ref(), WALK_BATCH);
        let rows: Vec<(i64, f64, i64, Option<String>, Option<String>)> = {
            let mut stmt = conn.prepare(&sql)?;
            let mapped = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let fetched = rows.len();
        if fetched == 0 {
            return Ok(Some(order));
        }
        let mut decisions: Vec<Option<bool>> = Vec::with_capacity(fetched);
        let mut pending: Vec<(usize, i64)> = Vec::new();
        for (ix, (id, _, _, path, body)) in rows.iter().enumerate() {
            if probe_all {
                decisions.push(None);
                pending.push((ix, *id));
                continue;
            }
            match row_matches(path.as_deref(), body.as_deref(), tokens) {
                Some(matched) => decisions.push(Some(matched)),
                None => {
                    decisions.push(None);
                    pending.push((ix, *id));
                }
            }
        }
        if !pending.is_empty() {
            let probe_rows: Vec<(i64, Option<&str>, Option<&str>)> = pending
                .iter()
                .map(|(ix, id)| {
                    let (_, _, _, path, body) = &rows[*ix];
                    (*id, path.as_deref(), body.as_deref())
                })
                .collect();
            let matched = probe_matches(conn, query, &probe_rows)?;
            for (ix, id) in pending {
                decisions[ix] = Some(matched.contains(&id));
            }
        }
        for ((id, score, last_seen, _, _), decision) in rows.into_iter().zip(decisions) {
            scanned += 1;
            if decision == Some(true) {
                order.push((id, score, last_seen));
                if order.len() as i64 == limit {
                    return Ok(Some(order));
                }
            }
            cursor = Some(SearchCursor { score, last_seen, id });
        }
        if fetched < WALK_BATCH as usize {
            // The index ended inside this batch, so this page is complete.
            return Ok(Some(order));
        }
    }
    Ok(None)
}

/// Walks `files_ranked` in page order and keeps the rows whose id is in the
/// match set, until the limit or the end of the index. Returns None when
/// `cap` ranked rows are read without reaching the limit, so the caller falls
/// back to the id-set join. The worst case stays near the join's own cost.
///
/// This is one streaming query over the covering index, not a batch loop:
/// SQLite seeks once, walks the index in order and stops when the row cursor
/// is dropped after the limit is reached. A medium match set (`flint_cloud`)
/// needs about 12,000 index rows to find 50 hits; one statement removes the
/// repeated prepare, seek and collect cost of the earlier 512-row batches.
fn walk_match_ids(
    conn: &Connection,
    ids: &HashSet<i64>,
    limit: i64,
    after: Option<&SearchCursor>,
    cap: usize,
) -> Result<Option<Vec<(i64, f64, i64)>>> {
    let mut order: Vec<(i64, f64, i64)> = Vec::with_capacity(limit as usize);
    let sql = format!(
        "SELECT f.id, f.score, f.last_seen
         FROM files f INDEXED BY files_ranked
         WHERE f.missing = 0 {after}
         {order_by}",
        after = if after.is_some() { AFTER_ROW } else { "" },
        order_by = RANK_ORDER,
    );
    let mut values: Vec<Value> = Vec::new();
    if let Some(cursor) = after {
        values.push(Value::Real(cursor.score));
        values.push(Value::Real(cursor.score));
        values.push(Value::Integer(cursor.last_seen));
        values.push(Value::Integer(cursor.last_seen));
        values.push(Value::Integer(cursor.id));
    }
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(values.iter()))?;
    let mut scanned = 0usize;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let score: f64 = row.get(1)?;
        let last_seen: i64 = row.get(2)?;
        scanned += 1;
        if ids.contains(&id) {
            order.push((id, score, last_seen));
            if order.len() as i64 == limit {
                return Ok(Some(order));
            }
        }
        if scanned >= cap {
            return Ok(None);
        }
    }
    Ok(Some(order))
}

/// Small and medium match sets: read up to MATCH_LIMIT + 1 match rowids from
/// FTS5. If there are more, return None so the caller uses the bounded walk or
/// the exact ranked FTS query. A medium set walks `files_ranked` in page order
/// when the expected number of rows is inside the cap. Otherwise (or when that
/// walk hits its cap) the ids join to their file rows by primary key and sort
/// just those rows by rank, recency and id. Used for non-ASCII or underscore
/// query tokens, and when the plain ASCII walk hits its own cap.
fn match_list_order(
    conn: &Connection,
    query: &str,
    limit: i64,
    after: Option<&SearchCursor>,
) -> Result<Option<Vec<(i64, f64, i64)>>> {
    match_list_order_with_cap(conn, query, limit, after, MATCH_WALK_CAP)
}

fn match_list_order_with_cap(
    conn: &Connection,
    query: &str,
    limit: i64,
    after: Option<&SearchCursor>,
    walk_cap: usize,
) -> Result<Option<Vec<(i64, f64, i64)>>> {
    let ids: Vec<i64> = {
        let mut stmt =
            conn.prepare("SELECT rowid FROM files_fts WHERE files_fts MATCH ?1 LIMIT ?2")?;
        let rows = stmt.query_map(params![query, (MATCH_LIMIT + 1) as i64], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    if ids.len() > MATCH_LIMIT {
        return Ok(None);
    }
    if ids.is_empty() {
        return Ok(Some(Vec::new()));
    }
    if ids.len() >= MATCH_WALK_MIN {
        // Expected ranked rows to reach the limit: limit * files / matches.
        // The largest file id is a cheap upper bound for the file count, so
        // a sparse set declines the walk instead of wasting its cap.
        let max_id: i64 = conn.query_row("SELECT COALESCE(MAX(id), 0) FROM files", [], |r| r.get(0))?;
        let expected = (limit as i128) * (max_id as i128) / (ids.len() as i128);
        if expected <= (walk_cap as i128) * 4 / 5 {
            let set: HashSet<i64> = ids.iter().copied().collect();
            if let Some(order) = walk_match_ids(conn, &set, limit, after, walk_cap)? {
                return Ok(Some(order));
            }
        }
    }
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS fx_match_ids(id INTEGER PRIMARY KEY);
         DELETE FROM temp.fx_match_ids;",
    )?;
    {
        let mut insert = conn.prepare("INSERT INTO temp.fx_match_ids(id) VALUES (?1)")?;
        for id in &ids {
            insert.execute(params![id])?;
        }
    }
    let sql = format!(
        "SELECT f.id, f.score, f.last_seen
         FROM temp.fx_match_ids CROSS JOIN files f ON f.id = temp.fx_match_ids.id
         WHERE f.missing = 0 {after}
         {order_by} LIMIT ?",
        after = if after.is_some() { AFTER_ROW } else { "" },
        order_by = RANK_ORDER,
    );
    let values = ranked_values(None, after, limit);
    let order = {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, f64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    conn.execute("DELETE FROM temp.fx_match_ids", [])?;
    Ok(Some(order))
}

/// The exact FTS5 query: materialise the matches, then walk files_ranked in
/// order and stop at the limit. Used only when the match set is larger than
/// MATCH_LIMIT and the walk does not apply (dense non-ASCII or underscore
/// query tokens), or when a capped walk still leaves fewer than the limit.
fn fts_ranked_order(
    conn: &Connection,
    query: &str,
    limit: i64,
    after: Option<&SearchCursor>,
) -> Result<Vec<(i64, f64, i64)>> {
    let sql = format!(
        "SELECT f.id, f.score, f.last_seen
         FROM files f INDEXED BY files_ranked
         WHERE f.id IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?)
           AND f.missing = 0 {after}
         {order_by} LIMIT ?",
        after = if after.is_some() { AFTER_ROW } else { "" },
        order_by = RANK_ORDER,
    );
    let values = ranked_values(Some(query), after, limit);
    // A fresh prepare is faster here than prepare_cached: rusqlite's cached
    // statement path measured slower on this FTS5 join (qtime probe, 16 Dec).
    let mut stmt = conn.prepare(&sql)?;
    let order = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(order)
}

/// One page of results. Order is Rank, then recency, then id. Page two starts
/// after the last row of page one; no OFFSET is ever used.
pub fn search_page(
    conn: &Connection,
    text: &str,
    limit: usize,
    after: Option<&SearchCursor>,
) -> Result<SearchPage> {
    let tokens = query_tokens(text);
    if tokens.is_empty() {
        return Ok(SearchPage {
            hits: Vec::new(),
            next: None,
        });
    }
    let limit = limit.max(1) as i64;
    let query = fts_query(&tokens);
    let ascii_query = tokens
        .iter()
        .all(|t| t.bytes().all(|b| b.is_ascii_alphanumeric()));

    // Four bounded ways to get the page's ranked ids, cheapest first:
    // 1. plain ASCII tokens: walk files_ranked and test stored text in Rust
    //    (FTS5 probe only for non-ASCII rows); stops at 50 hits.
    // 2. non-ASCII/underscore tokens, or a walk that hit its cap: if FTS5 has
    //    at most MATCH_LIMIT matches, sort them directly by primary-key join.
    // 3. a dense non-ASCII/underscore query (more than MATCH_LIMIT matches):
    //    walk ranked rows and let the probe decide every row.
    // 4. otherwise: the exact ranked FTS5 query.
    let walked = if ascii_query {
        walk_ranked(conn, &query, &tokens, limit, after, false)?
    } else {
        None
    };
    let order = if let Some(order) = walked {
        order
    } else {
        match match_list_order(conn, &query, limit, after)? {
            Some(order) => order,
            None => {
                let probed = if ascii_query {
                    None
                } else {
                    walk_ranked(conn, &query, &tokens, limit, after, true)?
                };
                match probed {
                    Some(order) => order,
                    None => fts_ranked_order(conn, &query, limit, after)?,
                }
            }
        }
    };

    let mut hits = Vec::with_capacity(order.len());
    if !order.is_empty() {
        let now = crate::db::now();
        let since_30 = now - 30 * 86_400;
        let tokens = tokens.as_slice();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    /// `files` rows with descending scores; ids in `first_match..=last_match`
    /// hold the phrase `foo_bar`, the rest do not.
    fn ranked_fixture(files: i64, first_match: i64, last_match: i64) -> Connection {
        let conn = db::open_memory().unwrap();
        conn.execute_batch("BEGIN").unwrap();
        for id in 1..=files {
            let path = format!("C:/w/f{id}.md");
            let body = if (first_match..=last_match).contains(&id) {
                "foo_bar here"
            } else {
                "plain words"
            };
            conn.execute(
                "INSERT INTO files(id, path, size, mtime, ext, first_seen, last_seen, missing, score)
                 VALUES (?1, ?2, 0, 0, 'md', 100, ?3, 0, ?4)",
                params![id, path, 1000 + id, 2000.0 - id as f64],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO files_fts(rowid, path, body) VALUES (?1, ?2, ?3)",
                params![id, path, body],
            )
            .unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
        conn
    }

    #[test]
    fn a_match_walk_stops_at_its_cap_and_finds_the_page_when_it_fits() {
        let conn = ranked_fixture(200, 96, 195);
        let ids: HashSet<i64> = (96..=195).collect();
        // The top 95 rows do not match, so 100 ranked rows hold only 5 hits.
        let stop = walk_match_ids(&conn, &ids, 20, None, 100).unwrap();
        assert!(stop.is_none(), "the walk must stop at its cap");
        // A cap past the last needed hit returns the page in rank order.
        let done = walk_match_ids(&conn, &ids, 20, None, 200).unwrap().unwrap();
        let got: Vec<i64> = done.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(got, (96..116).collect::<Vec<_>>());
    }

    #[test]
    fn a_medium_match_list_walks_or_falls_back_with_the_same_order() {
        let conn = ranked_fixture(200, 96, 195);
        let query = "\"foo_bar\"*";
        // Expected rows for 20 hits: 20 * 200 / 100 = 40, under 80% of 100,
        // so the walk runs, sees only 5 hits in its 100 rows, and hands the
        // page to the id-set join. Both paths must return the same order.
        let got = match_list_order_with_cap(&conn, query, 20, None, 100)
            .unwrap()
            .unwrap();
        let ids: Vec<i64> = got.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids, (96..116).collect::<Vec<_>>());
        let cursor = SearchCursor {
            score: got[19].1,
            last_seen: got[19].2,
            id: got[19].0,
        };
        let second = match_list_order_with_cap(&conn, query, 20, Some(&cursor), 100)
            .unwrap()
            .unwrap();
        let ids2: Vec<i64> = second.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids2, (116..136).collect::<Vec<_>>());
        // A cap that covers the whole index keeps the walk: same first page.
        let walked = match_list_order_with_cap(&conn, query, 20, None, 300)
            .unwrap()
            .unwrap();
        let ids3: Vec<i64> = walked.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids3, ids);
    }
}
