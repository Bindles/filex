//! W9 and W10 tests: Today bands, the full Wake review, Rescue, real session
//! length with an estimate mark, writer attribution, and the foreground watcher.

use filex_core::{clock, db, foreground, index, rescue, sessions, today, wake, writer};
use rusqlite::{params, Connection};

const DAY: i64 = 86_400;

fn insert_file(conn: &Connection, path: &str, project_id: Option<i64>, last_seen: i64) -> i64 {
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen, project_id)
         VALUES (?1, ?2, 1, ?3, ?3, ?3, ?4)",
        params![path, path, last_seen, project_id],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    // Real scans always fill the text index; tests that match titles must too.
    conn.execute(
        "INSERT INTO files_fts(rowid, path, body) VALUES (?1, ?2, '')",
        params![id, path],
    )
    .unwrap();
    id
}

fn insert_event(
    conn: &Connection,
    ts: i64,
    kind: &str,
    source: &str,
    file_id: Option<i64>,
    project_id: Option<i64>,
    path: &str,
) {
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, project_id, path)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![ts, kind, source, file_id, project_id, path],
    )
    .unwrap();
    // The app updates projects.last_alive when it writes an event with a
    // project id; a direct test insert has to do the same.
    if let Some(project_id) = project_id {
        conn.execute(
            "UPDATE projects SET last_alive = MAX(COALESCE(last_alive, ?1), ?1) WHERE id = ?2",
            params![ts, project_id],
        )
        .unwrap();
    }
}

#[test]
fn today_shows_continue_alive_changed_and_wake() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 1..=7 {
        conn.execute(
            "INSERT INTO projects(id, name, root, created_at) VALUES (?1, ?2, ?3, 0)",
            params![n, format!("p{n}"), format!("C:/p{n}")],
        )
        .unwrap();
        let path = format!("C:/p{n}/f.md");
        let id = insert_file(&conn, &path, Some(n), ts - 60);
        insert_event(&conn, ts - 60, "write", "test", Some(id), Some(n), &path);
    }

    let quiet = insert_file(&conn, "C:/old/f.md", None, ts - 40 * DAY);
    insert_event(
        &conn,
        ts - 41 * DAY,
        "open",
        "test",
        Some(quiet),
        None,
        "C:/old/f.md",
    );
    insert_event(
        &conn,
        ts - 40 * DAY,
        "open",
        "test",
        Some(quiet),
        None,
        "C:/old/f.md",
    );
    assert_eq!(wake::enroll(&conn, ts).unwrap(), 1);

    let page = today::snapshot(&conn, ts).unwrap();
    assert_eq!(page.continue_cards.len(), 6, "six Continue cards, no more");
    assert_eq!(
        page.alive.len(),
        1,
        "the seventh project is alive, not in Continue"
    );
    assert_eq!(page.alive[0].name, "p7");
    assert_eq!(page.changed_today.len(), 7, "every file changed today");
    assert_eq!(page.changed_today[0].kind, "write");
    assert_eq!(page.changed_today[0].project.as_deref(), Some("p1"));
    assert_eq!(page.wake.len(), 1, "the quiet card rides on Today");
    assert_eq!(page.wake[0].path.to_string_lossy(), "C:/old/f.md");
}

#[test]
fn today_caps_the_alive_band_and_counts_the_rest() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 1..=30 {
        conn.execute(
            "INSERT INTO projects(id, name, root, created_at) VALUES (?1, ?2, ?3, 0)",
            params![n, format!("p{n:02}"), format!("C:/p{n}")],
        )
        .unwrap();
        let path = format!("C:/p{n}/f.md");
        let id = insert_file(&conn, &path, Some(n), ts - 60);
        insert_event(&conn, ts - 60, "write", "test", Some(id), Some(n), &path);
    }
    // A project last alive long ago is not Alive and is not counted as hidden.
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (31, 'old', 'C:/old', 0)",
        [],
    )
    .unwrap();
    let old = insert_file(&conn, "C:/old/f.md", Some(31), ts - 10 * DAY);
    insert_event(
        &conn,
        ts - 10 * DAY,
        "write",
        "test",
        Some(old),
        Some(31),
        "C:/old/f.md",
    );
    conn.execute(
        "INSERT INTO sessions(start, end, project_id, label, confidence)
         VALUES (?1, ?2, 7, 'p07', 1.0)",
        params![ts - 60, ts - 60],
    )
    .unwrap();

    let page = today::snapshot(&conn, ts).unwrap();
    assert_eq!(page.continue_cards.len(), 6, "six Continue cards");
    assert_eq!(page.alive.len(), 20, "the Alive band is capped at twenty");
    assert_eq!(page.alive_more, 4, "p27..p30 are alive but do not fit");
    assert_eq!(page.alive[0].name, "p07");
    assert_eq!(page.alive[0].files, 1, "shown cards still carry counts");
    assert_eq!(page.alive[0].sessions, 1);
    assert_eq!(page.alive[19].name, "p26");
    assert!(
        !page.alive.iter().any(|card| card.name == "old"),
        "a project quiet for ten days is not alive"
    );
}

#[test]
fn today_cards_keep_the_same_order_and_counts_as_cards() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 1..=8 {
        conn.execute(
            "INSERT INTO projects(id, name, root, created_at) VALUES (?1, ?2, ?3, 0)",
            params![n, format!("p{n}"), format!("C:/p{n}")],
        )
        .unwrap();
        let path = format!("C:/p{n}/f.md");
        let last_seen = ts - n as i64 * 60;
        let id = insert_file(&conn, &path, Some(n), last_seen);
        insert_event(&conn, last_seen, "write", "test", Some(id), Some(n), &path);
    }
    // Two projects get cached scores; the rest tie on score and fall back
    // to last-alive and name, the same way projects::cards sorts them.
    conn.execute("UPDATE projects SET score = 2.0 WHERE id = 2", [])
        .unwrap();
    conn.execute("UPDATE projects SET score = 3.0 WHERE id = 5", [])
        .unwrap();

    let all = filex_core::projects::cards(&conn).unwrap();
    let (continue_cards, alive, more) =
        filex_core::projects::today_cards(&conn, 6, ts - 3 * DAY, 20).unwrap();
    let expected_continue: Vec<i64> = all.iter().take(6).map(|card| card.id).collect();
    let expected_alive: Vec<i64> = all.iter().skip(6).map(|card| card.id).collect();
    assert_eq!(
        continue_cards
            .iter()
            .map(|card| card.id)
            .collect::<Vec<_>>(),
        expected_continue,
        "Continue keeps the cards() order"
    );
    assert_eq!(
        alive.iter().map(|card| card.id).collect::<Vec<_>>(),
        expected_alive,
        "Alive keeps the cards() order"
    );
    assert_eq!(more, 0);
    assert_eq!(continue_cards[0].id, 5, "highest score first");
    assert_eq!(continue_cards[1].id, 2, "second score next");
    assert_eq!(
        continue_cards
            .iter()
            .map(|card| card.files)
            .collect::<Vec<_>>(),
        all.iter()
            .take(6)
            .map(|card| card.files)
            .collect::<Vec<_>>(),
        "counts on Continue cards match cards()"
    );
}

#[test]
fn today_cards_fall_back_to_alive_projects_when_quiet_scores_fill_the_slice() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 1..=29 {
        let (score, alive) = if n <= 6 {
            (10.0, ts - 120)
        } else if n <= 26 {
            (9.0, ts - 10 * DAY)
        } else {
            (1.0, ts - 60)
        };
        conn.execute(
            "INSERT INTO projects(id, name, root, created_at, last_alive, score)
             VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            params![n, format!("p{n:02}"), format!("C:/p{n}"), alive, score],
        )
        .unwrap();
        insert_file(&conn, &format!("C:/p{n}/f.md"), Some(n), alive);
    }
    let cutoff = ts - 3 * DAY;
    let all = filex_core::projects::cards(&conn).unwrap();
    let continue_ids: Vec<i64> = all.iter().take(6).map(|card| card.id).collect();
    let expected_alive: Vec<i64> = all
        .iter()
        .filter(|card| !continue_ids.contains(&card.id) && card.last_alive >= cutoff)
        .map(|card| card.id)
        .collect();
    let (continue_cards, alive, more) =
        filex_core::projects::today_cards(&conn, 6, cutoff, 20).unwrap();
    assert_eq!(
        continue_cards
            .iter()
            .map(|card| card.id)
            .collect::<Vec<_>>(),
        continue_ids
    );
    assert_eq!(
        alive.iter().map(|card| card.id).collect::<Vec<_>>(),
        expected_alive,
        "the fallback finds the three alive projects behind twenty quiet high-score ones"
    );
    assert_eq!(more, 0);
    assert_eq!(alive.len(), 3);
    assert_eq!(alive[0].files, 1, "fallback cards still carry counts");
}

#[test]
fn today_changed_shows_each_path_once_newest_first() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'p', 'C:/p', 0)",
        [],
    )
    .unwrap();
    for n in 0..25 {
        let path = format!("C:/p/f{n:02}.md");
        // f00 gets its project from the file row; its events carry no project.
        let project = if n == 0 { Some(1) } else { None };
        let id = insert_file(&conn, &path, project, ts - 60);
        insert_event(&conn, ts, "write", "test", Some(id), None, &path);
    }
    // f00 has older change events (included in the filter) and a newer delete.
    // The dedupe step must skip the older writes and keep the delete once.
    insert_event(&conn, ts - 50, "write", "test", None, None, "C:/p/f00.md");
    insert_event(&conn, ts + 1, "write", "test", None, None, "C:/p/f00.md");
    insert_event(&conn, ts + 5, "delete", "test", None, None, "C:/p/f00.md");

    let page = today::snapshot(&conn, ts + 10).unwrap();
    assert_eq!(page.changed_today.len(), 20, "twenty paths at most");
    assert_eq!(page.changed_today[0].path, "C:/p/f00.md");
    assert_eq!(
        page.changed_today[0].kind, "delete",
        "the newest event wins"
    );
    assert_eq!(page.changed_today[0].ts, ts + 5);
    assert_eq!(
        page.changed_today[0].project.as_deref(),
        Some("p"),
        "the project falls back to the file row"
    );
    let unique: std::collections::HashSet<&str> = page
        .changed_today
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(unique.len(), 20, "a path appears only once");
    assert_eq!(page.changed_today[1].path, "C:/p/f01.md");
    assert_eq!(page.changed_today[1].ts, ts);
}

#[test]
fn an_old_database_gets_the_today_indexes_on_open() {
    let conn = Connection::open_in_memory().unwrap();
    db::init(&conn).unwrap();
    conn.execute_batch(
        "DROP INDEX events_project;
         DROP INDEX events_seen;
         DROP INDEX files_project_missing;
         DROP INDEX files_missing_seen;
         DROP INDEX sessions_project;
         CREATE INDEX files_project ON files(project_id);
         CREATE INDEX files_missing ON files(missing);",
    )
    .unwrap();
    let count = |names: &str| -> i64 {
        conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN ({names})"
            ),
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        count("'events_project','events_seen','files_project_missing','files_missing_seen','sessions_project'"),
        0
    );

    db::init(&conn).unwrap();
    assert_eq!(
        count("'events_project','events_seen','files_project_missing','files_missing_seen','sessions_project'"),
        5,
        "the five Today indexes are built on an old database"
    );
    assert_eq!(
        count("'files_project','files_missing'"),
        0,
        "the two single-column indexes they replace are dropped"
    );

    // The query that forces events_seen must run after the migration.
    let ts = 2_000_000_000i64;
    let id = insert_file(&conn, "C:/p/a.md", None, ts);
    insert_event(&conn, ts, "write", "test", Some(id), None, "C:/p/a.md");
    let page = today::snapshot(&conn, ts + 10).unwrap();
    assert_eq!(page.changed_today.len(), 1);
    assert_eq!(page.changed_today[0].path, "C:/p/a.md");
}

#[test]
fn wake_review_keeps_five_answers_a_week_and_shows_the_history() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 0..7 {
        let path = format!("C:/old/f{n}.md");
        let id = insert_file(&conn, &path, None, ts - 40 * DAY);
        insert_event(&conn, ts - 41 * DAY, "open", "test", Some(id), None, &path);
        insert_event(&conn, ts - 40 * DAY, "open", "test", Some(id), None, &path);
    }
    assert_eq!(wake::enroll(&conn, ts).unwrap(), 7);

    let first = wake::review(&conn, ts).unwrap();
    assert_eq!(first.answered_this_week, 0);
    assert_eq!(first.remaining, 5);
    assert_eq!(first.cards.len(), 5);
    let ids: Vec<i64> = first.cards.iter().map(|card| card.id).collect();

    wake::answer(&conn, ids[0], wake::Answer::Keep, ts + 10).unwrap();
    wake::answer(&conn, ids[1], wake::Answer::Drop, ts + 10).unwrap();
    wake::answer(&conn, ids[2], wake::Answer::Keep, ts + 10).unwrap();

    let middle = wake::review(&conn, ts + 10).unwrap();
    assert_eq!(middle.answered_this_week, 3);
    assert_eq!(middle.remaining, 2);
    assert_eq!(middle.cards.len(), 2, "two answers are left this week");
    let more: Vec<i64> = middle.cards.iter().map(|card| card.id).collect();
    wake::answer(&conn, more[0], wake::Answer::Drop, ts + 20).unwrap();
    wake::answer(&conn, more[1], wake::Answer::Snooze, ts + 20).unwrap();

    let full = wake::review(&conn, ts + 20).unwrap();
    assert_eq!(full.answered_this_week, 5);
    assert_eq!(full.remaining, 0);
    assert!(full.cards.is_empty(), "five answers fill the week");
    assert_eq!(
        full.history.len(),
        4,
        "kept, let go, kept, let go; a snooze is still open"
    );

    // A week later the two untouched cards come back.
    let later = wake::review(&conn, ts + 8 * DAY).unwrap();
    assert_eq!(later.answered_this_week, 0);
    assert_eq!(later.remaining, 5);
    assert_eq!(later.cards.len(), 2, "the two cards nobody answered yet");
    assert!(later.cards.iter().all(|card| !ids[..5].contains(&card.id)));

    // After the 30 day snooze the snoozed card is due again beside the two
    // cards nobody answered yet; the four decided cards never come back.
    let snoozed = wake::review(&conn, ts + 31 * DAY).unwrap();
    assert_eq!(snoozed.cards.len(), 3);
    assert!(snoozed.cards.iter().any(|card| card.id == more[1]));
    assert_eq!(wake::kept(&conn, 10).unwrap().len(), 2);
}

#[test]
fn rescue_lists_missing_files_no_copy_marks_and_the_five_cards() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'api', 'C:/api', 0)",
        [],
    )
    .unwrap();
    let gone = insert_file(&conn, "C:/api/gone.md", Some(1), ts - 500);
    conn.execute("UPDATE files SET missing = 1 WHERE id = ?1", params![gone])
        .unwrap();
    insert_event(
        &conn,
        ts - 400,
        "delete",
        "journal",
        Some(gone),
        Some(1),
        "C:/api/gone.md",
    );
    insert_event(
        &conn,
        ts - 50,
        "no_copy",
        "undo",
        None,
        None,
        "C:/api/lost.md",
    );

    let quiet = insert_file(&conn, "C:/api/quiet.md", None, ts - 40 * DAY);
    insert_event(
        &conn,
        ts - 41 * DAY,
        "open",
        "test",
        Some(quiet),
        None,
        "C:/api/quiet.md",
    );
    insert_event(
        &conn,
        ts - 40 * DAY,
        "open",
        "test",
        Some(quiet),
        None,
        "C:/api/quiet.md",
    );
    wake::enroll(&conn, ts).unwrap();

    let report = rescue::report(&conn, ts).unwrap();
    assert_eq!(report.missing.len(), 1);
    assert_eq!(report.missing[0].path, "C:/api/gone.md");
    assert_eq!(report.missing[0].project.as_deref(), Some("api"));
    assert_eq!(report.missing[0].kind, "delete");
    assert_eq!(report.no_copy.len(), 1);
    assert_eq!(report.no_copy[0].path, "C:/api/lost.md");
    assert_eq!(report.no_copy[0].kind, "no_copy");
    assert_eq!(
        report.next_cards.len(),
        1,
        "the default answer for these five is Let go"
    );
}

#[test]
fn a_lunch_gap_splits_a_session_and_confidence_marks_estimates() {
    let conn = db::open_memory().unwrap();
    let mut conn = conn;
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'api', 'C:/api', 0)",
        [],
    )
    .unwrap();

    // Two hours of writes every ten minutes: 9:00 to 11:00.
    for step in 0..=12i64 {
        insert_event(
            &conn,
            1_000 + step * 600,
            "write",
            "test",
            None,
            Some(1),
            &format!("C:/api/f{step}.rs"),
        );
    }
    // A 25 minute lunch (1,500 s), then the afternoon with a real open.
    insert_event(
        &conn,
        9_700,
        "open",
        "foreground",
        None,
        Some(1),
        "C:/api/f12.rs",
    );
    insert_event(
        &conn,
        10_300,
        "write",
        "test",
        None,
        Some(1),
        "C:/api/f13.rs",
    );

    let count = sessions::rebuild_default(&mut conn).unwrap();
    assert_eq!(
        count, 2,
        "a 25 minute lunch is longer than the 20 minute gap"
    );

    let list = sessions::recent(&conn, 10).unwrap();
    assert_eq!(list.len(), 2);
    let afternoon = &list[0];
    let morning = &list[1];
    assert_eq!(afternoon.start, 9_700);
    assert_eq!(
        afternoon.confidence, 1.0,
        "a real foreground open is measured"
    );
    assert_eq!(morning.start, 1_000);
    assert_eq!(morning.end, 1_000 + 12 * 600);
    assert_eq!(
        morning.confidence, 0.5,
        "writes alone are an estimated length"
    );

    let view = filex_core::projects::view(&conn, 1).unwrap().unwrap();
    assert_eq!(view.sessions.len(), 2);
    assert!(view.sessions.iter().any(|s| s.confidence == 0.5));
    assert!(view.sessions.iter().any(|s| s.confidence == 1.0));
}

#[test]
fn writer_uses_the_process_then_the_content_signature_then_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let data = dir.path().join("data");
    let marked = root.join("agent.md");
    let plain = root.join("plain.md");
    std::fs::write(&marked, "# notes\nGenerated with Codebuff\n").unwrap();
    std::fs::write(&plain, "just words\n").unwrap();

    assert_eq!(writer::signature(&marked).as_deref(), Some("agent"));
    assert_eq!(writer::signature(&plain), None);
    assert_eq!(writer::attribute(Some(&plain), Some("Code")), "code");
    assert_eq!(writer::attribute(Some(&plain), Some("Filex")), "unknown");
    assert_eq!(writer::attribute(Some(&plain), Some("explorer")), "unknown");
    assert_eq!(writer::attribute(Some(&marked), None), "agent");
    assert_eq!(writer::attribute(None, None), "unknown");

    // A scan writes the writer on every change line.
    let mut conn = db::open_memory().unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let mut stmt = conn
        .prepare("SELECT path, writer FROM events WHERE kind = 'write'")
        .unwrap();
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    let of = |name: &str| {
        rows.iter()
            .find(|(path, _)| path.ends_with(name))
            .map(|(_, writer)| writer.clone())
            .unwrap_or_default()
    };
    assert_eq!(of("agent.md"), "agent");
    assert_eq!(of("plain.md"), "unknown");
}

#[test]
fn foreground_matches_the_longest_stem_and_keeps_opens_rare() {
    let conn = db::open_memory().unwrap();
    let _ = foreground::current(); // a read of the active window must not panic
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'w', 'C:/w', 0)",
        [],
    )
    .unwrap();

    let _ = insert_file(&conn, "C:/w/notes-old.md", Some(1), 0);
    let notes = insert_file(&conn, "C:/w/notes.md", Some(1), 0);
    let _ = insert_file(&conn, "C:/w/ab.md", None, 0);
    let _ = insert_file(&conn, "C:/w/123.md", None, 0);

    let long = foreground::match_title(&conn, "notes-old.md - Notepad")
        .unwrap()
        .expect("notes-old.md is in the title");
    assert_eq!(long.1, "C:/w/notes-old.md", "the longest stem wins");
    let short = foreground::match_title(&conn, "notes.md - Notepad")
        .unwrap()
        .expect("notes.md is in the title");
    assert_eq!(short.0, notes);

    // While the full-text table is refilling after a migration, the path scan
    // still finds the file named in a title.
    let old = db::open_memory().unwrap();
    let old_id = {
        old.execute(
            "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)\n             VALUES ('C:/w/old.md', 'C:/w/old.md', 1, 0, 0, 0)",
            [],
        )
        .unwrap();
        old.last_insert_rowid()
    };
    db::set_meta(&old, "fts_dirty", "1").unwrap();
    let fallback = foreground::match_title(&old, "old.md - Notepad")
        .unwrap()
        .expect("path scan finds the file while the text table is dirty");
    assert_eq!(fallback.0, old_id);
    assert!(foreground::match_title(&conn, "untitled - Notepad")
        .unwrap()
        .is_none());
    assert!(foreground::match_title(&conn, "ab 123").unwrap().is_none());

    let first = foreground::record(&conn, 1_000, "Code", "notes.md - Notepad").unwrap();
    assert_eq!(first.map(|(id, _)| id), Some(notes));
    assert!(
        foreground::record(&conn, 1_060, "Code", "notes.md - Notepad")
            .unwrap()
            .is_none(),
        "the same file in the same process waits five minutes"
    );
    assert!(
        foreground::record(&conn, 1_299, "Code", "notes.md - Notepad")
            .unwrap()
            .is_none()
    );
    assert!(
        foreground::record(&conn, 1_300, "Code", "notes.md - Notepad")
            .unwrap()
            .is_some()
    );
    assert!(
        foreground::record(&conn, 1_310, "Filex", "notes.md - Filex")
            .unwrap()
            .is_none()
    );
    assert!(
        foreground::record(&conn, 1_320, "notepad", "notes.md - Notepad")
            .unwrap()
            .is_some()
    );

    let opens: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE kind = 'open' AND source = 'foreground'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(opens, 3);
    let last_writer: String = conn
        .query_row(
            "SELECT writer FROM events WHERE kind = 'open' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(last_writer, "notepad");
    let path: String = conn
        .query_row(
            "SELECT path FROM events WHERE kind = 'open' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(path, "C:/w/notes.md");
}

#[test]
fn the_clock_rebuilds_sessions_before_rank_and_wake() {
    let conn = db::open_memory().unwrap();
    let mut conn = conn;
    let ts = 2_000_000_000i64;
    insert_event(
        &conn,
        ts - 300,
        "write",
        "test",
        None,
        Some(1),
        "C:/api/a.rs",
    );
    let ran = clock::run_due_mut(&mut conn, ts).unwrap();
    assert!(ran.iter().any(|job| job == "rank"));
    assert!(ran.iter().any(|job| job == "wake"));
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        count, 1,
        "the clock's rank and wake passes see fresh sessions"
    );
    let again = clock::run_due_mut(&mut conn, ts + 60).unwrap();
    assert!(again.is_empty(), "nothing runs twice in the same period");
}
