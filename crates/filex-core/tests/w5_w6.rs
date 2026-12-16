//! W5 and W6 core: pause points, undo for every ledger line, the clock,
//! keyset search pages, and the palette groups.

use filex_core::{clock, db, index, palette, points, snapshots, timeline, undo};
use rusqlite::{params, Connection};
use std::path::Path;

fn setup() -> (tempfile::TempDir, Connection, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open_memory().unwrap();
    let data = dir.path().join("data");
    (dir, conn, data)
}

fn add_file(conn: &Connection, fid: &str, path: &Path, last_seen: i64) -> i64 {
    conn.execute(
        "INSERT INTO files(fid, path, size, mtime, first_seen, last_seen)
         VALUES (?1, ?2, 5, 0, 0, ?3)",
        params![fid, path.to_string_lossy(), last_seen],
    )
    .unwrap();
    conn.last_insert_rowid()
}

#[test]
fn pause_saves_project_files_and_intent() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    let proj = root.join("demo");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    let notes = proj.join("notes.md");
    std::fs::write(&notes, "remember this").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let point = points::pause(&mut conn, 2_000_000, Some("finish the undo card")).unwrap();
    assert_eq!(point.project.as_deref(), Some("demo"));
    assert_eq!(point.label, "demo");
    assert_eq!(point.note.as_deref(), Some("finish the undo card"));
    assert!(point.files.iter().any(|p| p.ends_with("notes.md")), "{:?}", point.files);

    let saved = points::last(&conn).unwrap().expect("a point is saved");
    assert_eq!(saved.id, point.id);
    assert_eq!(saved.note.as_deref(), Some("finish the undo card"));
    assert_eq!(points::get(&conn, point.id).unwrap().unwrap().project.as_deref(), Some("demo"));
    assert_eq!(points::list(&conn, 10).unwrap().len(), 1);

    // A second pause without intent keeps the project and drops the note.
    let plain = points::pause(&mut conn, 2_000_100, None).unwrap();
    assert_eq!(plain.note, None);
    assert_eq!(plain.project.as_deref(), Some("demo"));
    assert_eq!(points::list(&conn, 10).unwrap()[0].id, plain.id);
}

#[test]
fn undo_moves_a_renamed_file_back_by_fid() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let a = root.join("alpha.txt");
    let b = root.join("beta.txt");
    std::fs::write(&a, "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    std::fs::rename(&a, &b).unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert!(b.exists() && !a.exists());

    let outcome = undo::undo_last(&mut conn, &data).unwrap().expect("a line to undo");
    assert_eq!(outcome.kind, "move");
    assert!(outcome.ok, "{}", outcome.message);
    assert!(a.exists(), "the file is back at its old path");
    assert!(!b.exists());
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "one");

    let path: String = conn
        .query_row("SELECT path FROM files WHERE fid IS NOT NULL", [], |r| r.get(0))
        .unwrap();
    assert!(path.ends_with("alpha.txt"), "{path}");

    // The next undo reaches the first scan's write line; it has no copy.
    let older = undo::undo_last(&mut conn, &data).unwrap().expect("the write line is older");
    assert!(!older.ok);
    assert!(older.no_copy);
    assert!(older.message.to_lowercase().contains("no copy"));
}

#[test]
fn undo_handles_a_journal_rename_by_fid() {
    let (_dir, mut conn, data) = setup();
    let root = _dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let old = root.join("old.md");
    let new = root.join("new.md");
    std::fs::write(&new, "bytes").unwrap();
    let id = add_file(&conn, "v:42", &new, 500);
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, project_id, path, from_path)
         VALUES (1, 'rename', 'journal', ?1, NULL, ?2, ?3)",
        params![id, new.to_string_lossy(), old.to_string_lossy()],
    )
    .unwrap();

    let outcome = undo::undo_last(&mut conn, &data).unwrap().unwrap();
    assert_eq!(outcome.kind, "rename");
    assert!(outcome.ok, "{}", outcome.message);
    assert!(old.exists() && !new.exists());
    let path: String = conn
        .query_row("SELECT path FROM files WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert!(path.ends_with("old.md"));
    let line: String = conn
        .query_row(
            "SELECT kind FROM events WHERE source = 'undo' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(line, "move");
}

#[test]
fn undo_delete_restores_a_saved_copy_or_marks_no_copy() {
    let (dir, conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("precious.md");
    std::fs::write(&file, "precious bytes").unwrap();
    let id = add_file(&conn, "v:7", &file, 100);
    snapshots::checkpoint(&conn, &data, id, &file, 14, "test").unwrap();
    std::fs::remove_file(&file).unwrap();
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, path) VALUES (1, 'delete', 'journal', ?1, ?2)",
        params![id, file.to_string_lossy()],
    )
    .unwrap();

    let mut conn = conn;
    let outcome = undo::undo_last(&mut conn, &data).unwrap().unwrap();
    assert_eq!(outcome.kind, "delete");
    assert!(outcome.ok, "{}", outcome.message);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "precious bytes");
    let missing: i64 = conn
        .query_row("SELECT missing FROM files WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(missing, 0);

    // A delete with no Recycle Bin entry and no copy says so in the ledger.
    let gone = root.join("gone.md");
    conn.execute(
        "INSERT INTO events(ts, kind, source, path) VALUES (2, 'delete', 'journal', ?1)",
        params![gone.to_string_lossy()],
    )
    .unwrap();
    let outcome = undo::undo_last(&mut conn, &data).unwrap().unwrap();
    assert_eq!(outcome.kind, "delete");
    assert!(!outcome.ok);
    assert!(outcome.no_copy);
    assert!(outcome.message.to_lowercase().contains("no copy"));
    let marked: i64 = conn
        .query_row("SELECT COUNT(*) FROM events WHERE kind = 'no_copy' AND source = 'undo'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(marked, 1, "the no copy mark is on the ledger");
    assert!(!gone.exists());
}

#[test]
fn undo_write_puts_the_old_bytes_back() {
    let (dir, mut conn, data) = setup();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("draft.md");
    std::fs::write(&file, "version one").unwrap();
    let id = add_file(&conn, "v:9", &file, 100);
    snapshots::checkpoint(&conn, &data, id, &file, 11, "test").unwrap();
    std::fs::write(&file, "version two is longer").unwrap();
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, path) VALUES (1, 'write', 'journal', ?1, ?2)",
        params![id, file.to_string_lossy()],
    )
    .unwrap();

    let outcome = undo::undo_last(&mut conn, &data).unwrap().unwrap();
    assert_eq!(outcome.kind, "write");
    assert!(outcome.ok, "{}", outcome.message);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "version one");
    assert!(undo::undo_last(&mut conn, &data).unwrap().is_none(), "nothing left to undo");
}

#[test]
fn clock_runs_each_job_on_its_own_period() {
    let (_dir, conn, _data) = setup();
    let start = 1_000_000i64;
    let first = clock::run_due(&conn, start).unwrap();
    for name in ["rank", "wake", "nightly_check", "nightly_prune"] {
        assert!(first.iter().any(|job| job == name), "first run has {name}: {:?}", first);
    }
    assert!(clock::run_due(&conn, start + 10).unwrap().is_empty());

    let hourly = clock::run_due(&conn, start + clock::RANK_PERIOD_SECS).unwrap();
    assert_eq!(hourly, vec!["rank".to_string()]);

    let weekly = clock::run_due(&conn, start + clock::WAKE_PERIOD_SECS).unwrap();
    assert!(weekly.iter().any(|job| job == "wake"), "{:?}", weekly);
    assert!(weekly.iter().any(|job| job == "nightly_check"), "{:?}", weekly);
    assert!(weekly.iter().any(|job| job == "nightly_prune"), "{:?}", weekly);

    let stamp = db::get_meta(&conn, "clock.rank").unwrap();
    assert!(stamp.is_some(), "the rank stamp is stored");
}

#[test]
fn search_pages_are_keyset_ordered_with_no_gaps_or_duplicates() {
    let (_dir, conn, _data) = setup();
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'demo', 'C:/demo', 0)",
        [],
    )
    .unwrap();
    // score, last_seen: the tie-break on last_seen must order equal scores.
    let rows = [
        (1i64, "C:/demo/a.md", 0.9f64, 100i64, "alpha one"),
        (2, "C:/demo/b.md", 0.5, 200, "alpha two"),
        (3, "C:/demo/c.md", 0.5, 300, "alpha three"),
        (4, "C:/demo/d.md", 0.2, 400, "alpha four"),
        (5, "C:/demo/e.md", 0.2, 500, "alpha five"),
    ];
    for (id, path, score, seen, body) in rows {
        conn.execute(
            "INSERT INTO files(id, fid, path, size, mtime, project_id, first_seen, last_seen, score)
             VALUES (?1, ?2, ?3, 5, 0, 1, 0, ?4, ?5)",
            params![id, format!("v:{id}"), path, seen, score],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO files_fts(rowid, path, body) VALUES (?1, ?2, ?3)",
            params![id, path, body],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO rank(target_kind, target_id, score, updated_at) VALUES ('file', ?1, ?2, 0)",
            params![id, score],
        )
        .unwrap();
    }

    let mut seen = Vec::new();
    let mut cursor: Option<timeline::SearchCursor> = None;
    let mut pages = 0;
    loop {
        let page = timeline::search_page(&conn, "alp", 2, cursor.as_ref()).unwrap();
        pages += 1;
        for hit in &page.hits {
            seen.push(hit.id);
            assert_eq!(hit.project.as_deref(), Some("demo"));
            assert!(
                hit.snippet.contains(timeline::SNIPPET_OPEN) || hit.path.contains("alp"),
                "snippet marks the match: {:?}",
                hit.snippet
            );
        }
        match page.next {
            Some(next) => cursor = Some(next),
            None => break,
        }
        assert!(pages < 10, "paging must end");
    }
    assert_eq!(pages, 3, "5 hits, 2 per page");
    assert_eq!(seen, vec![1, 3, 2, 5, 4], "rank, then recency, then id");

    let first = timeline::search(&conn, "alpha", 10).unwrap();
    assert_eq!(first.len(), 5);
    assert!(first[0].snippet.contains(timeline::SNIPPET_OPEN), "{}", first[0].snippet);
}

#[test]
fn palette_groups_files_projects_notes_and_actions() {
    let (dir, conn, data) = setup();
    let root = dir.path().join("work");
    let proj = root.join("demo");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::write(proj.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    let doc = proj.join("plan.md");
    std::fs::write(&doc, "alpha plan for the week").unwrap();
    conn.execute(
        "INSERT INTO inbox(ts, text) VALUES (50, 'alpha idea from the train')",
        [],
    )
    .unwrap();
    let mut conn = conn;
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let empty = palette::query(&conn, "", 10).unwrap();
    assert_eq!(empty.actions.len(), palette::ACTIONS.len());
    assert!(empty.actions.iter().any(|a| a.key == "action:undo"));
    assert_eq!(empty.files.len(), 0);
    assert_eq!(empty.projects.len(), 1);
    assert_eq!(empty.projects[0].name, "demo");

    let found = palette::query(&conn, "alpha", 10).unwrap();
    assert_eq!(found.files.len(), 1, "one file holds the word");
    assert!(found.files[0].path.ends_with("plan.md"));
    assert_eq!(found.files[0].project.as_deref(), Some("demo"));
    assert!(found.files[0].snippet.contains(timeline::SNIPPET_OPEN));
    assert_eq!(found.notes.len(), 1);
    assert!(found.notes[0].text.contains("alpha"));

    let undo_actions = palette::query(&conn, "undo", 10).unwrap();
    assert!(undo_actions.actions.iter().any(|a| a.label == "Undo last"));
    assert!(!undo_actions.actions.iter().any(|a| a.label == "Quit"));

    let by_project = palette::query(&conn, "demo", 10).unwrap();
    assert_eq!(by_project.projects.len(), 1);
}
