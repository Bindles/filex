//! W3 tests: the watched roots and the exclusion list.
//!
//! A root is a folder a scan has covered. An exclusion is a pattern the scan
//! and the watcher leave out. Both live in `meta`, so they survive a restart.

use filex_core::{db, index};
use rusqlite::Connection;
use std::path::PathBuf;

fn setup() -> (tempfile::TempDir, Connection, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let conn = db::open_memory().unwrap();
    let root = dir.path().join("work");
    std::fs::create_dir_all(&root).unwrap();
    (dir, conn, root)
}

#[test]
fn a_root_is_added_once_and_removed_once() {
    let (_dir, conn, root) = setup();
    index::remember_root(&conn, &root).unwrap();
    let upper = PathBuf::from(root.to_string_lossy().to_uppercase());
    index::remember_root(&conn, &upper).unwrap();
    assert_eq!(index::roots(&conn).unwrap().len(), 1, "case does not make two roots");

    assert!(index::forget_root(&conn, &root).unwrap());
    assert!(!index::forget_root(&conn, &root).unwrap());
    assert!(index::roots(&conn).unwrap().is_empty());
}

#[test]
fn a_pattern_is_added_once_and_removed_once() {
    let (_dir, conn, _root) = setup();
    index::exclude(&conn, "node_modules").unwrap();
    index::exclude(&conn, "NODE_MODULES").unwrap();
    assert_eq!(index::exclusions(&conn).unwrap().len(), 1);

    assert!(index::unexclude(&conn, "node_modules").unwrap());
    assert!(!index::unexclude(&conn, "node_modules").unwrap());
    assert!(index::exclusions(&conn).unwrap().is_empty());
}

#[test]
fn a_pattern_matches_a_name_a_prefix_or_a_wildcard() {
    let patterns = vec![
        "node_modules".to_string(),
        "C:\\work\\secret".to_string(),
        "*.tmp".to_string(),
    ];
    assert!(index::excluded("C:\\work\\app\\node_modules\\x.js", &patterns));
    assert!(index::excluded("C:\\work\\secret\\a.md", &patterns));
    assert!(index::excluded("C:\\work\\a.tmp", &patterns));
    assert!(!index::excluded("C:\\workshop\\a.md", &patterns));
    assert!(!index::excluded("C:\\work\\app\\main.rs", &patterns));

    // A wildcard name matches one name, not a substring of a path.
    let logs = vec!["*.log".to_string()];
    assert!(index::excluded("C:\\work\\a.log", &logs));
    assert!(!index::excluded("C:\\work\\app.logs\\inner.md", &logs));
}

#[test]
fn a_scan_leaves_out_excluded_folders_and_files() {
    let (dir, mut conn, root) = setup();
    std::fs::create_dir_all(root.join("keep")).unwrap();
    std::fs::create_dir_all(root.join("node_modules")).unwrap();
    std::fs::write(root.join("keep").join("a.md"), "alpha").unwrap();
    std::fs::write(root.join("node_modules").join("b.md"), "beta").unwrap();
    // Not `.tmp`: the test's own temp folder name starts with that.
    std::fs::write(root.join("keep").join("c.log"), "gamma").unwrap();

    index::exclude(&conn, "node_modules").unwrap();
    index::exclude(&conn, "*.log").unwrap();

    let data = dir.path().join("data");
    let report = index::scan(&mut conn, &root, &data, 1_000_000).unwrap();
    assert_eq!(report.scanned, 1, "only keep/a.md is left");

    let paths: Vec<String> = {
        let mut stmt = conn.prepare("SELECT path FROM files").unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<rusqlite::Result<Vec<String>>>().unwrap()
    };
    assert_eq!(paths.len(), 1);
    assert!(paths[0].ends_with("a.md"), "{}", paths[0]);
}
