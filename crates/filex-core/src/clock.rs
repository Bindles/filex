//! The clock: one background thread owns every periodic job.
//!
//! Rank runs hourly, Wake weekly. The nightly disk check and snapshot prune
//! run once a day on the same thread. The check only reports differences;
//! the prune keeps the last seven days and removes older copies first.

use crate::{check, db, index, rank, snapshots, wake};
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const RANK_PERIOD_SECS: i64 = 3600;
pub const WAKE_PERIOD_SECS: i64 = 7 * 86_400;
pub const NIGHTLY_PERIOD_SECS: i64 = 86_400;

fn due(conn: &Connection, key: &str, period: i64, ts: i64) -> Result<bool> {
    let last: i64 = db::get_meta(conn, key)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    Ok(ts - last >= period)
}

/// Runs every job whose period has passed, and says which ones ran. The prune
/// is a stamp-only pass here because no data folder was given; the real clock
/// thread and `filexd clock --once` call `run_due_with`.
pub fn run_due(conn: &Connection, ts: i64) -> Result<Vec<String>> {
    run_jobs(conn, None, ts)
}

/// Runs every due job, with a data folder for the nightly snapshot prune.
pub fn run_due_with(conn: &Connection, data_dir: &Path, ts: i64) -> Result<Vec<String>> {
    run_jobs(conn, Some(data_dir), ts)
}

/// The same as `run_due`, with a fresh session rebuild when Rank or Wake is
/// due. The clock thread calls this one: sessions must be current before the
/// hourly rank and the weekly Wake pass read the real open events.
pub fn run_due_mut(conn: &mut Connection, ts: i64) -> Result<Vec<String>> {
    run_due_mut_inner(conn, None, ts)
}

/// The clock thread's pass, with the folder that holds blobs.
pub fn run_due_mut_with(
    conn: &mut Connection,
    data_dir: &Path,
    ts: i64,
) -> Result<Vec<String>> {
    run_due_mut_inner(conn, Some(data_dir), ts)
}

fn run_due_mut_inner(
    conn: &mut Connection,
    data_dir: Option<&Path>,
    ts: i64,
) -> Result<Vec<String>> {
    let rank_due = due(conn, "clock.rank", RANK_PERIOD_SECS, ts)?;
    let wake_due = due(conn, "clock.wake", WAKE_PERIOD_SECS, ts)?;
    if rank_due || wake_due {
        let _ = crate::sessions::rebuild_default(conn);
    }
    run_jobs(conn, data_dir, ts)
}

/// The sum of the snapshot budgets of the watched volumes, counted once per
/// volume. With no watched root there is nothing to prune.
fn watched_budget(conn: &Connection) -> Result<i64> {
    let mut seen: HashSet<char> = HashSet::new();
    let mut budget = 0i64;
    for root in index::roots(conn)? {
        let volume = root.to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase());
        if let Some(volume) = volume {
            if seen.insert(volume) {
                budget = budget.saturating_add(crate::default_budget(&root));
            }
        }
    }
    Ok(budget)
}

fn run_jobs(conn: &Connection, data_dir: Option<&Path>, ts: i64) -> Result<Vec<String>> {
    let mut ran = Vec::new();

    if due(conn, "clock.rank", RANK_PERIOD_SECS, ts)? {
        rank::rescore(conn, ts)?;
        db::set_meta(conn, "clock.rank", &ts.to_string())?;
        ran.push("rank".to_string());
    }
    if due(conn, "clock.wake", WAKE_PERIOD_SECS, ts)? {
        wake::enroll(conn, ts)?;
        db::set_meta(conn, "clock.wake", &ts.to_string())?;
        ran.push("wake".to_string());
    }
    if due(conn, "clock.nightly_check", NIGHTLY_PERIOD_SECS, ts)? {
        let _report = check::nightly(conn, ts)?;
        db::set_meta(conn, "clock.nightly_check", &ts.to_string())?;
        ran.push("nightly_check".to_string());
    }
    if due(conn, "clock.nightly_prune", NIGHTLY_PERIOD_SECS, ts)? {
        if let Some(data_dir) = data_dir {
            let budget = watched_budget(conn)?;
            if budget > 0 {
                snapshots::prune_at(conn, data_dir, budget, ts)?;
            }
        }
        db::set_meta(conn, "clock.nightly_prune", &ts.to_string())?;
        ran.push("nightly_prune".to_string());
    }

    Ok(ran)
}

/// Starts the one thread that owns every periodic job. It opens its own
/// connection, never panics, and retries on the next tick after an error.
pub fn spawn(db_path: PathBuf, tick_secs: u64) -> std::thread::JoinHandle<()> {
    spawn_in(db_path, crate::data_dir(), tick_secs)
}

/// The same thread, with an explicit data folder for the snapshot prune.
pub fn spawn_in(
    db_path: PathBuf,
    data_dir: PathBuf,
    tick_secs: u64,
) -> std::thread::JoinHandle<()> {
    let tick = Duration::from_secs(tick_secs.max(1));
    std::thread::Builder::new()
        .name("filex-clock".to_string())
        .spawn(move || {
            let mut conn = db::open(&db_path).ok();
            loop {
                if conn.is_none() {
                    conn = db::open(&db_path).ok();
                }
                if let Some(open) = conn.as_mut() {
                    let _ = run_due_mut_with(open, &data_dir, db::now());
                }
                std::thread::sleep(tick);
            }
        })
        .expect("spawn the clock thread")
}
