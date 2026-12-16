//! W23 error paths from the command line. Every failure must be one clean line
//! on stderr, a non-zero exit code, no panic, no backtrace and no crash note.

use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(exe: &str, db: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(exe)
        .args(args)
        .env("FILEX_DB", db)
        .env("FILEX_HOME", home)
        .output()
        .expect("run filexd")
}

fn assert_clean_failure(out: &Output, home: &Path, because: &str) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        !out.status.success(),
        "{because}: exit status was success. stdout: {stdout}"
    );
    assert!(
        stderr.starts_with("filexd:"),
        "{because}: stderr was not one filexd line: {stderr}"
    );
    let lower = stderr.to_lowercase();
    assert!(!lower.contains("panicked"), "{because}: panic: {stderr}");
    assert!(
        !lower.contains("stack backtrace"),
        "{because}: backtrace: {stderr}"
    );
    assert!(
        !home.join("crash-note.txt").exists(),
        "{because}: a clean error must not write a crash note"
    );
    stderr
}

#[test]
fn a_missing_folder_fails_cleanly_for_scan_setup_roots_add_and_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("filex.db");
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let missing = dir.path().join("no-such-folder");
    let missing_text = missing.to_str().unwrap();
    let exe = env!("CARGO_BIN_EXE_filexd");

    for args in [
        vec!["scan", missing_text],
        vec!["setup", missing_text],
        vec!["roots", "add", missing_text],
        vec!["watch", "--fallback", missing_text],
    ] {
        let out = run(exe, &db, &home, &args);
        let stderr = assert_clean_failure(&out, &home, &format!("filexd {}", args.join(" ")));
        assert!(
            stderr.contains("folder not found"),
            "filexd {}: stderr was: {stderr}",
            args.join(" ")
        );
    }

    // None of the four added the missing folder to the watched list.
    let roots = run(exe, &db, &home, &["roots"]);
    assert!(roots.status.success());
    let stdout = String::from_utf8_lossy(&roots.stdout);
    assert!(
        stdout.contains("no watched folders"),
        "roots was: {stdout}"
    );
}

#[test]
fn a_missing_journal_volume_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("filex.db");
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let letter = ('Q'..='Z')
        .find(|letter| !Path::new(&format!("{letter}:\\")).exists())
        .unwrap_or('Q');
    let volume = letter.to_string();
    let out = run(
        env!("CARGO_BIN_EXE_filexd"),
        &db,
        &home,
        &["journal", "--volume", &volume, "--tail", "5"],
    );
    assert_clean_failure(&out, &home, "journal on a missing volume");
}

#[test]
fn a_locked_index_fails_without_a_panic_or_false_success() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("one.txt"), "one").unwrap();
    let db = dir.path().join("filex.db");
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let exe = env!("CARGO_BIN_EXE_filexd");
    let work_text = work.to_str().unwrap();

    let seed = run(exe, &db, &home, &["scan", work_text]);
    assert!(
        seed.status.success(),
        "seed scan failed: {}",
        String::from_utf8_lossy(&seed.stderr)
    );

    let hold = Connection::open(&db).unwrap();
    hold.execute_batch("BEGIN IMMEDIATE").unwrap();
    fs::write(work.join("two.txt"), "two").unwrap();
    let out = run(exe, &db, &home, &["scan", work_text]);
    let stderr = assert_clean_failure(&out, &home, "scan on a locked index");
    let lower = stderr.to_lowercase();
    assert!(
        lower.contains("locked") || lower.contains("busy"),
        "stderr was: {stderr}"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("scanned"),
        "a failed scan must not print a success line: {stdout}"
    );
    drop(hold);

    let again = run(exe, &db, &home, &["scan", work_text]);
    assert!(
        again.status.success(),
        "scan after unlock failed: {}",
        String::from_utf8_lossy(&again.stderr)
    );
    let stdout = String::from_utf8_lossy(&again.stdout);
    assert!(
        stdout.contains("scanned 2 files"),
        "scan after unlock was: {stdout}"
    );
}

#[test]
fn a_read_only_index_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("one.txt"), "one").unwrap();
    let db = dir.path().join("filex.db");
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let exe = env!("CARGO_BIN_EXE_filexd");
    let work_text = work.to_str().unwrap();

    let seed = run(exe, &db, &home, &["scan", work_text]);
    assert!(
        seed.status.success(),
        "seed scan failed: {}",
        String::from_utf8_lossy(&seed.stderr)
    );

    let mut perms = fs::metadata(&db).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&db, perms).unwrap();
    fs::write(work.join("two.txt"), "two").unwrap();
    let out = run(exe, &db, &home, &["scan", work_text]);
    let stderr = assert_clean_failure(&out, &home, "scan on a read-only index");
    assert!(
        stderr.to_lowercase().contains("readonly") || stderr.to_lowercase().contains("read-only"),
        "stderr was: {stderr}"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("scanned"),
        "a failed scan must not print a success line: {stdout}"
    );

    // Put write access back so the temp folder can be removed.
    let mut perms = fs::metadata(&db).unwrap().permissions();
    perms.set_readonly(false);
    fs::set_permissions(&db, perms).unwrap();
}

#[test]
fn a_corrupt_index_file_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let db: PathBuf = dir.path().join("filex.db");
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(&db, b"not a database").unwrap();
    let out = run(env!("CARGO_BIN_EXE_filexd"), &db, &home, &["today"]);
    let stderr = assert_clean_failure(&out, &home, "today on a corrupt index");
    assert!(
        stderr.to_lowercase().contains("database")
            || stderr.to_lowercase().contains("file"),
        "stderr was: {stderr}"
    );
}
