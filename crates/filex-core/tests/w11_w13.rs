//! W11 to W13 tests: catch-up paths, the nightly check, crash-safe scans,
//! the snapshot budget with its seven-day guard, and the restore preview.

use filex_core::{
    check, clock, db, index, snapshots, usn, watch,
};
use rusqlite::{params, Connection};
use std::fs;
use std::path::{Path, PathBuf};

fn setup() -> (tempfile::TempDir, Connection, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    let conn = db::open_memory().unwrap();
    (dir, conn, root, data)
}

fn add_file(conn: &Connection, id: i64, path: &str) {
    conn.execute(
        "INSERT INTO files(id, fid, path, size, mtime, first_seen, last_seen)
         VALUES (?1, ?2, ?3, 1, 0, 0, 0)",
        params![id, format!("v:{id}"), path],
    )
    .unwrap();
}

fn write_blob(data: &Path, hash: &str, bytes: &[u8]) {
    let path = snapshots::blob_dir(data).join(&hash[0..2]).join(hash);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn blob_file(data: &Path, hash: &str) -> PathBuf {
    snapshots::blob_dir(data).join(&hash[0..2]).join(hash)
}

fn add_snapshot_blob(
    conn: &Connection,
    data: &Path,
    hash: &str,
    bytes_len: i64,
    created_at: i64,
    snapshot_ts: i64,
) {
    write_blob(data, hash, b"x");
    conn.execute(
        "INSERT INTO blobs(hash, bytes, path, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![hash, bytes_len, blob_file(data, hash).to_string_lossy(), created_at],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO snapshots(file_id, path, ts, blob_hash, reason)
         VALUES (1, 'C:/work/a.txt', ?1, ?2, 'change')",
        params![snapshot_ts, hash],
    )
    .unwrap();
}

#[test]
fn every_catch_up_path_is_named_and_walks_when_needed() {
    let journal = usn::JournalData {
        id: 9,
        first_usn: 5_000,
        next_usn: 9_000,
        lowest_valid_usn: 5_000,
        maximum_size: 32 << 20,
        min_major: 2,
        max_major: 3,
    };
    let now = 100_000_000i64;
    let stored = usn::Cursor {
        journal_id: 9,
        next_usn: 6_000,
    };

    // 1. Stored USN is still inside the journal.
    assert_eq!(
        watch::plan_catch_up(Some(stored), &journal, Some(now - 60), now),
        (watch::Start::Forward { from: 6_000 }, false)
    );
    // 2. A wrapped journal.
    let wrapped = usn::Cursor {
        journal_id: 9,
        next_usn: 1_000,
    };
    assert_eq!(
        watch::plan_catch_up(Some(wrapped), &journal, None, now),
        (
            watch::Start::Rescan {
                why: watch::Gap::Wrapped,
                from: 9_000
            },
            false
        )
    );
    // 3. A recreated journal.
    let recreated = usn::Cursor {
        journal_id: 8,
        next_usn: 6_000,
    };
    assert_eq!(
        watch::plan_catch_up(Some(recreated), &journal, None, now),
        (
            watch::Start::Rescan {
                why: watch::Gap::Recreated,
                from: 9_000
            },
            false
        )
    );
    // 4. A long absence, even when the journal still has the records.
    assert_eq!(
        watch::plan_catch_up(
            Some(stored),
            &journal,
            Some(now - watch::LONG_ABSENCE_SECS - 1),
            now
        ),
        (
            watch::Start::Rescan {
                why: watch::Gap::LongAbsence,
                from: 9_000
            },
            true
        )
    );
    assert_eq!(
        watch::plan_catch_up(None, &journal, None, now),
        (watch::Start::Fresh { from: 9_000 }, false)
    );
}

#[test]
fn a_long_absence_walks_all_roots_and_names_itself_in_the_ledger() {
    let (_dir, mut conn, root, data) = setup();
    fs::write(root.join("during-absence.md"), "saved while away").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    fs::write(root.join("new-while-away.md"), "new").unwrap();

    let text = watch::mark_gap(
        &mut conn,
        &data,
        'C',
        watch::Gap::LongAbsence,
        9,
        9_000,
    )
    .unwrap();
    assert!(text.contains("long absence"), "{text}");
    assert!(text.contains("walked 1 of 1 folders"), "{text}");
    let seen: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM files WHERE path LIKE '%new-while-away.md'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(seen, 1, "the walk must see files that arrived while away");
    let ledger: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE kind = 'gap' AND path LIKE '%long absence%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ledger, 1);
    let cursor = usn::load_cursor(&conn, 'C').unwrap().unwrap();
    assert_eq!(cursor.next_usn, 9_000);
}

#[test]
fn nightly_check_reports_differences_and_never_fixes_them() {
    let (_dir, mut conn, root, data) = setup();
    fs::write(root.join("keep.txt"), "keep").unwrap();
    fs::write(root.join("change.txt"), "old").unwrap();
    fs::write(root.join("gone.txt"), "gone").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let events_before: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    fs::write(root.join("change.txt"), "old and much longer now").unwrap();
    fs::remove_file(root.join("gone.txt")).unwrap();
    fs::write(root.join("new.txt"), "new on disk").unwrap();

    let report = check::nightly(&conn, db::now()).unwrap();
    assert_eq!(report.roots, 1);
    assert_eq!(report.scanned, 3);
    assert_eq!(report.changed, 1, "the rewritten file has a new size");
    assert_eq!(report.on_disk_missing.len(), 1);
    assert!(report.on_disk_missing[0].ends_with("new.txt"));
    assert_eq!(report.in_index_gone.len(), 1);
    assert!(report.in_index_gone[0].ends_with("gone.txt"));

    // The check is read-only: the index still has the old rows and no new row.
    let files: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(files, 3);
    let indexed_new: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM files WHERE path LIKE '%new.txt'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(indexed_new, 0);
    let events_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        events_after,
        events_before + 1,
        "the check adds one summary line and no per-file events"
    );
    let check_lines: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE kind = 'check' AND source = 'nightly'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(check_lines, 1);
    let summary = db::get_meta(&conn, "nightly.last_check").unwrap();
    assert!(summary.unwrap_or_default().contains("on_disk_missing"));
}

#[test]
fn the_budget_prunes_old_copies_and_keeps_the_last_seven_days() {
    let (_dir, conn, _root, data) = setup();
    let now = 2_000_000_000i64;
    let old_a = "a".repeat(64);
    let recent = "b".repeat(64);
    let old_c = "c".repeat(64);
    add_file(&conn, 1, "C:/work/a.txt");

    // recent was created earliest, but a snapshot from yesterday protects it.
    add_snapshot_blob(&conn, &data, &old_a, 100, now - 30 * 86_400, now - 20 * 86_400);
    add_snapshot_blob(&conn, &data, &recent, 100, now - 40 * 86_400, now - 86_400);
    add_snapshot_blob(&conn, &data, &old_c, 100, now - 10 * 86_400, now - 10 * 86_400);

    let freed = snapshots::prune_at(&conn, &data, 150, now).unwrap();
    assert_eq!(freed, 200, "two old 100-byte copies go");
    let left: i64 = conn
        .query_row("SELECT COALESCE(SUM(bytes), 0) FROM blobs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 100);
    assert!(blob_file(&data, &recent).exists(), "the recent restore point stays");
    assert!(!blob_file(&data, &old_a).exists());
    assert!(!blob_file(&data, &old_c).exists());
    let links: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM snapshots WHERE blob_hash IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(links, 1);
    let no_copy: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM snapshots WHERE blob_hash IS NULL AND reason = 'no copy'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(no_copy, 2);

    // A budget smaller than the protected copy cannot make room: the new
    // change keeps its ledger line and gets a `no copy` mark.
    let file = data.join("new.txt");
    fs::write(&file, "0123456789").unwrap();
    add_file(&conn, 2, &file.to_string_lossy());
    let saved = snapshots::checkpoint_with_budget(
        &conn,
        &data,
        2,
        &file,
        10,
        "change",
        50,
    )
    .unwrap();
    assert!(saved.is_none());
    let marked: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE kind = 'no_copy'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(marked, 1);
    assert!(blob_file(&data, &recent).exists(), "the protected copy still stays");
}

#[test]
fn restore_preview_says_what_changes_before_the_write() {
    let (_dir, conn, _root, data) = setup();
    let file = data.join("notes.md");
    fs::write(&file, "line one\nline two\nline three\n").unwrap();
    add_file(&conn, 7, &file.to_string_lossy());
    let hash = snapshots::checkpoint(
        &conn,
        &data,
        7,
        &file,
        fs::metadata(&file).unwrap().len() as i64,
        "change",
    )
    .unwrap();
    assert!(hash.is_some());
    let snapshot_id: i64 = conn
        .query_row("SELECT MAX(id) FROM snapshots", [], |r| r.get(0))
        .unwrap();

    fs::write(&file, "line one\nline changed\nline three\nline four\n").unwrap();
    let preview = snapshots::preview(&conn, &data, snapshot_id, &file).unwrap();
    assert!(!preview.identical);
    assert_eq!(preview.saved_bytes, 29);
    assert!(preview.added_lines >= 1);
    assert!(preview.removed_lines >= 1);
    assert!(preview.summary().contains("this is what you get back"), "{}", preview.summary());

    snapshots::restore(&conn, &data, snapshot_id, &file).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "line one\nline two\nline three\n"
    );
    let after = snapshots::preview(&conn, &data, snapshot_id, &file).unwrap();
    assert!(after.identical);
    assert!(after.summary().contains("nothing to restore"));
}

#[test]
fn the_clock_runs_the_nightly_check_and_really_prunes_snapshots() {
    let (_dir, conn, root, data) = setup();
    index::remember_root(&conn, &root).unwrap();
    add_file(&conn, 1, "C:/work/old.txt");
    let hash = "d".repeat(64);
    write_blob(&data, &hash, b"x");
    conn.execute(
        "INSERT INTO blobs(hash, bytes, path, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            hash,
            filex_core::SNAPSHOT_BUDGET_CAP + 1024,
            blob_file(&data, &hash).to_string_lossy(),
            100i64
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO snapshots(file_id, path, ts, blob_hash, reason)
         VALUES (1, 'C:/work/old.txt', 100, ?1, 'change')",
        params![hash],
    )
    .unwrap();

    let ts = 2_000_000_000i64;
    let jobs = clock::run_due_with(&conn, &data, ts).unwrap();
    assert!(jobs.iter().any(|job| job == "nightly_check"), "{jobs:?}");
    assert!(jobs.iter().any(|job| job == "nightly_prune"), "{jobs:?}");
    let blobs: i64 = conn
        .query_row("SELECT COUNT(*) FROM blobs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(blobs, 0, "the clock prune removed the over-budget old blob");
    assert!(!blob_file(&data, &hash).exists());
}
