//! W14 to W20 tests: apps and unused-app Wake cards, live collections,
//! duplicates, crash note, update manifest check, backup export/import,
//! "why this is here", writer confidence and majority writer.

use filex_core::{
    apps, backup, collections, crash, db, duplicates, foreground, index, projects, rank, timeline,
    update, wake, writer,
};
use rusqlite::{params, Connection};
use std::fs;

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

fn insert_event(conn: &Connection, ts: i64, kind: &str, file_id: i64, writer: Option<&str>) {
    conn.execute(
        "INSERT INTO events(ts, kind, source, file_id, writer)
         VALUES (?1, ?2, 'test', ?3, ?4)",
        params![ts, kind, file_id, writer],
    )
    .unwrap();
}

#[test]
fn apps_are_tracked_and_unused_apps_become_wake_cards() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    // A foreground sighting with no matching file still records the app.
    foreground::record(&conn, ts, "code", "main.rs - Visual Studio Code").unwrap();
    foreground::record(&conn, ts + 60, "code", "main.rs - Visual Studio Code").unwrap();
    foreground::record(&conn, ts + 400, "code", "lib.rs - Visual Studio Code").unwrap();
    let list = apps::list(&conn, 10).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "code");
    assert_eq!(list[0].runs, 2, "a new run starts after the 5 minute gap");

    // An app last seen 31 days ago is unused and gets one Wake card.
    apps::record(&conn, ts - 31 * DAY, "paint", "untitled - Paint").unwrap();
    let unused = apps::unused(&conn, ts).unwrap();
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].name, "paint");
    assert_eq!(wake::enroll(&conn, ts).unwrap(), 1);
    let cards = wake::queue(&conn, 10).unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].path.to_string_lossy(), "app:paint");
    assert_eq!(cards[0].reason.as_deref(), Some("unused app"));
    assert_eq!(cards[0].last_open, ts - 31 * DAY);
    // A second enroll does not add the same card again.
    assert_eq!(wake::enroll(&conn, ts).unwrap(), 0);
    // The card takes the normal Wake answers.
    let message = wake::answer(&conn, cards[0].id, wake::Answer::Keep, ts).unwrap();
    assert!(message.contains("kept"));
    assert_eq!(wake::kept(&conn, 10).unwrap().len(), 1);
}

#[test]
fn collections_are_live_sets_never_copies() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    let a = insert_file(&conn, "C:/work/a.md", None, ts);
    conn.execute(
        "INSERT INTO files_fts(rowid, path, body) VALUES (?1, 'C:/work/a.md', 'alpha lantern')",
        params![a],
    )
    .unwrap();
    collections::add(&conn, "lantern", "lantern", None, ts).unwrap();
    let first = collections::resolve(&conn, "lantern", 10).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].path, "C:/work/a.md");

    // A new matching file joins the set with no change to the collection.
    let b = insert_file(&conn, "C:/work/b.md", None, ts + 1);
    conn.execute(
        "INSERT INTO files_fts(rowid, path, body) VALUES (?1, 'C:/work/b.md', 'another lantern')",
        params![b],
    )
    .unwrap();
    let second = collections::resolve(&conn, "lantern", 10).unwrap();
    assert_eq!(second.len(), 2);

    // A missing file leaves the set; nothing was copied anywhere.
    conn.execute("UPDATE files SET missing = 1 WHERE id = ?1", params![a])
        .unwrap();
    let third = collections::resolve(&conn, "lantern", 10).unwrap();
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].path, "C:/work/b.md");

    assert!(collections::remove(&conn, "lantern").unwrap());
    assert!(!collections::remove(&conn, "lantern").unwrap());
    assert!(collections::resolve(&conn, "lantern", 10).is_err());
}

#[test]
fn duplicates_group_by_hash_and_never_merge() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for (path, hash, size) in [
        ("C:/a/one.txt", "aaa", 10i64),
        ("C:/b/two.txt", "aaa", 10),
        ("C:/c/three.txt", "bbb", 20),
    ] {
        conn.execute(
            "INSERT INTO files(fid, path, size, mtime, hash, first_seen, last_seen)
             VALUES (?1, ?2, ?3, 0, ?4, 0, ?5)",
            params![path, path, size, hash, ts],
        )
        .unwrap();
    }
    let groups = duplicates::groups(&conn, 10).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].hash, "aaa");
    assert_eq!(groups[0].files.len(), 2);
    assert_eq!(duplicates::totals(&conn).unwrap(), (1, 2));
    // Nothing was removed: all three files are still live.
    let live: i64 = conn
        .query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| r.get(0))
        .unwrap();
    assert_eq!(live, 3);
}

#[test]
fn duplicate_groups_keep_50_recent_files_each_and_report_totals() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    for n in 0..60 {
        conn.execute(
            "INSERT INTO files(fid, path, size, mtime, hash, first_seen, last_seen)
             VALUES (?1, ?2, 10, 0, 'same', 0, ?3)",
            params![format!("C:/p/dup{n}.txt"), format!("C:/p/dup{n}.txt"), ts - n],
        )
        .unwrap();
    }
    for (path, hash, size) in [
        ("C:/p/other1.txt", "other", 20i64),
        ("C:/p/other2.txt", "other", 20),
        ("C:/p/only.txt", "single", 5),
    ] {
        conn.execute(
            "INSERT INTO files(fid, path, size, mtime, hash, first_seen, last_seen)
             VALUES (?1, ?2, ?3, 0, ?4, 0, ?5)",
            params![path, path, size, hash, ts],
        )
        .unwrap();
    }
    assert_eq!(duplicates::totals(&conn).unwrap(), (2, 62));
    let groups = duplicates::groups(&conn, 10).unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].hash, "other", "the largest files come first");
    assert_eq!(groups[1].files.len(), 50, "each group shows at most 50 files");
    assert_eq!(groups[1].total, 60, "the group keeps the true file count");
    assert_eq!(groups[1].files[0].last_seen, ts, "the newest file is first");
    let small = duplicates::groups_with(&conn, 10, 8).unwrap();
    assert_eq!(small[1].files.len(), 8, "the app asks for 8 paths per group");
    assert_eq!(small[1].total, 60, "the group keeps the true file count");
    assert_eq!(small[1].files[0].last_seen, ts, "the newest file is first");
}

#[test]
fn crash_note_is_local_and_can_be_cleared() {
    let dir = tempfile::tempdir().unwrap();
    assert!(crash::read(dir.path()).is_none());
    crash::write_note(dir.path(), "test panic", Some("src/main.rs:10:5")).unwrap();
    let note = crash::read(dir.path()).unwrap();
    assert!(note.contains("test panic"));
    assert!(note.contains("src/main.rs:10:5"));
    assert!(crash::clear(dir.path()));
    assert!(crash::read(dir.path()).is_none());
}

#[test]
fn a_text_file_that_becomes_binary_leaves_the_search_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    fs::create_dir_all(&root).unwrap();
    let data = dir.path().join("data");
    let text = root.join("note.md");
    fs::write(&text, "alpha lantern\n").unwrap();
    let mut conn = db::open_memory().unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(timeline::search(&conn, "alpha", 10).unwrap().len(), 1);

    let binary = root.join("note.bin");
    fs::rename(&text, &binary).unwrap();
    fs::write(&binary, "alpha lantern and more\n").unwrap();
    let report = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(report.moved, 1);
    assert_eq!(timeline::search(&conn, "alpha", 10).unwrap().len(), 0);
}

#[test]
fn a_file_over_one_megabyte_is_hashed_and_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    fs::create_dir_all(&root).unwrap();
    let data = dir.path().join("data");
    let mut content = b"omega needle\n".to_vec();
    content.resize(2 * 1024 * 1024, b'x');
    fs::write(root.join("big.txt"), &content).unwrap();
    let mut conn = db::open_memory().unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(timeline::search(&conn, "omega", 10).unwrap().len(), 1);
    let (hash, size): (Option<String>, i64) = conn
        .query_row("SELECT hash, size FROM files", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(size, 2 * 1024 * 1024);
    assert_eq!(hash.map(|h| h.len()), Some(64));
}

#[test]
fn update_manifest_checks_hash_and_reports_signature() {
    let dir = tempfile::tempdir().unwrap();
    let payload = dir.path().join("Filex.exe");
    fs::write(&payload, b"not a real signed binary").unwrap();
    let hash = update::sha256_file(&payload).unwrap();
    let text = format!(
        r#"{{"version":"0.2.0","url":"https://example.invalid/Filex.exe","sha256":"{hash}","notes":"test"}}"#
    );
    let manifest = update::parse_manifest(&text).unwrap();
    assert_eq!(manifest.version, "0.2.0");
    let check = update::check(&manifest, &payload).unwrap();
    assert!(check.hash_ok);
    assert!(!check.signed, "a plain temp file has no trusted signature");

    let bad = text.replace(&hash, &"0".repeat(64));
    let bad_manifest = update::parse_manifest(&bad).unwrap();
    let bad_check = update::check(&bad_manifest, &payload).unwrap();
    assert!(!bad_check.hash_ok);
    assert!(bad_check.message.contains("hash mismatch"));

    assert!(update::parse_manifest(r#"{"version":"1","url":"x","sha256":"short"}"#).is_err());
    assert!(update::parse_manifest("not json").is_err());
}

#[test]
fn export_and_import_keep_the_whole_index() {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open_memory().unwrap();
    insert_file(&conn, "C:/work/a.md", None, 100);
    let export = dir.path().join("backup.db");
    let bytes = backup::export(&conn, &export).unwrap();
    assert!(bytes > 0);
    backup::verify(&export).unwrap();
    // Export refuses to overwrite an existing file.
    assert!(backup::export(&conn, &export).is_err());

    let restored = dir.path().join("restored.db");
    backup::import(&export, &restored).unwrap();
    let reopened = db::open(&restored).unwrap();
    let count: i64 = reopened
        .query_row("SELECT COUNT(*) FROM files WHERE path = 'C:/work/a.md'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);

    // A file that is not a Filex index is refused.
    let junk = dir.path().join("junk.db");
    fs::write(&junk, b"not sqlite").unwrap();
    assert!(backup::verify(&junk).is_err());

    // Importing the current index over itself is refused before any change.
    assert!(backup::import(&restored, &restored).is_err());
    let still_there = db::open(&restored).unwrap();
    let count: i64 = still_there
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn why_this_is_here_uses_the_score_inputs() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'api', 'C:/api', 0)",
        [],
    )
    .unwrap();
    let id = insert_file(&conn, "C:/api/main.rs", Some(1), ts - 2 * DAY);
    insert_event(&conn, ts - 5 * DAY, "open", id, None);
    insert_event(&conn, ts - 4 * DAY, "open", id, None);
    insert_event(&conn, ts - 2 * DAY, "write", id, Some("code"));
    let line = rank::explain(&conn, id, ts).unwrap();
    assert!(line.contains("opened 2 times in 30 days"), "{line}");
    assert!(line.contains("changed 2 days ago"), "{line}");
    assert!(line.contains("in project api"), "{line}");
}

#[test]
fn search_hits_carry_a_why_line() {
    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    let id = insert_file(&conn, "C:/work/lantern.md", None, ts);
    conn.execute(
        "INSERT INTO files_fts(rowid, path, body) VALUES (?1, 'C:/work/lantern.md', 'alpha lantern')",
        params![id],
    )
    .unwrap();
    let hits = timeline::search(&conn, "lantern", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].why.is_empty());
}

#[test]
fn writer_confidence_and_majority_writer() {
    assert_eq!(writer::confidence("code"), 1.0);
    assert_eq!(writer::confidence("agent"), 0.7);
    assert_eq!(writer::confidence("unknown"), 0.3);

    let conn = db::open_memory().unwrap();
    let ts = 2_000_000_000i64;
    conn.execute(
        "INSERT INTO projects(id, name, root, created_at) VALUES (1, 'agent-work', 'C:/agent', 0)",
        [],
    )
    .unwrap();
    for n in 0..10 {
        let path = format!("C:/agent/f{n}.md");
        let id = insert_file(&conn, &path, Some(1), ts);
        let label = if n < 9 { "agent" } else { "unknown" };
        insert_event(&conn, ts, "write", id, Some(label));
    }
    let view = projects::view(&conn, 1).unwrap().unwrap();
    let majority = view.majority_writer.expect("nine of ten files is a majority");
    assert_eq!(majority.writer, "agent");
    assert_eq!(majority.files, 9);
    assert!((majority.share - 0.9).abs() < 1e-9);
    assert!((majority.confidence - 0.7).abs() < 1e-9);
    assert_eq!(view.writers.len(), 2);
}
