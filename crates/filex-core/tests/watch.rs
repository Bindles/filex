//! W2 tests: a journal record becomes a row, a ledger line and a cursor move.
//!
//! No live disk is needed. The records are the same bytes Windows writes, built
//! by hand, and a small lookup stands in for `OpenFileById`.

use filex_core::usn::{FileRef, Record};
use filex_core::{db, fsid, index, timeline, usn, watch};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

const ARCHIVE: u32 = 0x20;
const DIRECTORY: u32 = 0x10;
const ROOT: u64 = 1;

fn setup() -> (tempfile::TempDir, Connection, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open_memory().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    let data = dir.path().join("data");
    (dir, conn, root, data)
}

fn record(fid: u64, parent: u64, name: &str, reason: u32, ts: i64) -> Record {
    Record {
        usn: 0,
        fid: FileRef { low: fid, high: 0 },
        parent: FileRef {
            low: parent,
            high: 0,
        },
        ts,
        reason,
        attributes: ARCHIVE,
        version: 2,
        name: name.to_string(),
    }
}

fn cursor(next_usn: i64) -> usn::Cursor {
    usn::Cursor {
        journal_id: 0xabc,
        next_usn,
    }
}

/// The parts of a real file number, so a test record matches an index row.
fn number_of(path: &Path) -> (u32, u64) {
    let text = fsid::file_id(path).expect("this platform gives a file number");
    let (serial, number) = text.split_once(':').expect("volume:number");
    (
        u32::from_str_radix(serial, 16).unwrap(),
        u64::from_str_radix(number, 16).unwrap(),
    )
}

fn root_lookup(root: &Path) -> impl FnMut(&FileRef) -> Option<String> {
    let text = root.to_string_lossy().to_string();
    move |fid: &FileRef| {
        if fid.low == ROOT {
            Some(text.clone())
        } else {
            None
        }
    }
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn live_count_matches(conn: &Connection) {
    let direct = count(conn, "SELECT COUNT(*) FROM files WHERE missing = 0");
    assert_eq!(
        db::live_count(conn).unwrap(),
        direct,
        "the cached live count follows the rows"
    );
}

#[test]
fn a_copy_of_three_thousand_files_becomes_rows() {
    let (_dir, mut conn, root, data) = setup();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let ts = 1_800_000_000;
    let mut records = Vec::with_capacity(3_000);
    for file in 0..3_000u64 {
        let name = format!("copy-{file:04}.txt");
        std::fs::write(root.join(&name), b"alpha beta\n").unwrap();
        records.push(record(
            100 + file,
            ROOT,
            &name,
            usn::REASON_FILE_CREATE | usn::REASON_DATA_EXTEND | usn::REASON_CLOSE,
            ts,
        ));
    }

    let mut lookup = root_lookup(&root);
    let applied =
        watch::apply(&mut conn, 'C', 0x9c78, cursor(5_000), &records, &mut lookup).unwrap();

    assert_eq!(applied.records, 3_000);
    assert_eq!(applied.created, 3_000, "{applied:?}");
    assert_eq!(applied.events, 3_000, "{applied:?}");
    assert_eq!(applied.outside, 0);
    assert_eq!(applied.unresolved, 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 3_000);
    assert_eq!(
        db::live_count(&conn).unwrap(),
        3_000,
        "watch moves the cached count"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE source = 'journal' AND kind = 'create'"
        ),
        3_000
    );
    // A body lands in the search table, not just the name.
    assert!(!timeline::search(&conn, "alpha", 5).unwrap().is_empty());
    // The cursor moved with the rows.
    assert_eq!(
        usn::load_cursor(&conn, 'C').unwrap().unwrap().next_usn,
        5_000
    );
}

#[test]
fn a_delete_of_five_hundred_files_marks_the_rows() {
    let (_dir, mut conn, root, data) = setup();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let mut lookup = root_lookup(&root);

    let ts = 1_800_000_000;
    let mut records = Vec::with_capacity(500);
    for file in 0..500u64 {
        let name = format!("gone-{file:03}.txt");
        std::fs::write(root.join(&name), b"x").unwrap();
        records.push(record(10 + file, ROOT, &name, usn::REASON_FILE_CREATE, ts));
    }
    watch::apply(&mut conn, 'C', 0x9c78, cursor(100), &records, &mut lookup).unwrap();

    for file in 0..500u64 {
        std::fs::remove_file(root.join(format!("gone-{file:03}.txt"))).unwrap();
    }
    let deletes: Vec<Record> = (0..500u64)
        .map(|file| {
            record(
                10 + file,
                ROOT,
                &format!("gone-{file:03}.txt"),
                usn::REASON_FILE_DELETE,
                ts + 1,
            )
        })
        .collect();
    let applied = watch::apply(&mut conn, 'C', 0x9c78, cursor(200), &deletes, &mut lookup).unwrap();

    assert_eq!(applied.deleted, 500, "{applied:?}");
    assert_eq!(applied.unresolved, 0, "{applied:?}");
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM files WHERE missing = 1"),
        500
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'delete' AND source = 'journal'"
        ),
        500
    );
    // A deleted file keeps its last path, so the ledger can still name it.
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'delete' AND path LIKE '%gone-%'"
        ),
        500
    );
    // Nothing is ever removed from the index by a journal delete.
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 500);
    assert_eq!(
        db::live_count(&conn).unwrap(),
        0,
        "deletes lower the cached count"
    );

    // A file created again revives its row, and the cached count moves with it.
    std::fs::write(root.join("gone-000.txt"), b"back").unwrap();
    let back = [record(
        10,
        ROOT,
        "gone-000.txt",
        usn::REASON_FILE_CREATE | usn::REASON_DATA_EXTEND,
        ts + 2,
    )];
    watch::apply(&mut conn, 'C', 0x9c78, cursor(300), &back, &mut lookup).unwrap();
    live_count_matches(&conn);
    assert_eq!(
        db::live_count(&conn).unwrap(),
        1,
        "one revived row counts once"
    );
}

#[test]
fn a_rename_after_a_move_keeps_one_row() {
    let (_dir, mut conn, root, data) = setup();
    let first = root.join("a");
    let second = root.join("b");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let file = first.join("note.md");
    std::fs::write(&file, "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let (serial, number) = number_of(&file);
    let a = first.to_string_lossy().to_string();
    let b = second.to_string_lossy().to_string();
    let mut lookup = move |fid: &FileRef| match fid.low {
        11 => Some(a.clone()),
        12 => Some(b.clone()),
        _ => None,
    };

    // A move is an old name and a new name, in that order.
    std::fs::rename(&file, second.join("note.md")).unwrap();
    let ts = 1_800_000_000;
    let records = vec![
        record(
            number,
            11,
            "note.md",
            usn::REASON_RENAME_OLD_NAME | usn::REASON_CLOSE,
            ts,
        ),
        record(
            number,
            12,
            "note.md",
            usn::REASON_RENAME_NEW_NAME | usn::REASON_CLOSE,
            ts,
        ),
    ];
    let applied =
        watch::apply(&mut conn, 'C', serial, cursor(1_000), &records, &mut lookup).unwrap();
    assert_eq!(applied.events, 1, "{applied:?}");
    assert_eq!(applied.updated, 1, "{applied:?}");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 1);

    let (path, kind, from): (String, String, Option<String>) = conn
        .query_row(
            "SELECT f.path, e.kind, e.from_path FROM files f
             JOIN events e ON e.file_id = f.id ORDER BY e.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert!(path.ends_with("b\\note.md"), "{path}");
    assert_eq!(kind, "move");
    assert!(from.unwrap().ends_with("a\\note.md"));

    // A rename in the same folder comes next, and it is still one file.
    std::fs::rename(second.join("note.md"), second.join("final.md")).unwrap();
    let records = vec![
        record(
            number,
            12,
            "note.md",
            usn::REASON_RENAME_OLD_NAME | usn::REASON_CLOSE,
            ts + 1,
        ),
        record(
            number,
            12,
            "final.md",
            usn::REASON_RENAME_NEW_NAME | usn::REASON_CLOSE,
            ts + 1,
        ),
    ];
    let applied =
        watch::apply(&mut conn, 'C', serial, cursor(2_000), &records, &mut lookup).unwrap();
    assert_eq!(applied.updated, 1, "{applied:?}");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 1);

    let (path, kind, from): (String, String, Option<String>) = conn
        .query_row(
            "SELECT f.path, e.kind, e.from_path FROM files f
             JOIN events e ON e.file_id = f.id ORDER BY e.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert!(path.ends_with("b\\final.md"), "{path}");
    assert_eq!(kind, "rename");
    assert!(from.unwrap().ends_with("b\\note.md"));
}

#[test]
fn a_write_without_a_name_is_found_by_its_number() {
    let (_dir, mut conn, root, data) = setup();
    let file = root.join("quiet.md");
    std::fs::write(&file, "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let (serial, number) = number_of(&file);

    // Without admin the name is empty. No handle is open here, so the index is
    // the only source, which is the first one the watcher asks.
    let ts = 1_800_000_500;
    let records = vec![record(
        number,
        99,
        "",
        usn::REASON_DATA_OVERWRITE | usn::REASON_CLOSE,
        ts,
    )];
    let mut none = |_: &FileRef| None;
    let applied = watch::apply(&mut conn, 'C', serial, cursor(10), &records, &mut none).unwrap();

    assert_eq!(applied.updated, 1, "{applied:?}");
    assert_eq!(applied.unresolved, 0, "{applied:?}");
    let (kind, path, when): (String, String, i64) = conn
        .query_row(
            "SELECT kind, path, ts FROM events ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(kind, "write");
    assert!(path.ends_with("quiet.md"), "{path}");
    assert_eq!(when, ts);
}

#[test]
fn a_burst_for_one_file_is_one_line() {
    let (_dir, mut conn, root, data) = setup();
    std::fs::write(root.join("busy.txt"), "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let (serial, number) = number_of(&root.join("busy.txt"));

    let records: Vec<Record> = (0..20)
        .map(|step| {
            record(
                number,
                ROOT,
                "busy.txt",
                usn::REASON_DATA_EXTEND | usn::REASON_CLOSE,
                1_800_000_000 + step,
            )
        })
        .collect();
    let mut lookup = root_lookup(&root);
    let applied = watch::apply(&mut conn, 'C', serial, cursor(50), &records, &mut lookup).unwrap();

    assert_eq!(applied.records, 20);
    assert_eq!(applied.changes, 1);
    assert_eq!(applied.events, 1, "{applied:?}");
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE source = 'journal'"
        ),
        1
    );
}

#[test]
fn a_gap_walks_the_folders_and_names_itself() {
    let (_dir, mut conn, root, data) = setup();
    std::fs::write(root.join("before.md"), "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let journal = usn::JournalData {
        id: 9,
        first_usn: 5_000,
        next_usn: 9_000,
        lowest_valid_usn: 5_000,
        maximum_size: 32 << 20,
        min_major: 2,
        max_major: 3,
    };
    assert_eq!(
        watch::choose(
            Some(usn::Cursor {
                journal_id: 9,
                next_usn: 6_000
            }),
            &journal
        ),
        watch::Start::Forward { from: 6_000 }
    );
    assert_eq!(
        watch::choose(
            Some(usn::Cursor {
                journal_id: 9,
                next_usn: 1_000
            }),
            &journal
        ),
        watch::Start::Rescan {
            why: watch::Gap::Wrapped,
            from: 9_000
        }
    );
    assert_eq!(
        watch::choose(
            Some(usn::Cursor {
                journal_id: 8,
                next_usn: 4_000
            }),
            &journal
        ),
        watch::Start::Rescan {
            why: watch::Gap::Recreated,
            from: 9_000
        }
    );
    assert_eq!(
        watch::choose(
            Some(usn::Cursor {
                journal_id: 9,
                next_usn: 99_000
            }),
            &journal
        ),
        watch::Start::Rescan {
            why: watch::Gap::Backwards,
            from: 9_000
        }
    );
    assert_eq!(
        watch::choose(None, &journal),
        watch::Start::Fresh { from: 9_000 }
    );

    // While the app was closed, a file arrived and the journal wrapped.
    std::fs::write(root.join("during-the-gap.md"), "two").unwrap();
    let text = watch::mark_gap(&mut conn, &data, 'C', watch::Gap::Wrapped, 9, 9_000).unwrap();
    assert!(text.contains("journal gap"), "{text}");
    assert!(text.contains("walked 1 of 1 folders"), "{text}");

    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM files WHERE path LIKE '%during-the-gap.md'"
        ),
        1,
        "the walk must see the file that arrived in the gap"
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM events WHERE kind = 'gap'"),
        1
    );
    let cursor = usn::load_cursor(&conn, 'C').unwrap().unwrap();
    assert_eq!(cursor.journal_id, 9);
    assert_eq!(cursor.next_usn, 9_000);
}

#[test]
fn a_folder_rename_without_a_name_is_repaired_by_number() {
    let (_dir, mut conn, root, data) = setup();
    let old = root.join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("a.md"), "alpha").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    let new = root.join("new");
    std::fs::rename(&old, &new).unwrap();

    let root_text = root.to_string_lossy().to_string();
    let new_text = new.to_string_lossy().to_string();
    let mut lookup = move |fid: &FileRef| match fid.low {
        ROOT => Some(root_text.clone()),
        500 => Some(new_text.clone()),
        _ => None,
    };
    // No admin: the journal sends the folder number and no name at all, in
    // two records, one old name and one new. They can land in two reads.
    let mut old_record = vec![record(
        500,
        ROOT,
        "",
        usn::REASON_RENAME_OLD_NAME,
        1_800_000_000,
    )];
    old_record[0].attributes = DIRECTORY;
    watch::apply(&mut conn, 'C', 0x9c78, cursor(90), &old_record, &mut lookup).unwrap();

    let mut records = vec![record(
        500,
        ROOT,
        "",
        usn::REASON_RENAME_NEW_NAME,
        1_800_000_001,
    )];
    records[0].attributes = DIRECTORY;

    let applied = watch::apply(&mut conn, 'C', 0x9c78, cursor(100), &records, &mut lookup).unwrap();

    assert_eq!(applied.events, 1, "{applied:?}");
    // The journal can say the same move twice. The ledger says it once.
    let again = watch::apply(&mut conn, 'C', 0x9c78, cursor(110), &records, &mut lookup).unwrap();
    assert_eq!(again.events, 0, "{again:?}");
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'move' AND source = 'journal'"
        ),
        1
    );

    let path: String = conn
        .query_row("SELECT path FROM files", [], |row| row.get(0))
        .unwrap();
    assert!(path.ends_with("new\\a.md"), "{path}");
    let kind: String = conn
        .query_row(
            "SELECT kind FROM events WHERE source = 'journal' ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kind, "move");
    // The search row moved with it, so a name search does not hand out a dead path.
    assert_eq!(timeline::search(&conn, "new", 5).unwrap().len(), 1);
}

#[test]
fn a_rename_split_across_two_reads_is_one_line() {
    let (_dir, mut conn, root, data) = setup();
    let file = root.join("one.md");
    std::fs::write(&file, "one").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let (serial, number) = number_of(&file);

    std::fs::rename(&file, root.join("two.md")).unwrap();
    let mut lookup = root_lookup(&root);

    let old = vec![record(
        number,
        ROOT,
        "one.md",
        usn::REASON_RENAME_OLD_NAME,
        1_800_000_000,
    )];
    watch::apply(&mut conn, 'C', serial, cursor(10), &old, &mut lookup).unwrap();

    let new = vec![record(
        number,
        ROOT,
        "two.md",
        usn::REASON_RENAME_NEW_NAME,
        1_800_000_001,
    )];
    let applied = watch::apply(&mut conn, 'C', serial, cursor(20), &new, &mut lookup).unwrap();

    assert_eq!(applied.events, 1, "{applied:?}");
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE source = 'journal'"
        ),
        1
    );
    let (path, from): (String, Option<String>) = conn
        .query_row(
            "SELECT path, from_path FROM events WHERE source = 'journal'
             ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(path.ends_with("two.md"), "{path}");
    assert!(from.unwrap().ends_with("one.md"));
}

#[test]
fn changes_with_no_name_get_one_line_per_five_minutes() {
    let (_dir, mut conn, root, data) = setup();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    let mut none = |_: &FileRef| None;
    let records = vec![record(777, 888, "", usn::REASON_DATA_EXTEND, 1_800_000_000)];

    let first = watch::apply(&mut conn, 'C', 0x9c78, cursor(10), &records, &mut none).unwrap();
    assert_eq!(first.unresolved, 1, "{first:?}");
    let second = watch::apply(&mut conn, 'C', 0x9c78, cursor(20), &records, &mut none).unwrap();
    assert_eq!(second.unresolved, 1, "{second:?}");
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'unresolved'"
        ),
        1,
        "a second read inside five minutes adds no line"
    );

    // Five minutes on, the count that was held back comes out in one line.
    let past = (db::now() - 301).to_string();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'unresolved.at'",
        [&past],
    )
    .unwrap();
    watch::apply(&mut conn, 'C', 0x9c78, cursor(30), &records, &mut none).unwrap();
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'unresolved'"
        ),
        2
    );
    let text: String = conn
        .query_row(
            "SELECT path FROM events WHERE kind = 'unresolved' ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(text.contains("2 change"), "{text}");
}

#[test]
fn a_folder_rename_moves_the_rows_under_it() {
    let (_dir, mut conn, root, data) = setup();
    let old = root.join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("a.md"), "alpha").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    std::fs::rename(&old, root.join("new")).unwrap();
    let mut records = vec![
        record(500, ROOT, "old", usn::REASON_RENAME_OLD_NAME, 1_800_000_000),
        record(500, ROOT, "new", usn::REASON_RENAME_NEW_NAME, 1_800_000_000),
    ];
    records[0].attributes = DIRECTORY;
    records[1].attributes = DIRECTORY;

    let mut lookup = root_lookup(&root);
    let applied = watch::apply(&mut conn, 'C', 0x9c78, cursor(60), &records, &mut lookup).unwrap();

    assert_eq!(applied.ignored, 1, "{applied:?}");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 1);
    let path: String = conn
        .query_row("SELECT path FROM files", [], |row| row.get(0))
        .unwrap();
    assert!(path.ends_with("new\\a.md"), "{path}");
    // The search row moved too, so a name search still lands on the file.
    assert_eq!(timeline::search(&conn, "new", 5).unwrap().len(), 1);
}

#[test]
fn a_folder_delete_marks_the_rows_under_it_missing() {
    let (_dir, mut conn, root, data) = setup();
    let folder = root.join("project");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    std::fs::write(folder.join("a.md"), "alpha").unwrap();
    std::fs::write(folder.join("sub").join("b.md"), "beta").unwrap();
    std::fs::write(root.join("keep.md"), "keep").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    std::fs::remove_dir_all(&folder).unwrap();
    let mut records = vec![record(
        700,
        ROOT,
        "project",
        usn::REASON_FILE_DELETE,
        1_800_000_000,
    )];
    records[0].attributes = DIRECTORY;
    let mut lookup = root_lookup(&root);
    let applied = watch::apply(&mut conn, 'C', 0x9c78, cursor(100), &records, &mut lookup).unwrap();

    assert_eq!(applied.ignored, 1, "{applied:?}");
    assert_eq!(applied.events, 1, "{applied:?}");
    // The folder is one delete line; its children are marked, not listed.
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE kind = 'delete' AND path LIKE '%project'"
        ),
        1
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM files WHERE missing = 1"),
        2
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM files WHERE missing = 0"),
        1
    );
    live_count_matches(&conn);
    assert_eq!(
        db::live_count(&conn).unwrap(),
        1,
        "a folder delete lowers the cached count"
    );
}

#[test]
fn an_excluded_path_is_left_out_of_the_live_journal() {
    let (_dir, mut conn, root, data) = setup();
    let modules = root.join("node_modules");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(modules.join("b.js"), "b").unwrap();
    std::fs::write(root.join("keep.tmp"), "t").unwrap();
    std::fs::write(root.join("good.md"), "g").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    // Drop the scan rows so the live path must make them itself.
    conn.execute("DELETE FROM files", []).unwrap();
    conn.execute("DELETE FROM events", []).unwrap();
    index::exclude(&conn, "node_modules").unwrap();
    index::exclude(&conn, "*.tmp").unwrap();

    let modules_text = modules.to_string_lossy().to_string();
    let root_text = root.to_string_lossy().to_string();
    let mut lookup = move |fid: &FileRef| match fid.low {
        ROOT => Some(root_text.clone()),
        55 => Some(modules_text.clone()),
        _ => None,
    };
    let ts = 1_800_000_000;
    let records = vec![
        record(1001, 55, "b.js", usn::REASON_FILE_CREATE, ts),
        record(1002, ROOT, "keep.tmp", usn::REASON_FILE_CREATE, ts),
        record(1003, ROOT, "good.md", usn::REASON_FILE_CREATE, ts),
    ];
    let applied = watch::apply(&mut conn, 'C', 0x9c78, cursor(100), &records, &mut lookup).unwrap();

    assert_eq!(applied.ignored, 2, "{applied:?}");
    assert_eq!(applied.created, 1, "{applied:?}");
    assert_eq!(applied.events, 1, "{applied:?}");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 1);
    let path: String = conn
        .query_row("SELECT path FROM files", [], |row| row.get(0))
        .unwrap();
    assert!(path.ends_with("good.md"), "{path}");
}

#[test]
fn an_excluded_path_is_left_out_of_the_fallback() {
    let (_dir, mut conn, root, data) = setup();
    let modules = root.join("node_modules");
    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(modules.join("b.js"), "b").unwrap();
    std::fs::write(root.join("good.md"), "g").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    conn.execute("DELETE FROM files", []).unwrap();
    conn.execute("DELETE FROM events", []).unwrap();
    index::exclude(&conn, "node_modules").unwrap();

    let modules_text = modules.to_string_lossy().to_string();
    let root_text = root.to_string_lossy().to_string();
    let mut lookup = move |fid: &FileRef| match fid.low {
        ROOT => Some(root_text.clone()),
        55 => Some(modules_text.clone()),
        _ => None,
    };
    let ts = 1_800_000_000;
    let records = vec![
        record(2001, 55, "b.js", usn::REASON_FILE_CREATE, ts),
        record(2002, ROOT, "good.md", usn::REASON_FILE_CREATE, ts),
    ];
    let applied = watch::apply_fallback(&mut conn, 'C', 0x9c78, &records, &mut lookup).unwrap();

    assert_eq!(applied.ignored, 1, "{applied:?}");
    assert_eq!(applied.created, 1, "{applied:?}");
    assert_eq!(applied.events, 1, "{applied:?}");
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM files"), 1);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE source = 'fallback' AND kind = 'create'"
        ),
        1
    );
}

#[test]
fn a_dirty_branch_is_rescanned_alone() {
    let (_dir, mut conn, root, data) = setup();
    let one = root.join("one");
    // A name that starts with `one` must not be taken for a child of `one`.
    let two = root.join("one-other");
    std::fs::create_dir_all(&one).unwrap();
    std::fs::create_dir_all(&two).unwrap();
    std::fs::write(one.join("a.md"), "a").unwrap();
    std::fs::write(two.join("b.md"), "b").unwrap();
    index::scan(&mut conn, &root, &data, 1_000_000).unwrap();

    std::fs::write(one.join("after.md"), "after").unwrap();
    std::fs::write(two.join("after.md"), "after").unwrap();
    watch::mark_dirty(&conn, &one.join("deep")).unwrap();
    assert_eq!(watch::dirty(&conn).unwrap().len(), 1);
    watch::mark_dirty(&conn, &one).unwrap();
    assert_eq!(
        watch::dirty(&conn).unwrap().len(),
        1,
        "a parent replaces its children"
    );
    watch::mark_dirty(&conn, &one.join("deep")).unwrap();
    assert_eq!(
        watch::dirty(&conn).unwrap().len(),
        1,
        "a queued parent already covers a child"
    );

    let done = watch::rescan_dirty(&mut conn, &data).unwrap();
    assert_eq!(done.queued, 1);
    assert_eq!(done.walked, 1);
    assert!(watch::dirty(&conn).unwrap().is_empty());

    let paths: Vec<String> = {
        let mut stmt = conn.prepare("SELECT path FROM files").unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<rusqlite::Result<Vec<String>>>().unwrap()
    };
    assert!(
        paths.iter().any(|path| path.ends_with("one\\after.md")),
        "{paths:?}"
    );
    assert!(
        !paths
            .iter()
            .any(|path| path.ends_with("one-other\\after.md")),
        "the other branch is not walked: {paths:?}"
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM files WHERE missing = 1"),
        0,
        "a sibling with a longer name is not marked missing"
    );
    // A branch scan does not become a watched root of its own.
    assert_eq!(index::roots(&conn).unwrap().len(), 1);
}

#[test]
fn a_unc_path_has_no_journal_to_watch() {
    assert!(!watch::has_journal(Path::new(r"\\server\share\work")));
}
