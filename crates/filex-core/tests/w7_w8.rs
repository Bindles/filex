//! W7 and W8 tests: the Timeline event feed, the Project screen data, Inbox
//! notes in the index, the full Wake review rules, and the watcher status.

use filex_core::{db, inbox, projects, rank, timeline, wake, watch};
use rusqlite::{params, Connection};
use std::collections::HashSet;

const DAY: i64 = 86_400;

fn insert_file(conn: &Connection, path: &str, project_id: Option<i64>, last_seen: i64) -> i64 {
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, project_id)
         VALUES (?1, ?2, 1, ?3, ?3, ?3, ?4)",
        params![path, path, last_seen, project_id],
    )
    .unwrap();
    conn.last_insert_rowid()
}

fn insert_event(
    conn: &Connection,
    ts: i64,
    kind: &str,
    file_id: Option<i64>,
    project_id: Option<i64>,
    path: &str,
    session_id: Option<i64>,
) -> i64 {
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, project_id, path, session_id)
         VALUES (?1, ?2, 'test', ?3, ?4, ?5, ?6)",
        params![ts, kind, file_id, project_id, path, session_id],
    )
    .unwrap();
    if let Some(project_id) = project_id {
        conn.execute(
            "UPDATE projects SET last_alive = MAX(COALESCE(last_alive, ?1), ?1) WHERE id = ?2",
            params![ts, project_id],
        )
        .unwrap();
    }
    conn.last_insert_rowid()
}

#[test]
fn timeline_pages_cover_every_event_once() {
    let conn = db::open_memory().unwrap();
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'api', 'C:/api', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sessions(id, start, end, project_id, label) VALUES (1, 1000, 5000, 1, 'api')",
        [],
    )
    .unwrap();

    let total = 2500i64;
    let tx = conn.unchecked_transaction().unwrap();
    for n in 0..total {
        // Some events share a timestamp, so the id tiebreak is exercised.
        let ts = 1_000_000 + n / 3;
        tx.execute(
            "INSERT INTO events(ts, kind, source, project_id, path, session_id, writer)
             VALUES (?1, 'write', 'test', 1, ?2, 1, 'vscode')",
            params![ts, format!("C:/api/f{n}.rs")],
        )
        .unwrap();
    }
    tx.commit().unwrap();

    let mut after: Option<timeline::EventCursor> = None;
    let mut seen: HashSet<i64> = HashSet::new();
    let mut last: Option<(i64, i64)> = None;
    let mut pages = 0;
    loop {
        let page = timeline::events_page(&conn, 100, after.as_ref()).unwrap();
        if page.rows.is_empty() {
            assert!(page.next.is_none());
            break;
        }
        for row in &page.rows {
            assert!(seen.insert(row.id), "event {} came twice", row.id);
            if let Some((ts, id)) = last {
                assert!(
                    (row.ts, row.id) < (ts, id),
                    "rows must be newest first: ({}, {}) after ({ts}, {id})",
                    row.ts,
                    row.id
                );
            }
            last = Some((row.ts, row.id));
            assert_eq!(row.project.as_deref(), Some("api"));
            assert_eq!(row.session_label.as_deref(), Some("api"));
            assert_eq!(row.session_end, Some(5000));
            assert_eq!(row.writer.as_deref(), Some("vscode"));
        }
        pages += 1;
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen.len() as i64, total, "every event appears once");
    assert_eq!(pages, 25, "2500 rows in pages of 100");

    let one = timeline::events_page(&conn, 10_000, None).unwrap();
    assert_eq!(one.rows.len() as i64, total);
    assert!(one.next.is_none(), "a short page has no next cursor");
}

#[test]
fn project_cards_and_view_show_files_sessions_continue_and_notes() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let conn = db::open_memory().unwrap();
    conn.execute(
        "INSERT INTO projects(id, name, root, marker, created_at) VALUES (1, 'api', 'C:/api', '.git', 100)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO projects(id, name, root, marker, created_at) VALUES (2, 'web', 'C:/web', 'package.json', 200)",
        [],
    )
    .unwrap();

    let f1 = insert_file(&conn, "C:/api/a.rs", Some(1), 500);
    let f2 = insert_file(&conn, "C:/api/b.rs", Some(1), 600);
    let f3 = insert_file(&conn, "C:/api/c.rs", Some(1), 700);
    let f4 = insert_file(&conn, "C:/api/d.rs", Some(1), 800);
    insert_file(&conn, "C:/web/x.ts", Some(2), 900);

    // Newest touches: b, then c, then a, then d. Continue must take the last 3.
    insert_event(
        &conn,
        1000,
        "write",
        Some(f4),
        Some(1),
        "C:/api/d.rs",
        Some(10),
    );
    insert_event(
        &conn,
        1100,
        "write",
        Some(f1),
        Some(1),
        "C:/api/a.rs",
        Some(10),
    );
    insert_event(
        &conn,
        1200,
        "write",
        Some(f3),
        Some(1),
        "C:/api/c.rs",
        Some(10),
    );
    insert_event(
        &conn,
        1300,
        "write",
        Some(f2),
        Some(1),
        "C:/api/b.rs",
        Some(10),
    );

    conn.execute(
        "INSERT INTO sessions(id, start, end, project_id, label) VALUES (10, 1000, 1300, 1, 'api')",
        [],
    )
    .unwrap();
    let ts = db::now();
    inbox::capture(&conn, &data, "wire the resume button", Some(1)).unwrap();
    inbox::capture(&conn, &data, "loose thought", None).unwrap();

    rank::rescore(&conn, ts + DAY).unwrap();

    let cards = projects::cards(&conn).unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0].id, 1, "the alive project ranks first");
    assert_eq!(cards[0].files, 4);
    assert_eq!(cards[0].sessions, 1);
    assert!(
        cards[0].last_alive >= 1300,
        "an inbox note also counts as project activity"
    );

    let view = projects::view(&conn, 1).unwrap().expect("project 1 exists");
    assert_eq!(view.card.name, "api");
    assert_eq!(view.files.len(), 4);
    assert_eq!(view.sessions.len(), 1);
    assert_eq!(view.sessions[0].events, 4);
    assert_eq!(
        view.continue_files,
        vec![
            "C:/api/b.rs".to_string(),
            "C:/api/c.rs".to_string(),
            "C:/api/a.rs".to_string()
        ]
    );
    assert_eq!(view.notes, vec!["wire the resume button".to_string()]);
    assert!(projects::view(&conn, 999).unwrap().is_none());
}

#[test]
fn an_inbox_note_is_searchable_at_once_and_lands_in_the_month_file() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let conn = db::open_memory().unwrap();
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'api', 'C:/api', 0)",
        [],
    )
    .unwrap();

    let path = inbox::capture(&conn, &data, "remember the blue lantern", Some(1)).unwrap();
    assert!(path.exists(), "the monthly note file exists");
    assert_eq!(path.extension().and_then(|e| e.to_str()), Some("md"));

    let hits = timeline::search(&conn, "lantern", 10).unwrap();
    assert_eq!(hits.len(), 1, "the note is searchable at once");
    assert!(hits[0].path.ends_with(".md"));
    assert!(
        hits[0].snippet.contains("<mark>lantern</mark>"),
        "{}",
        hits[0].snippet
    );

    // A second note in the same month is one file, one row, still searchable.
    inbox::capture(&conn, &data, "second line about the harbor", Some(1)).unwrap();
    assert_eq!(
        db::live_count(&conn).unwrap(),
        1,
        "the note file is counted once in the cached live count"
    );
    assert_eq!(timeline::search(&conn, "harbor", 10).unwrap().len(), 1);
    assert_eq!(
        timeline::search(&conn, "lantern", 10).unwrap().len(),
        1,
        "the first line is still there"
    );
    let view = projects::view(&conn, 1).unwrap().unwrap();
    assert_eq!(view.notes.len(), 2);
    assert!(view
        .notes
        .contains(&"remember the blue lantern".to_string()));
}

#[test]
fn wake_keeps_five_cards_and_writes_the_history() {
    let conn = db::open_memory().unwrap();
    let now = 2_000_000_000i64;
    for n in 0..7 {
        let path = format!("C:/old/f{n}.md");
        let id = insert_file(&conn, &path, None, now - 40 * DAY);
        insert_event(&conn, now - 41 * DAY, "open", Some(id), None, &path, None);
        insert_event(&conn, now - 40 * DAY, "open", Some(id), None, &path, None);
    }
    assert_eq!(wake::enroll(&conn, now).unwrap(), 7);

    let cards = wake::queue(&conn, wake::WEEKLY_CARDS).unwrap();
    assert_eq!(cards.len(), 5, "five cards a week, no more");

    let kept = wake::answer(&conn, cards[0].id, wake::Answer::Keep, now).unwrap();
    assert!(kept.starts_with("kept"));
    let dropped = wake::answer(&conn, cards[1].id, wake::Answer::Drop, now).unwrap();
    assert!(dropped.starts_with("let go"));
    let snoozed = wake::answer(&conn, cards[2].id, wake::Answer::Snooze, now).unwrap();
    assert!(snoozed.starts_with("snoozed"));

    // The kept card is out of the queue and in Today's Keep band.
    let kept_cards = wake::kept(&conn, 10).unwrap();
    assert_eq!(kept_cards.len(), 1);
    assert_eq!(kept_cards[0].id, cards[0].id);
    assert_eq!(
        wake::queue(&conn, 10).unwrap().len(),
        4,
        "snoozed cards wait for their due time"
    );

    // The snooze comes back after 30 days, not before.
    let due_now = wake::due(&conn, now, 10).unwrap();
    assert_eq!(due_now.len(), 4);
    let due_later = wake::due(&conn, now + 31 * DAY, 10).unwrap();
    assert_eq!(due_later.len(), 5, "the snoozed card is due again");
    assert!(due_later.iter().any(|c| c.id == cards[2].id));

    // A third snooze becomes an automatic Let go.
    let snoozed_id = cards[2].id;
    wake::answer(&conn, snoozed_id, wake::Answer::Snooze, now + 31 * DAY).unwrap();
    let third = wake::answer(&conn, snoozed_id, wake::Answer::Snooze, now + 62 * DAY).unwrap();
    assert!(third.starts_with("third snooze"));
    let state: String = conn
        .query_row(
            "SELECT state FROM wake WHERE id = ?1",
            params![snoozed_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "dropped");
    let snoozes: i64 = conn
        .query_row(
            "SELECT snoozes FROM wake WHERE id = ?1",
            params![snoozed_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(snoozes, 3);

    let history = wake::history(&conn, 10).unwrap();
    assert_eq!(
        history.len(),
        3,
        "kept, let go, and the third-snooze let go"
    );
    assert!(history.iter().all(|h| h.decided_at.is_some()));
    assert!(history.iter().any(|h| h.state == "kept"));
    assert!(history
        .iter()
        .any(|h| h.state == "dropped" && h.snoozes == 3));
}

#[test]
fn watcher_status_follows_the_claim_lock() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!watch::is_running(dir.path()), "no claim yet");
    let lock = watch::claim(dir.path()).expect("the first claim wins");
    assert!(watch::is_running(dir.path()), "the claim is held");
    drop(lock);
    assert!(!watch::is_running(dir.path()), "the claim is free again");
}
