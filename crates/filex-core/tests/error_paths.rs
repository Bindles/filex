//! W23 error paths: a locked index, a read-only index, a simulated full disk,
//! a corrupt index file and a watched folder that is not there. Each must give
//! a clean error, keep the index whole and never panic.

use filex_core::{check, db, index};
use rusqlite::Connection;
use std::fs;

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn scanning_a_folder_that_is_gone_is_an_error_and_marks_nothing_missing() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("keep.txt"), "still here").unwrap();
    let mut conn = db::open_memory().unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    // The folder goes away: a removed USB disk or an offline network share.
    fs::remove_dir_all(&root).unwrap();
    let Err(error) = index::scan(&mut conn, &root, &data, 1_000_000) else {
        panic!("a missing folder must not scan as an empty folder");
    };
    let text = format!("{error:#}");
    assert!(text.contains("folder not found"), "error was: {text}");

    let live: i64 = conn
        .query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        live, 1,
        "an unavailable folder must not mark its indexed files missing"
    );
    let missing: i64 = conn
        .query_row("SELECT COUNT(*) FROM events WHERE kind = 'missing'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(missing, 0, "no missing event may be written for an absent root");

    // The folder comes back: the same scan works again.
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("keep.txt"), "still here").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let live: i64 = conn
        .query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(live, 1);
}

#[test]
fn an_unavailable_watched_folder_is_named_and_its_files_are_not_reported_gone() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("keep.txt"), "still here").unwrap();
    let path = dir.path().join("index.db");
    let mut conn = db::open(&path).unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let roots = index::roots(&conn).unwrap();
    fs::remove_dir_all(&root).unwrap();

    let report = check::diff(&conn, &roots).unwrap();
    assert_eq!(report.unavailable.len(), 1);
    assert!(report.unavailable[0].ends_with("work"));
    assert!(
        report.in_index_gone.is_empty(),
        "an offline folder is not a room full of deletions"
    );

    let report = check::nightly(&conn, db::now()).unwrap();
    assert_eq!(report.unavailable.len(), 1);
    assert!(report.in_index_gone.is_empty());
    let summary = db::get_meta(&conn, "nightly.last_check")
        .unwrap()
        .unwrap_or_default();
    assert!(summary.contains("\"unavailable\":1"), "summary was: {summary}");
}

#[test]
fn a_locked_index_gives_a_clean_error_and_keeps_its_rows() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("one.txt"), "one").unwrap();
    let path = dir.path().join("filex.db");
    {
        let mut conn = db::open(&path).unwrap();
        index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    }

    // Another process holds the write lock.
    let hold = Connection::open(&path).unwrap();
    hold.execute_batch("BEGIN IMMEDIATE").unwrap();
    fs::write(root.join("two.txt"), "two").unwrap();
    let result = (|| -> anyhow::Result<bool> {
        let mut conn = db::open(&path)?;
        index::scan(&mut conn, &root, &data, 1_000_000)?;
        Ok(true)
    })();
    assert!(
        result.is_err(),
        "a scan must not report success while the index is locked"
    );
    let text = format!("{:#}", result.err().unwrap()).to_lowercase();
    assert!(
        text.contains("locked") || text.contains("busy"),
        "error was: {text}"
    );
    drop(hold);

    // The lock is gone: the same index opens and takes the new file.
    let mut conn = db::open(&path).unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let files: i64 = conn
        .query_row("SELECT COUNT(*) FROM files WHERE missing = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(files, 2);
}

#[test]
fn a_read_only_index_gives_a_clean_error_not_a_crash() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("one.txt"), "one").unwrap();
    let path = dir.path().join("filex.db");
    {
        let mut conn = db::open(&path).unwrap();
        index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    }

    // Make the index file read-only, like a data folder the account cannot write.
    let mut touched = vec![path.clone()];
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();
    for ext in ["-wal", "-shm"] {
        let sidecar = dir.path().join(format!("filex.db{ext}"));
        if sidecar.exists() {
            let mut perms = fs::metadata(&sidecar).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&sidecar, perms).unwrap();
            touched.push(sidecar);
        }
    }

    fs::write(root.join("two.txt"), "two").unwrap();
    let outcome = (|| -> anyhow::Result<bool> {
        let mut conn = db::open(&path)?;
        index::scan(&mut conn, &root, &data, 1_000_000)?;
        Ok(true)
    })();

    // Restore write access first so the temp folder can be removed.
    for file in &touched {
        if let Ok(meta) = fs::metadata(file) {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            let _ = fs::set_permissions(file, perms);
        }
    }

    match outcome {
        Ok(_) => panic!("a read-only index must not accept a new scan"),
        Err(error) => {
            let text = format!("{error:#}").to_lowercase();
            assert!(
                text.contains("readonly")
                    || text.contains("read-only")
                    || text.contains("unable to open")
                    || text.contains("disk i/o"),
                "error was: {text}"
            );
        }
    }
}

#[test]
fn a_full_disk_rolls_back_a_scan_and_recovers_when_space_returns() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    for i in 0..80 {
        fs::write(
            root.join(format!("note-{i:02}.txt")),
            format!("text number {i} ").repeat(120),
        )
        .unwrap();
    }
    let path = dir.path().join("filex.db");
    let mut conn = db::open(&path).unwrap();

    // A full volume is simulated with SQLite's page cap: no new page can be
    // written, so the first write that needs space gets SQLITE_FULL.
    let pages: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();
    conn.pragma_update(None, "max_page_count", pages).unwrap();
    let Err(error) = index::scan(&mut conn, &root, &data, 1_000_000) else {
        panic!("a full database must make the scan fail, not silently drop rows");
    };
    let text = format!("{error:#}").to_lowercase();
    assert!(
        text.contains("full") || text.contains("disk"),
        "error was: {text}"
    );

    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    let files: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .unwrap();
    assert_eq!(files, 0, "a scan that could not commit must leave no partial rows");
    let events: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(events, 0, "a scan that could not commit must write no event");
    let roots = index::roots(&conn).unwrap();
    assert!(roots.is_empty(), "a scan that could not commit must not add the root");

    // Space returns: the same connection scans the same folder cleanly.
    conn.pragma_update(None, "max_page_count", 1_000_000i64).unwrap();
    let report = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(report.added, 80);
}

#[test]
fn a_failed_copy_fails_the_scan_and_keeps_the_old_row() {
    let dir = temp();
    let root = dir.path().join("work");
    let data = dir.path().join("data");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&data).unwrap();
    let file = root.join("note.txt");
    fs::write(&file, "first version").unwrap();
    let mut conn = db::open_memory().unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    // Block the copy folder so the change cannot keep its undo copy.
    let blocker = data.join("blobs");
    fs::write(&blocker, "not a folder").unwrap();
    fs::write(&file, "second version, longer").unwrap();
    let Err(error) = index::scan(&mut conn, &root, &data, 1_000_000) else {
        panic!("a failed checkpoint must fail the scan, not hide the missing copy");
    };
    let text = format!("{error:#}").to_lowercase();
    assert!(
        text.contains("blob")
            || text.contains("folder")
            || text.contains("directory")
            || text.contains("file exists")
            || text.contains("create"),
        "error was: {text}"
    );
    let size: i64 = conn
        .query_row(
            "SELECT size FROM files WHERE path LIKE '%note.txt'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        size,
        "first version".len() as i64,
        "a failed scan must leave the old row in place"
    );

    // Clear the blocker: the same scan saves the copy and takes the change.
    fs::remove_file(&blocker).unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let size: i64 = conn
        .query_row(
            "SELECT size FROM files WHERE path LIKE '%note.txt'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(size, "second version, longer".len() as i64);
    let copies: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM snapshots WHERE blob_hash IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(copies, 1);
}

#[test]
fn a_corrupt_index_file_gives_a_clean_error() {
    let dir = temp();
    let path = dir.path().join("filex.db");
    fs::write(&path, b"this is not a sqlite database, just bytes").unwrap();
    let error = db::open(&path).expect_err("a corrupt file must not open as an index");
    let text = format!("{error:#}").to_lowercase();
    assert!(!text.is_empty());
    assert!(
        text.contains("database") || text.contains("open") || text.contains("file"),
        "error was: {text}"
    );
}
