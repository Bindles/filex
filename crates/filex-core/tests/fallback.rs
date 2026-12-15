//! The fallback watcher: a folder the journal does not cover still makes rows.

use filex_core::fallback;
use filex_core::fsid;
use filex_core::usn::{self, Record};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_record_carries_the_same_number_as_the_index() {
    if !cfg!(windows) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("x.md");
    std::fs::write(&file, "x").unwrap();

    let id = fsid::file_id(&file).unwrap();
    let (serial_text, _) = id.split_once(':').unwrap();
    let serial = u32::from_str_radix(serial_text, 16).unwrap();
    let parent_id = fsid::file_id(&folder).unwrap();

    let record = fallback::record_for(&file, "x.md", usn::REASON_FILE_CREATE, 1_800_000_000);
    assert_eq!(record.fid.fid(serial), id, "the file number matches the index");
    assert_eq!(record.parent.fid(serial), parent_id, "the parent is the folder");
    assert_eq!(record.name, "x.md");
    assert_eq!(record.ts, 1_800_000_000);
    assert_eq!(record.reason, usn::REASON_FILE_CREATE);
    assert_eq!(record.version, 2);

    // A file that is gone still gets a stable number for its path.
    std::fs::remove_file(&file).unwrap();
    let gone = fallback::record_for(&file, "x.md", usn::REASON_FILE_DELETE, 1);
    let twice = fallback::record_for(&file, "x.md", usn::REASON_FILE_DELETE, 1);
    assert_eq!(gone.fid, twice.fid);
    assert_ne!(gone.fid, record.fid);
}

#[test]
fn a_change_in_a_watched_folder_becomes_a_record() {
    if !cfg!(windows) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("share");
    std::fs::create_dir_all(&root).unwrap();

    let seen: Arc<Mutex<Vec<Record>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let watched = root.clone();
    let worker = std::thread::spawn(move || {
        fallback::watch(&watched, 3, &mut |record| {
            sink.lock().unwrap().push(record)
        })
    });

    // Give the watcher time to open the folder and start its first read.
    std::thread::sleep(Duration::from_millis(500));
    let a = root.join("a.md");
    let b = root.join("b.md");
    std::fs::write(&a, "one").unwrap();
    std::fs::write(&a, "two").unwrap();
    std::fs::rename(&a, &b).unwrap();
    std::fs::remove_file(&b).unwrap();

    let watched_result = worker.join().unwrap().expect("watch returns");
    let records = seen.lock().unwrap().clone();
    assert!(
        watched_result.changes >= 3,
        "saw {} records: {records:?}",
        watched_result.changes
    );
    assert!(
        records
            .iter()
            .any(|r| r.name == "a.md" && r.reason & usn::REASON_FILE_CREATE != 0),
        "no create for a.md: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|r| r.name == "a.md" && r.reason & usn::REASON_RENAME_OLD_NAME != 0),
        "no old name: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|r| r.name == "b.md" && r.reason & usn::REASON_RENAME_NEW_NAME != 0),
        "no new name: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|r| r.name == "b.md" && r.reason & usn::REASON_FILE_DELETE != 0),
        "no delete for b.md: {records:?}"
    );
}

#[test]
fn follow_fallback_turns_a_change_into_a_row() {
    if !cfg!(windows) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("share");
    std::fs::create_dir_all(&root).unwrap();
    let db_path = dir.path().join("filex.db");
    let data = dir.path().join("data");
    {
        let conn = filex_core::db::open(&db_path).unwrap();
        filex_core::index::remember_root(&conn, &root).unwrap();
    }

    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let watched = root.clone();
    let worker = std::thread::spawn(move || {
        let mut conn = filex_core::db::open(&db_path).unwrap();
        filex_core::watch::follow_fallback(
            &mut conn,
            &watched,
            &data,
            &|| stop_thread.load(std::sync::atomic::Ordering::Relaxed),
            |_| {},
            |_| {},
        )
        .map(|run| run.changes)
        .map_err(|error| error.to_string())
    });

    // Give the watcher time to open the folder and start its first read.
    std::thread::sleep(Duration::from_millis(500));
    std::fs::write(root.join("new.md"), "hello").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = worker.join().unwrap();
    assert!(result.is_ok(), "follow_fallback failed: {result:?}");

    let conn = filex_core::db::open(&dir.path().join("filex.db")).unwrap();
    let rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM files WHERE path LIKE '%new.md' AND missing = 0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rows, 1, "the new file became a row");
    let events: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE source = 'fallback' AND kind = 'create'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);
    assert!(
        filex_core::usn::load_cursor(&conn, 'C').unwrap().is_none(),
        "the journal cursor stays empty"
    );
}
