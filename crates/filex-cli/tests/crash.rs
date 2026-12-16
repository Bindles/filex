//! W11 crash test: kill `filexd` during a scan, a write and a checkpoint, ten
//! times. Every restart must open the index and read it without corruption.
//!
//! The child is the hidden `crash-probe` command. `FILEX_DB` and `FILEX_HOME`
//! point at a temp folder, so the real index and data folder are never touched.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

fn open_ok(db_path: &std::path::Path) -> Result<(i64, i64), String> {
    let conn = filex_core::db::open(db_path).map_err(|e| format!("open: {e:#}"))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| format!("integrity_check: {e:#}"))?;
    if check != "ok" {
        return Err(format!("integrity_check said {check}"));
    }
    let files: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| format!("files: {e:#}"))?;
    let events: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .map_err(|e| format!("events: {e:#}"))?;
    // Every table the app reads must be readable after the kill.
    let _: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .map_err(|e| format!("sessions: {e:#}"))?;
    let _: i64 = conn
        .query_row("SELECT COUNT(*) FROM snapshots", [], |r| r.get(0))
        .map_err(|e| format!("snapshots: {e:#}"))?;
    Ok((files, events))
}

#[test]
fn ten_kills_and_ten_clean_restarts() {
    let exe = env!("CARGO_BIN_EXE_filexd");
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    for i in 0..80 {
        std::fs::write(
            work.join(format!("base-{i:02}.txt")),
            format!("base file {i} with some words\n"),
        )
        .unwrap();
    }
    let db_path = dir.path().join("crash.db");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();

    // Seed the index once, so every phase starts from a real database.
    let seed = Command::new(exe)
        .args(["scan", work.to_str().unwrap()])
        .env("FILEX_DB", &db_path)
        .env("FILEX_HOME", &home)
        .output()
        .expect("run filexd scan");
    assert!(
        seed.status.success(),
        "seed scan failed: {}",
        String::from_utf8_lossy(&seed.stderr)
    );

    let phases = ["scan", "write", "checkpoint"];
    let mut kills = 0;
    let mut restarts = 0;
    let mut corrupt = 0;

    for run in 0..10 {
        let phase = phases[run % phases.len()];
        let mut child = Command::new(exe)
            .args(["crash-probe", phase, work.to_str().unwrap()])
            .env("FILEX_DB", &db_path)
            .env("FILEX_HOME", &home)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn crash-probe");

        // Wait for the child to say it is inside its loop, so the kill lands
        // during real work and not during startup.
        let mut ready = false;
        if let Some(stdout) = child.stdout.take() {
            let mut lines = BufReader::new(stdout).lines();
            while let Some(Ok(line)) = lines.next() {
                if line.trim() == "ready" {
                    ready = true;
                    break;
                }
            }
            // Keep draining so the child never blocks on a full pipe.
            std::thread::spawn(move || {
                for _ in lines {}
            });
        }
        if !ready {
            let _ = child.kill();
            let _ = child.wait();
            panic!("crash-probe {phase} never said ready");
        }
        std::thread::sleep(Duration::from_millis(140 + (run as u64 % 4) * 60));
        let killed = child.kill();
        let _ = child.wait();
        if killed.is_ok() {
            kills += 1;
        }

        match open_ok(&db_path) {
            Ok((files, events)) => {
                restarts += 1;
                assert!(files >= 80, "run {run} ({phase}): only {files} files after restart");
                assert!(events >= 80, "run {run} ({phase}): only {events} events after restart");
            }
            Err(error) => {
                corrupt += 1;
                eprintln!("run {run} ({phase}): {error}");
            }
        }
    }

    assert_eq!(kills, 10, "all ten kills must land");
    assert_eq!(restarts, 10, "all ten restarts must open and read cleanly");
    assert_eq!(corrupt, 0, "a kill left a corrupt database");
}
